//! Fleet spike wire protocol: `squirmd` (device) ⇄ `squirm-hub` (relay) ⇄ console/PWA.
//!
//! Versioned JSON envelopes over WSS. `v` is checked on every message;
//! changes must be additive (new variants are a breaking change for old
//! peers, so new capability = new minor + `Hello` capability flags — the
//! spike keeps this simple on purpose).
//!
//! Field-for-field mirror of `squirm_policy::{Risk, ElevationRequest}` so
//! graduation is a type alias, not a data migration. Keep in sync.

use serde::{Deserialize, Serialize};

/// Protocol version carried in every envelope.
pub const PROTOCOL_VERSION: u32 = 1;

/// Coarse risk classification. Mirrors `squirm_policy::Risk`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// Elevation card as relayed verbatim from the device's policy gate.
/// Mirrors `squirm_policy::ElevationRequest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevationRequest {
    pub program: String,
    pub args: Vec<String>,
    /// Mandatory human-readable justification. Empty ⇒ invalid, never rendered.
    pub justification: String,
    #[serde(default)]
    pub working_dir: Option<String>,
    pub risk: Risk,
    #[serde(default)]
    pub follow_up: Vec<String>,
    #[serde(default = "default_elevator")]
    pub elevator: String,
}

fn default_elevator() -> String {
    "sudo".to_string()
}

impl ElevationRequest {
    /// Same validation the local gate applies: no justification, no card.
    pub fn is_valid(&self) -> bool {
        !self.justification.trim().is_empty() && !self.program.is_empty()
    }
}

/// Per-device execution mode. Set **on the device**; the hub cannot change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceMode {
    /// Remote requests need approval; prompts on device and hub; timeout denies.
    Mirror,
    /// Device-side allowlist may run without a prompt; rest falls back to Mirror.
    Delegated,
    /// Allowlist only; anything else is refused, not queued.
    Headless,
}

/// Who asked for something. Recorded in every audit row.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Origin {
    /// A human operator at the console/PWA.
    Operator { who: String },
    /// The on-device agent loop (model id for the audit trail).
    Agent { model: String },
    /// The device itself (cron-like local scheduling).
    Local,
}

/// A structured terminal block — the unit the local UIs render. The spike
/// keeps the payload opaque; graduation replaces this with the real
/// `squirm_terminal::Block` serialization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub command: String,
    pub output: String,
    pub exit_code: Option<i32>,
}

/// Hub → device. Intent only; the device's policy gate has the last word.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Command {
    RunShell {
        /// argv, never a re-parsed shell string.
        argv: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    AgentPrompt {
        text: String,
    },
    Query,
}

/// Device → hub, lifecycle of one [`Command`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum CommandEvent {
    Started { at_unix: u64 },
    Block(Block),
    Exit { code: i32, at_unix: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Decision {
    Approved { by: String },
    Denied { by: String, reason: Option<String> },
}

/// Top-level envelope. One enum, tagged, versioned.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Message {
    /// device → hub, first frame after connect.
    Hello {
        v: u32,
        device_pubkey: String,
        hostname: String,
        agent_version: String,
        mode: DeviceMode,
    },
    /// hub → device after successful pairing/auth.
    RegisterAck {
        v: u32,
        device_id: String,
        session_cap: u32,
    },
    Heartbeat {
        v: u32,
        uptime_secs: u64,
        active_sessions: u32,
    },
    Command {
        v: u32,
        id: String,
        origin: Origin,
        /// Replay protection: hub-signed, monotonic per device.
        nonce: u64,
        command: Command,
    },
    CommandEvent {
        v: u32,
        command_id: String,
        event: CommandEvent,
    },
    /// device → hub: the policy gate needs a human. Card is the ElevationRequest.
    ApprovalRequest {
        v: u32,
        id: String,
        request: ElevationRequest,
        /// Unix seconds after which an unanswered request denies itself.
        expires_at_unix: u64,
    },
    /// hub → device: first answer wins; devices re-check expiry on receipt.
    ApprovalDecision {
        v: u32,
        id: String,
        decision: Decision,
    },
    Error {
        v: u32,
        code: String,
        message: String,
    },
}

impl Message {
    pub fn version(&self) -> u32 {
        match self {
            Message::Hello { v, .. }
            | Message::RegisterAck { v, .. }
            | Message::Heartbeat { v, .. }
            | Message::Command { v, .. }
            | Message::CommandEvent { v, .. }
            | Message::ApprovalRequest { v, .. }
            | Message::ApprovalDecision { v, .. }
            | Message::Error { v, .. } => *v,
        }
    }
}

/// Encode an envelope to the wire form.
pub fn encode(msg: &Message) -> Result<String, serde_json::Error> {
    serde_json::to_string(msg)
}

/// Decode an envelope, rejecting unknown protocol versions.
pub fn decode(wire: &str) -> Result<Message, ProtocolError> {
    let msg: Message = serde_json::from_str(wire)?;
    if msg.version() != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(msg.version()));
    }
    Ok(msg)
}

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("bad json on the wire: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported protocol version {0}, hub speaks {PROTOCOL_VERSION}")]
    UnsupportedVersion(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(msg: &Message) -> Message {
        let wire = encode(msg).expect("encode");
        decode(&wire).expect("decode")
    }

    #[test]
    fn hello_round_trips() {
        let msg = Message::Hello {
            v: PROTOCOL_VERSION,
            device_pubkey: "ed25519:aaaa".into(),
            hostname: "desktop".into(),
            agent_version: "0.1.0-alpha.4".into(),
            mode: DeviceMode::Mirror,
        };
        assert!(matches!(
            round_trip(&msg),
            Message::Hello {
                mode: DeviceMode::Mirror,
                ..
            }
        ));
    }

    #[test]
    fn elevation_card_round_trips_and_validates() {
        let req = ElevationRequest {
            program: "apt-get".into(),
            args: vec!["install".into(), "ripgrep".into()],
            justification: "Install ripgrep for the search tool.".into(),
            working_dir: None,
            risk: Risk::Medium,
            follow_up: vec![],
            elevator: "sudo".into(),
        };
        assert!(req.is_valid());
        let msg = Message::ApprovalRequest {
            v: PROTOCOL_VERSION,
            id: "apr-1".into(),
            request: req,
            expires_at_unix: 1_800_000_000,
        };
        let Message::ApprovalRequest { request, .. } = round_trip(&msg) else {
            panic!("wrong variant");
        };
        assert_eq!(request.program, "apt-get");
        assert_eq!(request.risk, Risk::Medium);
    }

    #[test]
    fn empty_justification_is_invalid() {
        let req = ElevationRequest {
            program: "rm".into(),
            args: vec!["-rf".into(), "/".into()],
            justification: "  ".into(),
            working_dir: None,
            risk: Risk::High,
            follow_up: vec![],
            elevator: "sudo".into(),
        };
        assert!(!req.is_valid());
    }

    #[test]
    fn wrong_version_is_rejected() {
        let msg = Message::Heartbeat {
            v: 99,
            uptime_secs: 1,
            active_sessions: 0,
        };
        let wire = encode(&msg).unwrap();
        assert!(matches!(
            decode(&wire),
            Err(ProtocolError::UnsupportedVersion(99))
        ));
    }

    #[test]
    fn command_carries_origin_and_nonce() {
        let msg = Message::Command {
            v: PROTOCOL_VERSION,
            id: "cmd-7".into(),
            origin: Origin::Operator {
                who: "console".into(),
            },
            nonce: 42,
            command: Command::RunShell {
                argv: vec!["ls".into()],
                cwd: Some("/tmp".into()),
            },
        };
        let Message::Command { nonce, command, .. } = round_trip(&msg) else {
            panic!("wrong variant");
        };
        assert_eq!(nonce, 42);
        assert!(matches!(command, Command::RunShell { .. }));
    }
}
