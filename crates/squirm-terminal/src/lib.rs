//! squirm-terminal — the shared terminal core for both fronts (GUI + TUI).
//!
//! Design (Warp-inspired, see NOTICE for attribution):
//! * Output is grouped into **blocks**: one prompt + command + output + exit
//!   status per block, so history is selectable, searchable, and copyable.
//! * Input has three modes, mirroring Warp's keybindings:
//!     - Normal: keystrokes go to the shell.
//!     - Command (`!` prefix at an empty prompt): the next line is a command
//!       to run, with AI explanation offered.
//!     - Agent (`/` prefix at an empty prompt): the next line is a natural
//!       language request to the local agent.
//! * PTY + VT emulation land here in the next alphas (portable-pty + vte);
//!   this crate currently defines the shared data model.

use serde::{Deserialize, Serialize};

pub mod editor;
pub mod history;
pub mod runner;

pub use editor::InputEditor;
pub use history::History;
pub use runner::{run_captured, RunResult};

/// Agent busy indicator — our take on Warp's "Warping..." spinner. Both the
/// GUI and the TUI must show this exact wording (docs/UX.md: twins, not
/// subsets).
pub const SQUORPING_MESSAGE: &str = "Squorping...";

/// Model-named variant, mirroring Warp's "Warping with {model}." so the
/// indicator names the model doing the work.
pub fn squorping_with(model: &str) -> String {
    format!("Squorping with {model}...")
}

/// Input mode of the prompt, determined by the leading sigil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputMode {
    /// Plain shell input.
    Normal,
    /// `!` — explicit command entry.
    Command,
    /// `/` — agent request.
    Agent,
}

impl InputMode {
    /// Classify a raw input line the way both fronts must agree on.
    pub fn from_line(line: &str) -> Self {
        if line.starts_with('/') {
            InputMode::Agent
        } else if line.starts_with('!') {
            InputMode::Command
        } else {
            InputMode::Normal
        }
    }

    /// The sigil to strip before acting on the line (empty for Normal).
    pub fn sigil(&self) -> &'static str {
        match self {
            InputMode::Normal => "",
            InputMode::Command => "!",
            InputMode::Agent => "/",
        }
    }
}

/// Exit status of a completed command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitStatus(pub i32);

/// A finished command block, as it would be rendered and persisted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub directory: String,
    pub command: String,
    pub mode: InputMode,
    pub output: String,
    pub exit: ExitStatus,
    pub duration_ms: u64,
}

impl Block {
    pub fn succeeded(&self) -> bool {
        self.exit.0 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_detection() {
        assert_eq!(InputMode::from_line("!git status"), InputMode::Command);
        assert_eq!(InputMode::from_line("/fix the build"), InputMode::Agent);
        assert_eq!(InputMode::from_line("ls -la"), InputMode::Normal);
        // A '!' mid-line is not a sigil; only leading sigils count.
        assert_eq!(InputMode::from_line("echo !hi"), InputMode::Normal);
    }
}
