//! squirm-policy — approval and elevation policy for Warp Squirminal.
//!
//! Core principle: **transparency is the trust model.** Any command that
//! would run with elevated privileges (sudo/doas) must be presented to the
//! human as a readable command plus a justification, and must be explicitly
//! approved. Nothing here ever auto-approves, and no secret (password, token)
//! is ever carried in argv.

use serde::{Deserialize, Serialize};

/// Coarse risk classification shown on the approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Read-only or trivially reversible (e.g. `journalctl` via sudo).
    Low,
    /// Mutates system state but is scoped and reversible (e.g. package install).
    Medium,
    /// Destructive, irreversible, or security-sensitive (e.g. `rm -rf`,
    /// firewall changes, writing to `/boot`).
    High,
}

/// A request to run a command with elevated privileges.
///
/// The `justification` field is mandatory: an agent (or human) requesting
/// elevation must state *why* root is needed. Requests with an empty
/// justification are rejected at validation time, not at render time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevationRequest {
    /// Program to execute, e.g. `apt-get`.
    pub program: String,
    /// Arguments, kept as a list so rendering never has to re-parse a shell string.
    pub args: Vec<String>,
    /// Why this needs root. Required, human-readable, one or two sentences.
    pub justification: String,
    /// Working directory the command would run in, if meaningful.
    #[serde(default)]
    pub working_dir: Option<String>,
    /// Risk classification. Defaults to the most conservative honest guess.
    pub risk: Risk,
    /// Commands that would be run *after* this one as part of the same
    /// workflow, so the human sees the road ahead, not just the next step.
    #[serde(default)]
    pub follow_up: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error("elevation request has no justification — refusing to prompt without one")]
    MissingJustification,
    #[error("elevation request has an empty program")]
    MissingProgram,
}

impl ElevationRequest {
    /// Validate the request. An empty justification is a hard error: the
    /// whole point of this crate is that no elevation prompt is ever shown
    /// without a stated reason.
    pub fn validate(&self) -> Result<(), PolicyError> {
        if self.program.trim().is_empty() {
            return Err(PolicyError::MissingProgram);
        }
        if self.justification.trim().is_empty() {
            return Err(PolicyError::MissingJustification);
        }
        Ok(())
    }

    /// The command in readable form (shell-quoted, one line). This is a
    /// *display* rendering; execution always uses the argv list directly so
    /// quoting bugs in display can never affect what runs.
    pub fn display_command(&self) -> String {
        let mut out = String::from("sudo ");
        out.push_str(&shell_quote(&self.program));
        for a in &self.args {
            out.push(' ');
            out.push_str(&shell_quote(a));
        }
        out
    }

    /// Render the approval card shown to the human. Kept plain-text so both
    /// the GUI and the TUI (and logs) can use the same source of truth.
    ///
    /// All free-text fields are sanitized: control characters (including
    /// ANSI escapes and newlines) are flattened to spaces so a justification
    /// authored upstream — e.g. by a model — can never forge extra card
    /// lines or spoof the terminal.
    pub fn render_card(&self) -> String {
        let mut card = String::new();
        card.push_str("── sudo approval requested ─────────────────────────\n");
        card.push_str(&format!(
            "command : {}\n",
            sanitize(&self.display_command())
        ));
        if let Some(dir) = &self.working_dir {
            card.push_str(&format!("cwd     : {}\n", sanitize(dir)));
        }
        card.push_str(&format!("risk    : {:?}\n", self.risk));
        card.push_str(&format!("why     : {}\n", sanitize(&self.justification)));
        if !self.follow_up.is_empty() {
            card.push_str("then    :\n");
            for f in &self.follow_up {
                card.push_str(&format!("  • {}\n", sanitize(f)));
            }
        }
        card.push_str("                                                       \n");
        card.push_str("[y] approve   [n] deny   [e] edit   [d] show detail\n");
        card
    }
}

/// Flatten control characters (ANSI escapes, newlines, tabs, …) to spaces.
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Minimal POSIX single-quote wrapping for display.
fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ElevationRequest {
        ElevationRequest {
            program: "apt-get".into(),
            args: vec!["install".into(), "-y".into(), "ripgrep".into()],
            justification: "ripgrep is needed by the build pipeline and apt-get requires root."
                .into(),
            working_dir: None,
            risk: Risk::Medium,
            follow_up: vec![],
        }
    }

    #[test]
    fn rejects_empty_justification() {
        let mut r = req();
        r.justification = "   ".into();
        assert!(matches!(
            r.validate(),
            Err(PolicyError::MissingJustification)
        ));
    }

    #[test]
    fn rejects_empty_program() {
        let mut r = req();
        r.program = "".into();
        assert!(matches!(r.validate(), Err(PolicyError::MissingProgram)));
    }

    #[test]
    fn card_contains_command_and_justification() {
        let r = req();
        let card = r.render_card();
        assert!(card.contains("sudo apt-get install -y ripgrep"));
        assert!(card.contains("ripgrep is needed by the build pipeline"));
    }

    #[test]
    fn display_quotes_dangerous_args() {
        let mut r = req();
        r.args = vec!["; rm -rf /".into()];
        let d = r.display_command();
        assert!(d.contains("'; rm -rf /'"), "got {d}");
    }

    #[test]
    fn card_sanitizes_control_characters() {
        let mut r = req();
        // ANSI escape + forged second "why" line via newline.
        r.justification = "ok\u{1b}[31mRED\u{1b}[0m\nwhy     : FORGED".into();
        let card = r.render_card();
        assert!(!card.contains('\u{1b}'), "ESC must be stripped");
        assert_eq!(
            card.lines().filter(|l| l.starts_with("why     :")).count(),
            1,
            "justification must not forge extra lines"
        );
    }
}
