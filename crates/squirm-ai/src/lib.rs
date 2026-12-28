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
    base_url: String,
    api_key: Option<String>,
    model: String,
    http: reqwest::Client,
}

impl Client {
    pub fn new(cfg: &squirm_config::ProviderConfig) -> Result<Self, AiError> {
        if cfg.base_url.trim().is_empty() {
            return Err(AiError::NoEndpoint);
        }
        // Enforce the transport policy at the chokepoint: parse the URL and
        // refuse plaintext (and odd schemes) to non-loopback hosts *before*
        // any request can carry a bearer key.
        let url = reqwest::Url::parse(cfg.base_url.trim())
            .map_err(|e| AiError::Rejected(format!("base_url is not a valid URL: {e}")))?;
        let host = url.host_str().unwrap_or("");
        if !squirm_net::scheme_allowed(url.scheme(), host) {
            return Err(AiError::Rejected(format!(
                "{}://{} — http:// is only allowed for loopback hosts (127.0.0.0/8, ::1, localhost); use https:// for anything else",
                url.scheme(),
                host
            )));
        }
        let http = squirm_net::build_http_client()?;
        Ok(Self {
            base_url: cfg.base_url.trim_end_matches('/').to_string(),
            api_key: cfg.api_key.clone(),
            model: cfg.model.clone(),
            http,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Non-streaming completion: send the full history, get the assistant
    /// reply. Streaming (SSE) replaces this in a later alpha; the signature
    /// is deliberately history-in/out so callers don't change.
    pub async fn chat(&self, messages: &[ChatMessage]) -> Result<String, AiError> {
        let body = ChatRequest {
            model: self.model.clone(),
            messages: messages.to_vec(),
            temperature: None,
            max_tokens: None,
            stream: false,
        };
        let mut req = self
            .http
            .post(format!("{}/chat/completions", self.base_url))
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
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AiError::Malformed(e.to_string()))?;
        v.pointer("/choices/0/message/content")
            .and_then(|c| c.as_str())
            .map(String::from)
            .ok_or_else(|| AiError::Malformed("no choices[0].message.content".into()))
    }

    /// GET /models — used as both a capability probe and a health check.
    pub async fn list_models(&self) -> Result<Vec<String>, AiError> {
        let mut req = self.http.get(format!("{}/models", self.base_url));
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
        let v: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AiError::Malformed(e.to_string()))?;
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
    fn caps_error_bodies() {
        let big = cap_body("x".repeat(5000));
        assert!(big.len() < 2200 && big.ends_with("…[truncated]"));
    }
}
