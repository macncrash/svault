//! Always-available strictly-offline DFIR/OSINT utility analyzers (zero network syscalls),
//! inspired by `freeze` (`leak_scan`, `email_header`, `codec_kit` / IOC extraction).

use base64::Engine as _;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use svault_core::vault::redact_sensitive_text;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzerResult {
    pub analyzer: String,
    pub network_used: bool,
    pub verdict: String,
    pub findings: Vec<String>,
    pub redacted_preview: String,
    pub metadata: serde_json::Value,
}

pub fn run_offline_analyzer(analyzer: &str, input: &str) -> AnalyzerResult {
    match analyzer {
        "leak_scan" => run_leak_scan(input),
        "email_header" => run_email_header(input),
        "codec_kit" | "ioc_extract" => run_codec_kit(input),
        other => AnalyzerResult {
            analyzer: other.into(),
            network_used: false,
            verdict: "error".into(),
            findings: vec![format!("unknown offline analyzer '{other}'; available: leak_scan, email_header, codec_kit")],
            redacted_preview: String::new(),
            metadata: serde_json::json!({}),
        },
    }
}

fn run_leak_scan(input: &str) -> AnalyzerResult {
    let redacted = redact_sensitive_text(input);
    let mut findings = Vec::new();
    for marker in [
        "[REDACTED:PRIVATE_KEY]",
        "[REDACTED:AUTH_TOKEN]",
        "[REDACTED:API_KEY]",
        "[REDACTED:JWT]",
        "[REDACTED:SSN]",
        "=[REDACTED]",
    ] {
        let count = redacted.matches(marker).count();
        if count > 0 {
            findings.push(format!("Detected and redacted {count}x {marker}"));
        }
    }
    let verdict = if findings.is_empty() { "clean" } else { "sensitive_secrets_found" };
    AnalyzerResult {
        analyzer: "leak_scan".into(),
        network_used: false,
        verdict: verdict.into(),
        findings,
        redacted_preview: redacted.chars().take(1200).collect(),
        metadata: serde_json::json!({ "input_bytes": input.len() }),
    }
}

fn run_email_header(input: &str) -> AnalyzerResult {
    let mut findings = Vec::new();
    let mut auth_results = Vec::new();
    let mut received_hops = 0usize;
    let mut from_headers = Vec::new();

    for line in input.lines() {
        let low = line.to_ascii_lowercase();
        if low.starts_with("authentication-results:") {
            auth_results.push(line.to_string());
        } else if low.starts_with("received:") {
            received_hops += 1;
        } else if low.starts_with("from:") {
            from_headers.push(line.to_string());
        }
    }

    if from_headers.len() > 1 {
        findings.push(format!("Duplicate From: headers detected ({}) — spoofing risk", from_headers.len()));
    }
    if auth_results.len() > 1 {
        findings.push("Multiple Authentication-Results headers present — trust ONLY top-most MTA header; lower headers may be forged".into());
    }
    let top_auth = auth_results.first().cloned().unwrap_or_default();
    let low_top = top_auth.to_ascii_lowercase();
    if !top_auth.is_empty() {
        if low_top.contains("dmarc=fail") || low_top.contains("spf=fail") || low_top.contains("dkim=fail") {
            findings.push("Top-most Authentication-Results reports SPF/DKIM/DMARC failure".into());
        } else if low_top.contains("dmarc=pass") {
            findings.push("Top-most Authentication-Results reports dmarc=pass".into());
        }
    } else {
        findings.push("No Authentication-Results header found".into());
    }

    let verdict = if findings.iter().any(|f| f.contains("failure") || f.contains("Duplicate")) {
        "suspicious"
    } else {
        "info"
    };

    AnalyzerResult {
        analyzer: "email_header".into(),
        network_used: false,
        verdict: verdict.into(),
        findings,
        redacted_preview: redact_sensitive_text(input).chars().take(800).collect(),
        metadata: serde_json::json!({
            "received_hops": received_hops,
            "from_count": from_headers.len(),
            "auth_results_count": auth_results.len(),
        }),
    }
}

fn run_codec_kit(input: &str) -> AnalyzerResult {
    let trimmed = input.trim();
    let sha256 = hex::encode(Sha256::digest(trimmed.as_bytes()));
    let b3 = blake3::hash(trimmed.as_bytes()).to_hex().to_string();
    let defanged = trimmed
        .replace("https://", "hxxps://")
        .replace("http://", "hxxp://")
        .replace('.', "[.]");
    let refanged = trimmed
        .replace("hxxps://", "https://")
        .replace("hxxp://", "http://")
        .replace("[.]", ".");

    let b64_decoded = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| redact_sensitive_text(&s));

    let ip_re = Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").unwrap();
    let ips: Vec<String> = ip_re
        .find_iter(&refanged)
        .map(|m| m.as_str().to_string())
        .take(20)
        .collect();

    let mut findings = vec![
        format!("SHA-256: {sha256}"),
        format!("BLAKE3:  {b3}"),
    ];
    if !ips.is_empty() {
        findings.push(format!("Extracted IPv4 observables: {}", ips.join(", ")));
    }
    if let Some(ref dec) = b64_decoded {
        findings.push(format!("Base64 decoded (redacted): {}", dec.chars().take(200).collect::<String>()));
    }

    AnalyzerResult {
        analyzer: "codec_kit".into(),
        network_used: false,
        verdict: "ok".into(),
        findings,
        redacted_preview: redact_sensitive_text(&defanged).chars().take(600).collect(),
        metadata: serde_json::json!({
            "sha256": sha256,
            "blake3": b3,
            "defanged": redact_sensitive_text(&defanged),
            "refanged": redact_sensitive_text(&refanged),
            "ipv4_count": ips.len(),
            "base64_decoded": b64_decoded,
        }),
    }
}
