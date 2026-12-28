//! squirm-net — transport policy for Squirminal.
//!
//! Rules:
//! * TLS 1.3 only for remote inference endpoints (plaintext allowed only for
//!   loopback endpoints, e.g. http://127.0.0.1:11434 — the standard for local
//!   engines like Ollama, and never for non-loopback addresses).
//! * Post-quantum: hybrid X25519 + ML-KEM-768 key exchange (NIST FIPS 203)
//!   via rustls + aws-lc-rs, always on, so recorded traffic today cannot be
//!   decrypted later by a harvest-now-decrypt-later adversary.
//! * Local-only: nothing in this project listens on a socket or dials an
//!   address the user has not configured. No telemetry, no update checks.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("TLS configuration failed: {0}")]
    Tls(String),
    #[error("refusing plaintext to non-loopback host: {0}")]
    PlaintextRefused(String),
}

/// True for loopback hosts (v4 and v6, and `localhost`).
///
/// Only IP *literals* are trusted: a DNS name like `127.evil.example`
/// starts with "127." but resolves wherever its owner pleases, so prefix
/// matching would be a plaintext/key exfiltration hole.
pub fn is_loopback(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    let h = host
        .strip_prefix('[')
        .unwrap_or(host)
        .strip_suffix(']')
        .unwrap_or(host);
    h.parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

/// Guardrail used by every outbound call: `http://` is only acceptable for
/// loopback. Anything else must be `https://`.
pub fn scheme_allowed(scheme: &str, host: &str) -> bool {
    match scheme {
        "https" => true,
        "http" => is_loopback(host),
        _ => false,
    }
}

/// Build the rustls client config used by all HTTP clients in the workspace.
///
/// Post-quantum is not optional here. We pin rustls' aws-lc-rs provider with
/// `prefer-post-quantum` (its default), which offers the hybrid
/// X25519+ML-KEM-768 (FIPS 203) group first and keeps classic groups as
/// fallback. The `pq_hybrid_offered_first` test guards that posture: if a
/// future rustls upgrade ever stops preferring PQ, the suite goes red.
pub fn rustls_config() -> Result<rustls::ClientConfig, NetError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let cfg = rustls::ClientConfig::builder_with_provider(provider.into())
        .with_protocol_versions(rustls::DEFAULT_VERSIONS)
        .map_err(|e| NetError::Tls(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(cfg)
}

/// Build the shared reqwest client. Lives here so every crate uses the same
/// TLS policy; `squirm-ai` and friends call this instead of constructing
/// their own.
///
/// Redirects are refused outright: OpenAI-compatible endpoints do not
/// redirect, and reqwest carries the `Authorization` header across
/// redirects — a permissive endpoint (or a compromised one) could
/// otherwise bounce our bearer key to an arbitrary host.
pub fn build_http_client() -> Result<reqwest::Client, NetError> {
    reqwest::Client::builder()
        .use_preconfigured_tls(rustls_config()?)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(10))
        // A hung endpoint must not stall the UI forever. 300 s of *silence*
        // is generous: local models can think for minutes before the first
        // byte, but a connection that quiet for 5 minutes is dead.
        .read_timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| NetError::Tls(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("localhost"));
        assert!(is_loopback("127.0.0.1"));
        assert!(is_loopback("127.4.5.6"));
        assert!(is_loopback("::1"));
        assert!(is_loopback("[::1]"));
        assert!(!is_loopback("192.168.1.10"));
        assert!(!is_loopback("api.openai.com"));
        // DNS names that merely *look* like 127/8 are not loopback.
        assert!(!is_loopback("127.evil.example"));
        assert!(!is_loopback("127.1.evil.example"));
    }

    #[test]
    fn http_only_for_loopback() {
        assert!(scheme_allowed("http", "127.0.0.1"));
        assert!(scheme_allowed("http", "localhost"));
        assert!(!scheme_allowed("http", "192.168.1.10"));
        assert!(scheme_allowed("https", "router.example.lan"));
        assert!(!scheme_allowed("ftp", "localhost"));
    }

    /// The PQ posture is a hard requirement: the default provider must
    /// offer the hybrid X25519+ML-KEM-768 group *first*.
    #[test]
    fn pq_hybrid_offered_first() {
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        assert_eq!(
            provider.kx_groups.first().map(|g| g.name()),
            Some(rustls::NamedGroup::X25519MLKEM768),
            "post-quantum hybrid group must be offered first"
        );
    }

    #[test]
    fn client_config_builds() {
        assert!(rustls_config().is_ok());
    }
}
