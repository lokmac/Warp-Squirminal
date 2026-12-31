//! Captured command execution for block mode (v0.2).
//!
//! Honest scope note: this is *captured* execution (`sh -c` with piped
//! output), not a PTY. Interactive programs, full-screen TUIs and job
//! control arrive with the portable-pty + vte work (docs/ROADMAP.md, v0.3);
//! until then the runner is ideal for the command/output/block workflow and
//! the docs say so.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Instant;

/// Cap captured output at 512 KiB so a `yes` can't eat the session.
const MAX_OUTPUT: usize = 512 * 1024;

#[derive(Debug, Clone)]
pub struct RunResult {
    pub output: String,
    pub exit: i32,
    pub duration_ms: u64,
    pub truncated: bool,
}

fn shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
}

/// Run `command` through the user's shell, capturing stdout+stderr merged
/// in stream order. The wrap is a subshell (`( … ) 2>&1`), not an appended
/// redirect: appending `2>&1` after a command that already redirects its
/// own stdout (e.g. `echo x >&2`) would point *both* streams back at the
/// parent's stderr and capture nothing.
pub fn run_captured(command: &str) -> RunResult {
    let started = Instant::now();
    let child = Command::new(shell())
        .arg("-c")
        .arg(format!("({command}) 2>&1"))
        .stdout(Stdio::piped())
        .spawn();

    let child = match child {
        Ok(c) => c,
        Err(e) => {
            return RunResult {
                output: format!("squirm: failed to spawn shell: {e}"),
                exit: 127,
                duration_ms: started.elapsed().as_millis() as u64,
                truncated: false,
            }
        }
    };
    let mut child = child;
    let mut output = String::new();
    let mut truncated = false;
    if let Some(mut stdout) = child.stdout.take() {
        let mut buf = [0u8; 8192];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if output.len() + n <= MAX_OUTPUT {
                        output.push_str(&String::from_utf8_lossy(&buf[..n]));
                    } else {
                        let room = MAX_OUTPUT.saturating_sub(output.len());
                        output.push_str(&String::from_utf8_lossy(&buf[..room]));
                        truncated = true;
                        // Kill the child: draining to EOF would buffer
                        // unboundedly for a producer that never ends (`yes`).
                        let _ = child.kill();
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let status = child.wait();
    let exit = status.map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
    if truncated {
        output.push_str("\n…[output truncated at 512 KiB]");
    }
    RunResult {
        output,
        exit,
        duration_ms: started.elapsed().as_millis() as u64,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_stdout_and_exit() {
        let r = run_captured("echo squirm-test-ok; exit 3");
        assert!(r.output.contains("squirm-test-ok"));
        assert_eq!(r.exit, 3);
        assert!(!r.truncated);
    }

    #[test]
    fn merges_stderr() {
        let r = run_captured("echo to-stderr >&2");
        assert!(r.output.contains("to-stderr"));
    }

    #[test]
    fn truncates_bombardment() {
        let r = run_captured("yes AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        assert!(r.truncated);
        assert!(r.output.len() < MAX_OUTPUT + 2048);
    }
}
