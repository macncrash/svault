#![forbid(unsafe_code)]

//! `svault-net` — The sole network-egress crate in SVault.
//!
//! Enforces a 3-gate air-gap-first security ceiling:
//! 1. Startup `Ceiling` (fixed from CLI/env at launch; never widenable via HTTP/MCP)
//! 2. Runtime `NetworkSwitch` (always boots `AirGap`)
//! 3. Scoped `Grant` -> private `EgressPermit` (required by `PolicyHttpClient`)
//!
//! Uses pure-Rust `rustls` with DNS pre-resolution, SSRF filtering, exact IP pinning,
//! zero auto-redirects, HTTP/1.1 only, and streaming byte caps (no `curl` subprocess).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::RwLock;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::redirect::Policy as RedirectPolicy;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("network egress denied: {0}")]
    Denied(String),
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("SSRF blocked host/IP: {0}")]
    SsrfBlocked(String),
    #[error("DNS resolution failed for {0}: {1}")]
    DnsFailed(String, String),
    #[error("response exceeded byte cap of {0} bytes")]
    BodyTooLarge(usize),
    #[error("HTTP transport error: {0}")]
    Http(String),
    #[error("remote peer IP mismatch (expected pinned {expected}, got {actual})")]
    PinMismatch { expected: IpAddr, actual: IpAddr },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkSwitch {
    AirGap,
    Online,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermitScope {
    /// Pinned local/LAN OpenAI-compatible LLM origin (e.g. `http://127.0.0.1:11434` or a user-pinned LAN server)
    LlmLocal,
    /// Public internet pack / store fetch (HTTPS-only, public IPs only)
    PackFetch,
    /// Public internet situational feed fetch (HTTPS-only, public IPs only)
    FeedFetch,
    /// Explicit user-approved OSINT / web posture probe (public IPs only)
    OsintProbe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkCeiling {
    /// Whether general outbound internet egress is permitted at all (CLI `--allow-network`).
    pub allow_internet: bool,
    /// Explicit pinned origins permitted for `LlmLocal` (loopback + optional user-configured `--llm-origin` LAN server).
    pub pinned_llm_origins: Vec<String>,
    /// Optional `socks5h://` proxy URL (only `socks5h://` is accepted to prevent local DNS leaks).
    pub socks5h_proxy: Option<String>,
}

impl Default for NetworkCeiling {
    fn default() -> Self {
        Self {
            allow_internet: false,
            pinned_llm_origins: vec![
                "http://127.0.0.1:11434".to_string(),
                "http://127.0.0.1:8080".to_string(),
            ],
            socks5h_proxy: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Grant {
    pub scope: PermitScope,
    pub allowed_hosts: Vec<String>,
    pub max_bytes: usize,
    pub expires_at: Instant,
}

/// Opaque capability token. Only `NetworkGate::authorize` can construct it.
#[derive(Debug, Clone)]
pub struct EgressPermit {
    scope: PermitScope,
    max_bytes: usize,
    allow_private_ip: bool,
    require_https: bool,
}

impl EgressPermit {
    pub fn scope(&self) -> &PermitScope {
        &self.scope
    }
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub ceiling_allow_internet: bool,
    pub switch: NetworkSwitch,
    pub pinned_llm_origins: Vec<String>,
    pub socks5h_proxy_configured: bool,
}

pub struct NetworkGate {
    ceiling: NetworkCeiling,
    switch: RwLock<NetworkSwitch>,
}

impl NetworkGate {
    pub fn new(ceiling: NetworkCeiling) -> Result<Self, NetError> {
        if let Some(ref p) = ceiling.socks5h_proxy {
            if !p.starts_with("socks5h://") {
                return Err(NetError::Denied(
                    "only socks5h:// proxies are permitted (prevents local DNS leaks)".into(),
                ));
            }
        }
        Ok(Self {
            ceiling,
            // Always boot in AirGap mode regardless of ceiling!
            switch: RwLock::new(NetworkSwitch::AirGap),
        })
    }

    pub fn status(&self) -> NetworkStatus {
        let sw = *self.switch.read().unwrap_or_else(|e| e.into_inner());
        NetworkStatus {
            ceiling_allow_internet: self.ceiling.allow_internet,
            switch: sw,
            pinned_llm_origins: self.ceiling.pinned_llm_origins.clone(),
            socks5h_proxy_configured: self.ceiling.socks5h_proxy.is_some(),
        }
    }

    pub fn set_switch(&self, next: NetworkSwitch) -> Result<NetworkSwitch, NetError> {
        if next == NetworkSwitch::Online && !self.ceiling.allow_internet {
            return Err(NetError::Denied(
                "air-gapped at startup: restart with --allow-network to permit Online mode".into(),
            ));
        }
        let mut guard = self.switch.write().unwrap_or_else(|e| e.into_inner());
        *guard = next;
        Ok(*guard)
    }

    pub fn ceiling(&self) -> &NetworkCeiling {
        &self.ceiling
    }

    /// Authorize an outbound request.
    ///
    /// - `LlmLocal` is permitted ONLY if the exact origin (scheme + host + port) is in
    ///   `ceiling.pinned_llm_origins` (does not require public internet switch, so a user's
    ///   pinned local/LAN inference server works while air-gapped
    ///   from the public internet!).
    /// - All other scopes require `ceiling.allow_internet == true`, `switch == Online`, and an
    ///   unexpired matching `Grant`.
    pub fn authorize(
        &self,
        url_str: &str,
        scope: PermitScope,
        grant: Option<&Grant>,
    ) -> Result<EgressPermit, NetError> {
        let parsed = Url::parse(url_str).map_err(|e| NetError::InvalidUrl(e.to_string()))?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(NetError::InvalidUrl(
                "URL userinfo (user:pass@) is forbidden".into(),
            ));
        }

        if scope == PermitScope::LlmLocal {
            let origin = canonical_origin(&parsed)?;
            let matched = self
                .ceiling
                .pinned_llm_origins
                .iter()
                .filter_map(|s| Url::parse(s).ok().and_then(|u| canonical_origin(&u).ok()))
                .any(|allowed| allowed == origin);
            if !matched {
                return Err(NetError::Denied(format!(
                    "origin {origin} is not in pinned_llm_origins (pass --llm-origin {origin} at startup)"
                )));
            }
            return Ok(EgressPermit {
                scope,
                max_bytes: 16 * 1024 * 1024,
                allow_private_ip: true,
                require_https: false,
            });
        }

        if !self.ceiling.allow_internet {
            return Err(NetError::Denied(
                "startup air-gap ceiling blocks internet egress".into(),
            ));
        }
        let sw = *self.switch.read().unwrap_or_else(|e| e.into_inner());
        if sw != NetworkSwitch::Online {
            return Err(NetError::Denied(
                "runtime switch is in AirGap mode; enable Online switch first".into(),
            ));
        }
        let g = grant.ok_or_else(|| NetError::Denied("missing scoped egress grant".into()))?;
        if g.scope != scope {
            return Err(NetError::Denied("grant scope mismatch".into()));
        }
        if Instant::now() > g.expires_at {
            return Err(NetError::Denied("egress grant has expired".into()));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| NetError::InvalidUrl("missing host".into()))?
            .to_ascii_lowercase();
        if !g.allowed_hosts.is_empty()
            && !g
                .allowed_hosts
                .iter()
                .any(|h| h.eq_ignore_ascii_case(&host))
        {
            return Err(NetError::Denied(format!(
                "host {host} not covered by grant allowlist"
            )));
        }

        Ok(EgressPermit {
            scope,
            max_bytes: g.max_bytes.min(64 * 1024 * 1024),
            allow_private_ip: false,
            require_https: true,
        })
    }
}

pub fn canonical_origin(u: &Url) -> Result<String, NetError> {
    let scheme = u.scheme();
    if scheme != "http" && scheme != "https" {
        return Err(NetError::InvalidUrl(format!("disallowed scheme: {scheme}")));
    }
    let host = u
        .host_str()
        .ok_or_else(|| NetError::InvalidUrl("missing host".into()))?
        .to_ascii_lowercase();
    let port = u
        .port_or_known_default()
        .ok_or_else(|| NetError::InvalidUrl("missing port".into()))?;
    Ok(format!("{scheme}://{host}:{port}"))
}

/// Validate host string against obfuscated IP encodings (decimal/hex/octal/short IPv4, percent-encoding).
pub fn validate_host_syntax(host: &str) -> Result<(), NetError> {
    if host.is_empty() || host.contains('%') || host.chars().any(|c| c.is_control()) {
        return Err(NetError::SsrfBlocked(format!("malformed host: {host}")));
    }
    let trimmed = host.trim_matches(|c| c == '[' || c == ']');
    // Reject pure integer decimal/hex IPv4 (e.g., 2130706433 or 0x7f000001)
    if trimmed.chars().all(|c| c.is_ascii_digit())
        || trimmed.starts_with("0x")
        || trimmed.starts_with("0X")
    {
        return Err(NetError::SsrfBlocked(format!(
            "obfuscated numeric host rejected: {host}"
        )));
    }
    // Reject octal / hex / short-form dotted IPv4 (e.g., 0177.0.0.1, 0x7f.0.0.1, 127.1)
    let segs: Vec<&str> = trimmed.split('.').collect();
    let all_num_like = !segs.is_empty()
        && segs.iter().all(|seg| {
            !seg.is_empty()
                && (seg.chars().all(|c| c.is_ascii_digit())
                    || ((seg.starts_with("0x") || seg.starts_with("0X"))
                        && seg.len() > 2
                        && seg[2..].chars().all(|c| c.is_ascii_hexdigit())))
        });
    if all_num_like {
        let has_obfuscated = segs.len() != 4
            || segs.iter().any(|seg| {
                seg.starts_with("0x")
                    || seg.starts_with("0X")
                    || (seg.len() > 1 && seg.starts_with('0'))
            });
        if has_obfuscated {
            return Err(NetError::SsrfBlocked(format!(
                "obfuscated IPv4 host rejected: {host}"
            )));
        }
    }
    Ok(())
}

/// Returns `true` if the IP address is non-public / SSRF-dangerous.
pub fn is_disallowed_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_disallowed_v4(v4),
        IpAddr::V6(v6) => is_disallowed_v6(v6),
    }
}

fn is_disallowed_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        // CGNAT 100.64.0.0/10
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
        // Benchmarking 198.18.0.0/15
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        // Reserved 240.0.0.0/4 & 0.0.0.0/8
        || o[0] == 0
        || o[0] >= 240
}

fn is_disallowed_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_v4(v4);
    }
    let s = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique Local fc00::/7
        || (s[0] & 0xfe00) == 0xfc00
        // Link-local fe80::/10
        || (s[0] & 0xffc0) == 0xfe80
        // NAT64 well-known prefix 64:ff9b::/96 & local-use 64:ff9b:1::/48
        || (s[0] == 0x0064 && s[1] == 0xff9b)
        // 6to4 2002::/16
        || s[0] == 0x2002
        // Teredo 2001:0000::/32
        || (s[0] == 0x2001 && s[1] == 0x0000)
        // Documentation 2001:db8::/32
        || (s[0] == 0x2001 && s[1] == 0x0db8)
        // Discard / SIIT 100::/64
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub remote_ip: Option<IpAddr>,
    pub content_type: Option<String>,
}

/// Pure-Rust `rustls` pinned-IP HTTP/1.1 client (zero `curl` subprocesses, zero auto-redirects).
pub struct PolicyHttpClient {
    timeout: Duration,
    socks5h_proxy: Option<String>,
}

impl PolicyHttpClient {
    pub fn new(timeout: Duration, socks5h_proxy: Option<String>) -> Self {
        Self {
            timeout,
            socks5h_proxy,
        }
    }

    pub async fn get(&self, url_str: &str, permit: &EgressPermit) -> Result<HttpResponse, NetError> {
        self.request(reqwest::Method::GET, url_str, None, &[], permit)
            .await
    }

    pub async fn post_json(
        &self,
        url_str: &str,
        json_body: Vec<u8>,
        headers: &[(String, String)],
        permit: &EgressPermit,
    ) -> Result<HttpResponse, NetError> {
        self.request(
            reqwest::Method::POST,
            url_str,
            Some(json_body),
            headers,
            permit,
        )
        .await
    }

    async fn request(
        &self,
        method: reqwest::Method,
        url_str: &str,
        body: Option<Vec<u8>>,
        extra_headers: &[(String, String)],
        permit: &EgressPermit,
    ) -> Result<HttpResponse, NetError> {
        let parsed = Url::parse(url_str).map_err(|e| NetError::InvalidUrl(e.to_string()))?;
        if permit.require_https && parsed.scheme() != "https" {
            return Err(NetError::Denied(
                "HTTPS is required for this egress scope".into(),
            ));
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| NetError::InvalidUrl("missing host".into()))?;
        validate_host_syntax(host)?;
        let port = parsed
            .port_or_known_default()
            .ok_or_else(|| NetError::InvalidUrl("missing port".into()))?;

        // Pre-resolve DNS and validate EVERY returned IP before connecting.
        let mut pinned_addr: Option<SocketAddr> = None;
        let mut builder = reqwest::Client::builder()
            .redirect(RedirectPolicy::none())
            .http1_only()
            .no_proxy()
            .user_agent("SVault/0.1")
            .timeout(self.timeout);

        if let Some(ref proxy_url) = self.socks5h_proxy {
            if !permit.allow_private_ip {
                let proxy = reqwest::Proxy::all(proxy_url)
                    .map_err(|e| NetError::Denied(format!("invalid proxy: {e}")))?;
                builder = builder.proxy(proxy);
            }
        } else {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
                .await
                .map_err(|e| NetError::DnsFailed(host.to_string(), e.to_string()))?
                .collect();
            if addrs.is_empty() {
                return Err(NetError::DnsFailed(
                    host.to_string(),
                    "no addresses returned".into(),
                ));
            }
            if !permit.allow_private_ip {
                for a in &addrs {
                    if is_disallowed_public_ip(a.ip()) {
                        return Err(NetError::SsrfBlocked(format!(
                            "{host} resolved to disallowed IP {}",
                            a.ip()
                        )));
                    }
                }
            }
            let chosen = addrs[0];
            pinned_addr = Some(chosen);
            builder = builder.resolve(host, chosen);
        }

        let client = builder
            .build()
            .map_err(|e| NetError::Http(format!("client build failed: {e}")))?;

        let mut req = client.request(method, parsed);
        if let Some(bytes) = body {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(bytes);
        }
        for (k, v) in extra_headers {
            req = req.header(k.as_str(), v.as_str());
        }

        let resp = req
            .send()
            .await
            .map_err(|e| NetError::Http(e.to_string()))?;

        let remote_ip = resp.remote_addr().map(|sa| sa.ip());
        if let (Some(expected), Some(actual)) = (pinned_addr, remote_ip) {
            if expected.ip() != actual {
                return Err(NetError::PinMismatch {
                    expected: expected.ip(),
                    actual,
                });
            }
        }

        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        // Streaming byte-cap enforcement before full buffering!
        let mut out = Vec::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| NetError::Http(e.to_string()))?;
            if out.len().saturating_add(chunk.len()) > permit.max_bytes {
                return Err(NetError::BodyTooLarge(permit.max_bytes));
            }
            out.extend_from_slice(&chunk);
        }

        Ok(HttpResponse {
            status,
            body: out,
            remote_ip,
            content_type,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airgap_blocks_internet_and_switch_escalation() {
        let gate = NetworkGate::new(NetworkCeiling::default()).unwrap();
        assert_eq!(gate.status().switch, NetworkSwitch::AirGap);
        assert!(gate.set_switch(NetworkSwitch::Online).is_err());

        let grant = Grant {
            scope: PermitScope::PackFetch,
            allowed_hosts: vec!["example.org".into()],
            max_bytes: 1024,
            expires_at: Instant::now() + Duration::from_secs(60),
        };
        assert!(gate
            .authorize("https://example.org/pack.toml", PermitScope::PackFetch, Some(&grant))
            .is_err());
    }

    #[test]
    fn pinned_lan_llm_allowed_while_airgapped_from_internet() {
        let mut ceil = NetworkCeiling::default();
        ceil.pinned_llm_origins
            .push("http://198.51.100.10:8200".into());
        let gate = NetworkGate::new(ceil).unwrap();
        // Still AirGap for internet, yet pinned local AI backend is permitted for LlmLocal!
        assert!(gate
            .authorize("http://198.51.100.10:8200/v1/models", PermitScope::LlmLocal, None)
            .is_ok());
        // Unpinned host is strictly refused!
        assert!(gate
            .authorize("http://198.51.100.99:8200/v1/models", PermitScope::LlmLocal, None)
            .is_err());
    }

    #[test]
    fn ssrf_blocks_private_cgnat_nat64_and_obfuscated_hosts() {
        assert!(is_disallowed_public_ip("127.0.0.1".parse().unwrap()));
        assert!(is_disallowed_public_ip("10.0.0.1".parse().unwrap()));
        assert!(is_disallowed_public_ip("169.254.169.254".parse().unwrap()));
        assert!(is_disallowed_public_ip("100.64.0.1".parse().unwrap()));
        assert!(is_disallowed_public_ip("64:ff9b::1.2.3.4".parse().unwrap()));
        assert!(is_disallowed_public_ip("2002:c0a8:0101::1".parse().unwrap()));
        assert!(!is_disallowed_public_ip("93.184.216.34".parse().unwrap()));

        assert!(validate_host_syntax("2130706433").is_err());
        assert!(validate_host_syntax("0x7f.0.0.1").is_err());
        assert!(validate_host_syntax("0177.0.0.1").is_err());
        assert!(validate_host_syntax("local%68ost").is_err());
        assert!(validate_host_syntax("example.org").is_ok());
    }

    #[test]
    fn rejects_non_socks5h_proxy() {
        let mut ceil = NetworkCeiling::default();
        ceil.socks5h_proxy = Some("http://127.0.0.1:8080".into());
        assert!(NetworkGate::new(ceil.clone()).is_err());

        ceil.socks5h_proxy = Some("socks5h://127.0.0.1:9050".into());
        assert!(NetworkGate::new(ceil).is_ok());
    }
}
