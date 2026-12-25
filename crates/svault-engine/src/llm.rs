//! Built-in + BYO `LlmRouter` wired strictly through `svault-net::PolicyHttpClient`.
//!
//! Supports:
//! - `none` (default deterministic offline mode)
//! - `local` / `lan` OpenAI-compatible servers (e.g. `http://127.0.0.1:11434` or a user-pinned `--llm-origin` LAN server)
//! - Origin-change API key wipe (prevents credential exfiltration when switching base URLs)

use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use svault_net::{canonical_origin, NetworkGate, PermitScope, PolicyHttpClient};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub mode: String, // "none" | "local" | "lan"
    pub base_url: String,
    pub model: String,
    #[serde(skip_serializing)]
    pub api_key: Option<String>,
    pub api_key_configured: bool,
    pub available_models: Vec<String>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            mode: "none".into(),
            base_url: "http://127.0.0.1:11434".into(),
            model: String::new(),
            api_key: None,
            api_key_configured: false,
            available_models: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateLlmConfigReq {
    pub mode: String,
    pub base_url: String,
    pub model: Option<String>,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String, // "user" | "assistant" only from clients
    pub content: String,
}

pub struct LlmRouter {
    config: RwLock<LlmConfig>,
    gate: Arc<NetworkGate>,
    http: PolicyHttpClient,
}

impl LlmRouter {
    pub fn new(initial: LlmConfig, gate: Arc<NetworkGate>) -> Self {
        let http = PolicyHttpClient::new(
            Duration::from_secs(45),
            gate.ceiling().socks5h_proxy.clone(),
        );
        Self {
            config: RwLock::new(initial),
            gate,
            http,
        }
    }

    pub fn config(&self) -> LlmConfig {
        let mut c = self.config.read().unwrap_or_else(|e| e.into_inner()).clone();
        c.api_key_configured = c.api_key.is_some();
        c
    }

    /// Update LLM config, wiping any stored API key whenever scheme/host/port changes!
    pub fn update_config(&self, req: UpdateLlmConfigReq) -> Result<LlmConfig> {
        let mode = match req.mode.as_str() {
            "none" | "local" | "lan" => req.mode.clone(),
            other => bail!("unsupported LLM mode: {other}"),
        };
        let new_url = req.base_url.trim().trim_end_matches('/').to_string();
        if mode != "none" {
            let parsed = Url::parse(&new_url)?;
            let _ = canonical_origin(&parsed)?;
        }

        let mut guard = self.config.write().unwrap_or_else(|e| e.into_inner());
        let old_origin = Url::parse(&guard.base_url)
            .ok()
            .and_then(|u| canonical_origin(&u).ok());
        let new_origin = Url::parse(&new_url)
            .ok()
            .and_then(|u| canonical_origin(&u).ok());

        if old_origin != new_origin {
            // Wipe stored API key when origin changes (Periodic P0-SEC-2 remediation).
            guard.api_key = None;
            guard.available_models.clear();
        }

        if let Some(k) = req.api_key {
            let trimmed = k.trim();
            if trimmed.is_empty() {
                guard.api_key = None;
            } else if trimmed != "********" {
                guard.api_key = Some(trimmed.to_string());
            }
        }

        guard.mode = mode;
        guard.base_url = new_url;
        if let Some(m) = req.model {
            guard.model = m.trim().to_string();
        }
        guard.api_key_configured = guard.api_key.is_some();
        Ok(guard.clone())
    }

    /// Probe `/v1/models` on the configured local/LAN OpenAI-compatible server.
    pub async fn discover_models(&self) -> Result<Vec<String>> {
        let cfg = self.config();
        if cfg.mode == "none" {
            return Ok(Vec::new());
        }
        let url = format!("{}/v1/models", cfg.base_url.trim_end_matches('/'));
        let permit = self.gate.authorize(&url, PermitScope::LlmLocal, None)?;
        let resp = self.http.get(&url, &permit).await?;
        if resp.status >= 400 {
            bail!("model discovery failed with HTTP {}", resp.status);
        }
        let val: serde_json::Value = serde_json::from_slice(&resp.body)?;
        let models: Vec<String> = val
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("id").and_then(|s| s.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let mut guard = self.config.write().unwrap_or_else(|e| e.into_inner());
        guard.available_models = models.clone();
        if guard.model.is_empty() {
            if let Some(first) = models.first() {
                guard.model = first.clone();
            }
        }
        Ok(models)
    }

    /// Call `/v1/chat/completions` on the configured local/LAN backend with strict context grounding.
    pub async fn complete_grounded(
        &self,
        system_prompt: &str,
        history: &[ChatMessage],
        user_prompt: &str,
    ) -> Result<(String, String)> {
        let mut cfg = self.config();
        if cfg.mode == "none" {
            bail!("LLM mode is set to 'none' (offline deterministic mode)");
        }
        if cfg.model.is_empty() {
            let discovered = self.discover_models().await?;
            if let Some(first) = discovered.first() {
                cfg.model = first.clone();
            } else {
                bail!("no model configured and /v1/models returned empty");
            }
        }

        let url = format!("{}/v1/chat/completions", cfg.base_url.trim_end_matches('/'));
        let permit = self.gate.authorize(&url, PermitScope::LlmLocal, None)?;

        let mut msgs = vec![serde_json::json!({
            "role": "system",
            "content": system_prompt,
        })];
        for h in history.iter().take(12) {
            if h.role == "user" || h.role == "assistant" {
                msgs.push(serde_json::json!({
                    "role": h.role,
                    "content": h.content,
                }));
            }
        }
        msgs.push(serde_json::json!({
            "role": "user",
            "content": user_prompt,
        }));

        let payload = serde_json::json!({
            "model": cfg.model,
            "messages": msgs,
            "temperature": 0.2,
            "max_tokens": 900,
        });

        let mut headers = Vec::new();
        if let Some(ref key) = cfg.api_key {
            headers.push(("Authorization".into(), format!("Bearer {key}")));
        }

        let resp = self
            .http
            .post_json(&url, serde_json::to_vec(&payload)?, &headers, &permit)
            .await?;
        if resp.status >= 400 {
            bail!("LLM server returned HTTP {}", resp.status);
        }
        let val: serde_json::Value = serde_json::from_slice(&resp.body)?;
        let content = val
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow::anyhow!("LLM returned empty assistant content"))?;

        Ok((content, cfg.model))
    }
}
