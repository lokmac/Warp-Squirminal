//! squirm-agent — the local agent loop.
//!
//! The agent talks only to the configured OpenAI-compatible endpoint (see
//! squirm-ai) and can only execute commands through the policy gate (see
//! squirm-policy): every command is surfaced to the human, and anything
//! needing root arrives as an ElevationRequest with a justification.
//!
//! This crate currently defines the loop's shape; tool execution and
//! streaming land in the next alphas.

use squirm_ai::{ChatMessage, Client};
use squirm_policy::ElevationRequest;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error(transparent)]
    Ai(#[from] squirm_ai::AiError),
    #[error("tool call rejected by policy: {0}")]
    Denied(String),
}

/// Something the human must approve before the agent proceeds. The fronts
/// (GUI/TUI) render this; the agent itself never executes pending approval.
#[derive(Debug)]
pub enum PendingApproval {
    Command {
        command: Vec<String>,
        reason: String,
    },
    Elevation(ElevationRequest),
}

/// System prompt shared by both fronts. Deliberately states the elevation
/// contract so the model knows it must justify any sudo use.
pub const SYSTEM_PROMPT: &str = concat!(
    "You are the Squirminal agent running locally in the user's terminal. ",
    "You may propose shell commands, but any command requiring root must be ",
    "requested through the elevation system with a clear, honest ",
    "justification; never assume root. Prefer reversible steps. ",
    "Be concise. A little dry humour is fine; competence first.",
);

/// One completed agent turn: the reply plus token usage when the endpoint
/// reported it (the Dashboard counts these per model in real time).
#[derive(Debug, Clone)]
pub struct Turn {
    pub reply: String,
    pub usage: Option<squirm_ai::Usage>,
}

/// One turn of the agent loop: user line in, assistant reply out.
pub async fn run_turn(
    client: &Client,
    history: &mut Vec<ChatMessage>,
    user_line: &str,
) -> Result<Turn, AgentError> {
    if history.is_empty() {
        history.push(ChatMessage::system(SYSTEM_PROMPT));
    }
    history.push(ChatMessage::user(user_line));
    let resp = client.chat_with_usage(history).await?;
    history.push(ChatMessage::assistant(resp.content.clone()));
    Ok(Turn {
        reply: resp.content,
        usage: resp.usage,
    })
}
