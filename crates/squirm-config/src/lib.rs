//! squirm-config — one TOML file, no cloud sync, no account.
//!
//! Search order: `$SQUIRM_CONFIG`, then `$XDG_CONFIG_HOME/squirm/squirm.toml`
//! (macOS: `~/Library/Application Support/squirm/squirm.toml`).
//!
//! ```toml
//! [provider]
//! base_url = "http://127.0.0.1:11434/v1"   # Ollama; any OpenAI-compatible router works
//! model    = "qwen3:32b"
//! # api_key is better left in the environment (SQUIRM_API_KEY) than on disk.
//! ```

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// OpenAI-compatible base URL, e.g. `http://127.0.0.1:11434/v1` or
    /// `https://router.home.lan/v1`.
    #[serde(default)]
    pub base_url: String,
    /// Default model id as reported by the endpoint's /models.
    #[serde(default = "default_model")]
    pub model: String,
    /// Optional API key. If unset, `SQUIRM_API_KEY` is used. Never logged.
    #[serde(default)]
    pub api_key: Option<String>,
    /// Assumed context window in tokens, used only for the Dashboard's
    /// context-% gauge. Endpoints don't reliably report it, so this is
    /// display metadata; unset falls back to 32768.
    #[serde(default)]
    pub context_window: Option<u32>,
}

/// Hand-written Debug so the API key can never leak through logging or
/// `{:?}` formatting — it renders as `[set]` when present.
impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "[set]"))
            .finish()
    }
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            model: default_model(),
            api_key: None,
            context_window: None,
        }
    }
}

fn default_model() -> String {
    "local-model".into() // neutral placeholder; the endpoint decides what exists
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// "auto" | "wayland" | "x11" — GUI front-end backend choice.
    #[serde(default = "default_backend")]
    pub backend: String,
    /// Theme name (built-ins: "squirm-dark", "squirm-light").
    #[serde(default = "default_theme")]
    pub theme: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            backend: default_backend(),
            theme: default_theme(),
        }
    }
}

fn default_backend() -> String {
    "auto".into()
}
fn default_theme() -> String {
    "squirm-dark".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SquirmConfig {
    #[serde(default)]
    pub provider: ProviderConfig,
    #[serde(default)]
    pub ui: UiConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse config: {0}")]
    Parse(String),
}

impl SquirmConfig {
    /// Default config file location (does not require the file to exist).
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("SQUIRM_CONFIG") {
            return Some(PathBuf::from(p));
        }
        dirs::config_dir().map(|d| d.join("squirm").join("squirm.toml"))
    }

    /// Load config, falling back to defaults if no file exists.
    pub fn load() -> Result<Self, ConfigError> {
        let Some(path) = Self::default_path() else {
            return Ok(Self::default());
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| ConfigError::Read {
            path: path.display().to_string(),
            source: e,
        })?;
        toml::from_str(&text).map_err(|e| ConfigError::Parse(format!("{}: {e}", path.display())))
    }

    /// Effective API key: config file first, then environment.
    pub fn effective_api_key(&self) -> Option<String> {
        self.provider
            .api_key
            .clone()
            .or_else(|| std::env::var("SQUIRM_API_KEY").ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_toml() {
        let cfg: SquirmConfig = toml::from_str(
            r#"
            [provider]
            base_url = "http://127.0.0.1:11434/v1"
            model = "qwen3:32b"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.provider.base_url, "http://127.0.0.1:11434/v1");
        assert_eq!(cfg.provider.model, "qwen3:32b");
        assert_eq!(cfg.ui.backend, "auto");
    }

    #[test]
    fn defaults_when_empty() {
        let cfg: SquirmConfig = toml::from_str("").unwrap();
        assert!(cfg.provider.base_url.is_empty());
    }

    #[test]
    fn debug_never_prints_the_api_key() {
        let cfg: SquirmConfig = toml::from_str(
            r#"
            [provider]
            base_url = "https://router.example.lan/v1"
            api_key = "sk-super-secret-value"
            "#,
        )
        .unwrap();
        let shown = format!("{cfg:?}");
        assert!(
            !shown.contains("sk-super-secret-value"),
            "key leaked: {shown}"
        );
        assert!(shown.contains("[set]"));
    }
}
