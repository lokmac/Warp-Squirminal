//! squirm-ai — client for any OpenAI-compatible endpoint.
//!
//! "OpenAI-compatible" here means the open standard (Chat Completions and
//! `/models` on an HTTP endpoint), not a dependency on OpenAI the company.
//! Targets: Ollama, vLLM, llama.cpp server, LM Studio, LiteLLM, LocalAI,
//! or any router on the LAN. The endpoint is pure configuration.
//!
//! Privacy rule: this crate talks to exactly one URL — the configured
//! endpoint. There is no telemetry, no update ping, no fallback to a
//! vendor cloud. If the endpoint is unreachable, we say so.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Role of a chat message (OpenAI wire format).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn system(s: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: s.into(),
        }
    }
    pub fn user(s: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: s.into(),
        }
    }
    pub fn assistant(s: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: s.into(),
        }
    }
}

/// Request body for `POST {base_url}/chat/completions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    pub stream: bool,
}

/// Token usage as reported by the endpoint's `usage` block. Optional:
/// some OpenAI-compatible servers omit it; the dashboard then falls back
/// to a chars/4 estimate (squirm-dashboard::estimate_tokens).
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
}

/// A completion result: reply text plus usage when the endpoint reported it.
#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: String,
    pub usage: Option<Usage>,
}

/// One streamed delta chunk (SSE `data:` payload).
#[derive(Debug, Clone, Deserialize)]
pub struct ChatChunk {
    #[serde(default)]
    pub choices: Vec<ChunkChoice>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChunkChoice {
    #[serde(default)]
    pub delta: ChunkDelta,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ChunkDelta {
    #[serde(default)]
    pub content: Option<String>,
}

#[derive(Debug, Error)]
pub enum AiError {
    #[error("endpoint unreachable: {0}")]
    Unreachable(String),
    #[error("endpoint returned {status}: {body}")]
    Http { status: u16, body: String },
    #[error("malformed response from endpoint: {0}")]
    Malformed(String),
    #[error("no endpoint configured — set [provider] base_url in squirm.toml")]
    NoEndpoint,
    #[error("endpoint rejected: {0}")]
    Rejected(String),
    #[error(transparent)]
    Net(#[from] squirm_net::NetError),
}

/// Cap error bodies from the endpoint before they reach logs/UI (2 KiB).
fn cap_body(mut body: String) -> String {
    const LIMIT: usize = 2048;
    if body.len() > LIMIT {
        body.truncate(LIMIT);
        body.push_str(" …[truncated]");
    }
    body
}

/// The client. v0.1 ships the request/response types and a liveness probe;
/// streaming chat lands in the next alpha.
pub struct Client {
    /// Parsed, validated endpoint base with a trailing slash; request paths
    /// are joined onto it (never string-formatted).
    base: reqwest::Url,
    api_key: Option<String>,
    model: String,
    http: reqwest::Client,
}

/// Hard cap on endpoint response bodies (32 MiB). A hostile or broken
/// endpoint must not be able to OOM the terminal.
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

impl Client {
    pub fn new(cfg: &squirm_config::ProviderConfig) -> Result<Self, AiError> {
        if cfg.base_url.trim().is_empty() {
            return Err(AiError::NoEndpoint);
        }
        // Enforce the transport policy at the chokepoint: parse the URL and
        // refuse plaintext (and odd schemes) to non-loopback hosts *before*
        // any request can carry a bearer key.
        let mut url = reqwest::Url::parse(cfg.base_url.trim())
            .map_err(|e| AiError::Rejected(format!("base_url is not a valid URL: {e}")))?;
        let host = url.host_str().unwrap_or("");
        if !squirm_net::scheme_allowed(url.scheme(), host) {
            return Err(AiError::Rejected(format!(
                "{}://{} — http:// is only allowed for loopback hosts (127.0.0.0/8, ::1, localhost); use https:// for anything else",
                url.scheme(),
                host
            )));
        }
        // A base URL must be a pure origin+path: userinfo would leak into
        // reqwest error strings (which we print), and query/fragment would
        // corrupt joined request paths.
        if !url.username().is_empty() || url.password().is_some() {
            return Err(AiError::Rejected(
                "base_url must not embed credentials (user:pass@host); use api_key or SQUIRM_API_KEY".into(),
            ));
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(AiError::Rejected(
                "base_url must not contain a query string or fragment".into(),
            ));
        }
        if !url.path().ends_with('/') {
            url.set_path(&format!("{}/", url.path()));
        }
        let http = squirm_net::build_http_client()?;
        Ok(Self {
            base: url,
            api_key: cfg.api_key.clone(),
            model: cfg.model.clone(),
            http,
        })
    }

    /// Build from the full app config, applying the documented
    /// `SQUIRM_API_KEY` environment fallback (docs/SECURITY.md).
    pub fn from_config(cfg: &squirm_config::SquirmConfig) -> Result<Self, AiError> {
        let mut provider = cfg.provider.clone();
        if provider.api_key.is_none() {
            provider.api_key = cfg.effective_api_key();
        }
        Self::new(&provider)
    }

    fn endpoint(&self, path: &str) -> Result<reqwest::Url, AiError> {
        self.base
            .join(path)
            .map_err(|e| AiError::Rejected(format!("bad endpoint path: {e}")))
    }

    /// Read a JSON body with a hard size cap: a hostile or broken endpoint
    /// must not be able to OOM the terminal.
    async fn read_json(resp: reqwest::Response) -> Result<serde_json::Value, AiError> {
        let mut resp = resp;
        let mut buf: Vec<u8> = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| AiError::Malformed(e.to_string()))?
        {
            if buf.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(AiError::Malformed(format!(
                    "response exceeds {} MiB cap",
                    MAX_RESPONSE_BYTES / (1024 * 1024)
                )));
            }
            buf.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&buf).map_err(|e| AiError::Malformed(e.to_string()))
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Non-streaming completion: send the full history, get the assistant
    /// reply. Streaming (SSE) replaces this in a later alpha; the signature
    /// is deliberately history-in/out so callers don't change.
    pub async fn chat(&self, messages: &[ChatMessage]) -> Result<String, AiError> {
        Ok(self.chat_with_usage(messages).await?.content)
    }

    /// Same as [`Self::chat`] but keeps the endpoint's `usage` block so the
    /// dashboard can count tokens per model in real time.
    pub async fn chat_with_usage(&self, messages: &[ChatMessage]) -> Result<ChatResponse, AiError> {
        let body = ChatRequest {
            model: self.model.clone(),
            messages: messages.to_vec(),
            temperature: None,
            max_tokens: None,
            stream: false,
        };
        let mut req = self
            .http
            .post(self.endpoint("chat/completions")?)
            .json(&body);
        if let Some(k) = &self.api_key {
            req = req.bearer_auth(k);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AiError::Unreachable(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let body = cap_body(resp.text().await.unwrap_or_default());
            return Err(AiError::Http {
                status: status.as_u16(),
                body,
            });
        }
        let v = Self::read_json(resp).await?;
        let content = v
            .pointer("/choices/0/message/content")
            .and_then(|c| c.as_str())
            .map(String::from)
            .ok_or_else(|| AiError::Malformed("no choices[0].message.content".into()))?;
        let usage = v
            .get("usage")
            .and_then(|u| serde_json::from_value::<Usage>(u.clone()).ok());
        Ok(ChatResponse { content, usage })
    }

    /// GET /models — used as both a capability probe and a health check.
    pub async fn list_models(&self) -> Result<Vec<String>, AiError> {
        // Health probes must fail fast; chat has no total timeout because
        // local generation legitimately takes minutes.
        let mut req = self
            .http
            .get(self.endpoint("models")?)
            .timeout(std::time::Duration::from_secs(30));
        if let Some(k) = &self.api_key {
            req = req.bearer_auth(k);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AiError::Unreachable(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let body = cap_body(resp.text().await.unwrap_or_default());
            return Err(AiError::Http {
                status: status.as_u16(),
                body,
            });
        }
        let v = Self::read_json(resp).await?;
        let models = v
            .get("data")
            .and_then(|d| d.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("id").and_then(|i| i.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(base_url: &str) -> squirm_config::ProviderConfig {
        squirm_config::ProviderConfig {
            base_url: base_url.into(),
            model: "m".into(),
            api_key: None,
            context_window: None,
        }
    }

    #[test]
    fn rejects_empty_endpoint() {
        assert!(matches!(Client::new(&cfg("")), Err(AiError::NoEndpoint)));
    }

    #[test]
    fn rejects_plaintext_to_remote() {
        // The whole point: a bearer key must never leave in cleartext.
        assert!(matches!(
            Client::new(&cfg("http://router.home.lan/v1")),
            Err(AiError::Rejected(_))
        ));
        assert!(matches!(
            Client::new(&cfg("http://127.evil.example/v1")),
            Err(AiError::Rejected(_))
        ));
    }

    #[test]
    fn accepts_loopback_http_and_remote_https() {
        assert!(Client::new(&cfg("http://127.0.0.1:11434/v1")).is_ok());
        assert!(Client::new(&cfg("https://router.home.lan/v1")).is_ok());
    }

    #[test]
    fn rejects_garbage_url() {
        assert!(matches!(
            Client::new(&cfg("not a url")),
            Err(AiError::Rejected(_))
        ));
    }

    #[test]
    fn rejects_urls_with_credentials_or_query() {
        assert!(matches!(
            Client::new(&cfg("http://user:sekret@127.0.0.1:11434/v1")),
            Err(AiError::Rejected(_))
        ));
        assert!(matches!(
            Client::new(&cfg("https://router.example.lan/v1?debug=1")),
            Err(AiError::Rejected(_))
        ));
    }

    #[test]
    fn from_config_applies_env_key_fallback() {
        std::env::set_var("SQUIRM_API_KEY", "sk-env-probe-value");
        let mut app = squirm_config::SquirmConfig::default();
        app.provider.base_url = "http://127.0.0.1:11434/v1".into();
        let c = Client::from_config(&app).unwrap();
        assert_eq!(c.api_key.as_deref(), Some("sk-env-probe-value"));
        std::env::remove_var("SQUIRM_API_KEY");
    }

    #[test]
    fn joins_paths_not_strings() {
        // A base_url with a query would have produced a malformed URL under
        // the old format!() path building; now it is rejected outright, and
        // normal bases join cleanly.
        let c = Client::new(&cfg("https://router.example.lan/v1")).unwrap();
        assert_eq!(
            c.endpoint("chat/completions").unwrap().as_str(),
            "https://router.example.lan/v1/chat/completions"
        );
    }

    #[test]
    fn caps_error_bodies() {
        let big = cap_body("x".repeat(5000));
        assert!(big.len() < 2200 && big.ends_with("…[truncated]"));
    }
}
