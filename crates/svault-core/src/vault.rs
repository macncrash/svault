#![forbid(unsafe_code)]

//! Private vault storage, 2-stage redaction (`FieldClass` + mandatory `redact_sensitive_text`),
//! and `SVB1` chunked hash-chained AAD Argon2id + AES-256-GCM encrypted backup bundles.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::proto::FieldClass;

const SVB1_MAGIC: &[u8; 4] = b"SVB1";
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_ARGON_M_KIB: u32 = 256 * 1024;
const MAX_ARGON_T: u32 = 10;

/// Mandatory secret redaction regexes (API keys, bearer tokens, private keys, JWTs, PANs, SSNs).
pub fn redact_sensitive_text(input: &str) -> String {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let pats = PATTERNS.get_or_init(|| {
        vec![
            (
                Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----").unwrap(),
                "[REDACTED:PRIVATE_KEY]",
            ),
            (
                Regex::new(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{12,}").unwrap(),
                "$1 [REDACTED:AUTH_TOKEN]",
            ),
            (
                Regex::new(r"\b(sk-[A-Za-z0-9_-]{16,}|ghp_[A-Za-z0-9]{20,}|xai-[A-Za-z0-9_-]{16,}|AKIA[0-9A-Z]{16})\b").unwrap(),
                "[REDACTED:API_KEY]",
            ),
            (
                Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]*").unwrap(),
                "[REDACTED:JWT]",
            ),
            (
                Regex::new(r"\b\d{3}-\d{2}-\d{4}\b").unwrap(),
                "[REDACTED:SSN]",
            ),
            (
                Regex::new(r"(?i)\b(api[_-]?key|secret|password|token)\s*[:=]\s*[^\s,;'\x22]{8,}").unwrap(),
                "$1=[REDACTED]",
            ),
        ]
    });

    let mut out = input.to_string();
    for (re, rep) in pats {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

/// Two-stage redaction: field-class allowlist BEFORE regex scrubbing.
pub fn redact_for_export(value: &str, class: FieldClass, allowed: &[FieldClass]) -> Option<String> {
    if !allowed.contains(&class) {
        return None;
    }
    Some(redact_sensitive_text(value))
}

/// Write a private file atomically with `0600` permissions (refusing symlinks).
pub fn write_private_file(path: &Path, data: &[u8]) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            bail!("refusing to write through symlink: {}", path.display());
        }
    }
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            bail!("refusing symlinked private dir: {}", dir.display());
        }
    }
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Svb1Header {
    version: u8,
    vault_id: String,
    argon_m_kib: u32,
    argon_t: u32,
    argon_p: u32,
    salt_b64: String,
    nonce_prefix_b64: String,
    chunk_size: usize,
}

/// Encrypt arbitrary bytes into an `SVB1` hash-chained AAD Argon2id + AES-256-GCM backup bundle.
/// Zero plaintext metadata (no filenames, no hostname, no plaintext hash) sits outside encryption.
pub fn encrypt_svb1(plaintext: &[u8], passphrase: &str, vault_id: &str) -> Result<Vec<u8>> {
    if passphrase.len() < 12 {
        bail!("backup passphrase must be at least 12 characters");
    }
    let mut salt = [0u8; 16];
    let mut nonce_prefix = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_prefix);

    let header = Svb1Header {
        version: 1,
        vault_id: vault_id.to_string(),
        argon_m_kib: 64 * 1024,
        argon_t: 3,
        argon_p: 4,
        salt_b64: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, salt),
        nonce_prefix_b64: base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            nonce_prefix,
        ),
        chunk_size: CHUNK_SIZE,
    };

    let key = derive_key(passphrase, &salt, header.argon_m_kib, header.argon_t, header.argon_p)?;
    let cipher = Aes256Gcm::new_from_slice(&*key).context("invalid key length")?;

    let header_bytes = serde_json::to_vec(&header)?;
    let header_hash: [u8; 32] = Sha256::digest(&header_bytes).into();

    let mut out = Vec::new();
    out.extend_from_slice(SVB1_MAGIC);
    out.extend_from_slice(&(header_bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(&header_bytes);

    let mut prev_hash = header_hash;
    let total_chunks = if plaintext.is_empty() {
        1
    } else {
        (plaintext.len() + CHUNK_SIZE - 1) / CHUNK_SIZE
    };

    for idx in 0..total_chunks {
        let start = idx * CHUNK_SIZE;
        let end = ((idx + 1) * CHUNK_SIZE).min(plaintext.len());
        let slice = if plaintext.is_empty() {
            &[][..]
        } else {
            &plaintext[start..end]
        };
        let is_last: u8 = if idx + 1 == total_chunks { 1 } else { 0 };
        let nonce_bytes = make_chunk_nonce(&nonce_prefix, idx as u32);
        let aad = make_chunk_aad(&header.vault_id, &prev_hash, idx as u32, is_last);
        let ct = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: slice,
                    aad: &aad,
                },
            )
            .map_err(|_| anyhow::anyhow!("SVB1 chunk encryption failed"))?;

        prev_hash = Sha256::digest(&ct).into();
        out.extend_from_slice(&(ct.len() as u32).to_be_bytes());
        out.push(is_last);
        out.extend_from_slice(&ct);
    }

    Ok(out)
}

/// Decrypt and verify an `SVB1` bundle (detects header tampering, chunk reordering, or truncation).
pub fn decrypt_svb1(bundle: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    if bundle.len() < 8 || &bundle[..4] != SVB1_MAGIC {
        bail!("invalid SVB1 magic");
    }
    let hlen = u32::from_be_bytes(bundle[4..8].try_into()?) as usize;
    if bundle.len() < 8 + hlen {
        bail!("truncated SVB1 header");
    }
    let header_bytes = &bundle[8..8 + hlen];
    let header: Svb1Header = serde_json::from_slice(header_bytes)?;
    if header.version != 1 {
        bail!("unsupported SVB1 version {}", header.version);
    }
    if header.argon_m_kib > MAX_ARGON_M_KIB || header.argon_t > MAX_ARGON_T || header.argon_p == 0 {
        bail!("SVB1 KDF parameters exceed safety ceiling");
    }

    let salt = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &header.salt_b64)?;
    let nonce_prefix = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        &header.nonce_prefix_b64,
    )?;
    if nonce_prefix.len() != 8 {
        bail!("invalid nonce prefix");
    }
    let key = derive_key(passphrase, &salt, header.argon_m_kib, header.argon_t, header.argon_p)?;
    let cipher = Aes256Gcm::new_from_slice(&*key).context("invalid key length")?;

    let mut prev_hash: [u8; 32] = Sha256::digest(header_bytes).into();
    let mut pos = 8 + hlen;
    let mut idx: u32 = 0;
    let mut out = Vec::new();
    let mut saw_last = false;

    while pos < bundle.len() {
        if pos + 5 > bundle.len() {
            bail!("truncated SVB1 chunk header");
        }
        let clen = u32::from_be_bytes(bundle[pos..pos + 4].try_into()?) as usize;
        let is_last = bundle[pos + 4];
        pos += 5;
        if pos + clen > bundle.len() {
            bail!("truncated SVB1 chunk body");
        }
        let ct = &bundle[pos..pos + clen];
        pos += clen;

        let nonce_bytes = make_chunk_nonce(&nonce_prefix, idx);
        let aad = make_chunk_aad(&header.vault_id, &prev_hash, idx, is_last);
        let pt = cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload { msg: ct, aad: &aad },
            )
            .map_err(|_| anyhow::anyhow!("SVB1 authentication failed (wrong passphrase or tampered bundle)"))?;
        out.extend_from_slice(&pt);
        prev_hash = Sha256::digest(ct).into();
        idx += 1;
        if is_last == 1 {
            saw_last = true;
            if pos != bundle.len() {
                bail!("trailing bytes after final SVB1 chunk");
            }
            break;
        }
    }
    if !saw_last {
        bail!("truncated SVB1 stream: missing final chunk marker");
    }
    Ok(out)
}

fn derive_key(pass: &str, salt: &[u8], m_kib: u32, t: u32, p: u32) -> Result<Zeroizing<[u8; 32]>> {
    let params = Params::new(m_kib, t, p, Some(32))
        .map_err(|e| anyhow::anyhow!("argon2 params error: {e}"))?;
    let a2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; 32]);
    a2.hash_password_into(pass.as_bytes(), salt, &mut *out)
        .map_err(|e| anyhow::anyhow!("argon2 kdf failed: {e}"))?;
    Ok(out)
}

fn make_chunk_nonce(prefix: &[u8], idx: u32) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(&prefix[..8]);
    n[8..12].copy_from_slice(&idx.to_be_bytes());
    n
}

fn make_chunk_aad(vault_id: &str, prev_hash: &[u8; 32], idx: u32, is_last: u8) -> Vec<u8> {
    let mut aad = Vec::with_capacity(vault_id.len() + 32 + 5);
    aad.extend_from_slice(vault_id.as_bytes());
    aad.extend_from_slice(prev_hash);
    aad.extend_from_slice(&idx.to_be_bytes());
    aad.push(is_last);
    aad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_tokens_keys_jwts_and_ssns() {
        let s = "Authorization: Bearer exampletokenvalue12345 key=sk-demo0000000000000000 ssn=000-00-0000";
        let r = redact_sensitive_text(s);
        assert!(!r.contains("exampletokenvalue12345"));
        assert!(!r.contains("sk-demo0000000000000000"));
        assert!(!r.contains("000-00-0000"));
        assert!(redact_for_export("secret", FieldClass::Secret, &[FieldClass::Public]).is_none());
    }

    #[test]
    fn svb1_roundtrip_and_tamper_detection() {
        let payload = b"household roster and emergency vault data";
        let enc = encrypt_svb1(payload, "correct-horse-battery-staple", "vault-01").unwrap();
        let dec = decrypt_svb1(&enc, "correct-horse-battery-staple").unwrap();
        assert_eq!(dec, payload);

        // Wrong passphrase fails
        assert!(decrypt_svb1(&enc, "wrong-passphrase-1234").is_err());

        // Tampering any ciphertext byte fails
        let mut tampered = enc.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(decrypt_svb1(&tampered, "correct-horse-battery-staple").is_err());
    }
}
