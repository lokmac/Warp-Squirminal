//! Command history with navigation and fuzzy search (docs/UX.md §4:
//! ↑ walks history; Ctrl+R fuzzy-searches it).

use std::fs;
use std::path::Path;

const MAX_ENTRIES: usize = 10_000;

#[derive(Debug, Clone, Default)]
pub struct History {
    entries: Vec<String>,
    /// Navigation position; `entries.len()` means "back at the prompt".
    idx: usize,
}

impl History {
    /// Best-effort load; a missing/corrupt file is an empty history, never
    /// a startup failure.
    pub fn load(path: &Path) -> Self {
        let entries: Vec<String> = fs::read_to_string(path)
            .map(|s| s.lines().filter(|l| !l.is_empty()).map(unescape).collect())
            .unwrap_or_default();
        let idx = entries.len();
        Self { entries, idx }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let body: String = self
            .entries
            .iter()
            .map(|e| format!("{}\n", escape(e)))
            .collect();
        fs::write(path, body)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn push(&mut self, s: &str) {
        let s = s.trim();
        if s.is_empty() || self.entries.last().is_some_and(|last| last == s) {
            self.reset_nav();
            return;
        }
        self.entries.push(s.to_string());
        if self.entries.len() > MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.reset_nav();
    }

    /// ↑ — walk towards older. None when already at the oldest.
    pub fn older(&mut self) -> Option<&str> {
        if self.idx == 0 {
            return None;
        }
        self.idx -= 1;
        self.entries.get(self.idx).map(String::as_str)
    }

    /// ↓ — walk towards newer. Some("") when back at the live prompt.
    pub fn newer(&mut self) -> Option<&str> {
        if self.idx >= self.entries.len() {
            return Some("");
        }
        self.idx += 1;
        Some(self.entries.get(self.idx).map(String::as_str).unwrap_or(""))
    }

    pub fn reset_nav(&mut self) {
        self.idx = self.entries.len();
    }

    /// Fuzzy subsequence search, best first (max 50). Prefers prefix hits,
    /// contiguous runs and early matches; equal scores go to the most
    /// recent entry (history is recency-ordered, length breaks final ties).
    pub fn search(&self, query: &str) -> Vec<&str> {
        if query.is_empty() {
            return self
                .entries
                .iter()
                .rev()
                .take(50)
                .map(String::as_str)
                .collect();
        }
        let q: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        let mut scored: Vec<(i64, usize, &str)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| score(e, &q).map(|s| (s, i, e.as_str())))
            .collect();
        scored.sort_by_key(|(s, i, e)| (-*s, -(*i as i64), e.len()));
        scored.into_iter().take(50).map(|(_, _, e)| e).collect()
    }
}

fn score(entry: &str, q: &[char]) -> Option<i64> {
    let lower: Vec<char> = entry.chars().flat_map(char::to_lowercase).collect();
    let mut s: i64 = 0;
    let mut qi = 0usize;
    let mut ei = 0usize;
    let mut run = 0i64;
    let mut best_run = 0i64;
    let first = lower.starts_with(q);
    while qi < q.len() && ei < lower.len() {
        if lower[ei] == q[qi] {
            if qi == 0 {
                s -= ei as i64; // earlier first match is better
            }
            run += 1;
            best_run = best_run.max(run);
            qi += 1;
        } else {
            run = 0;
        }
        ei += 1;
    }
    if qi < q.len() {
        return None; // not a subsequence
    }
    s += best_run * 10;
    if first {
        s += 1000;
    }
    s -= lower.len() as i64 / 100;
    Some(s)
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(items: &[&str]) -> History {
        let mut h = History::default();
        for i in items {
            h.push(i);
        }
        h
    }

    #[test]
    fn push_skips_empty_and_consecutive_duplicates() {
        let h = h(&["ls", "", "ls", "ls", "pwd"]);
        assert_eq!(h.entries, vec!["ls", "pwd"]); // empties and consecutive dupes collapse
    }

    #[test]
    fn navigation_walks_and_returns_to_prompt() {
        let mut h = h(&["a", "b", "c"]);
        assert_eq!(h.older(), Some("c"));
        assert_eq!(h.older(), Some("b"));
        assert_eq!(h.older(), Some("a"));
        assert_eq!(h.older(), None);
        assert_eq!(h.newer(), Some("b"));
        assert_eq!(h.newer(), Some("c"));
        assert_eq!(h.newer(), Some("")); // back at live prompt
    }

    #[test]
    fn fuzzy_prefers_prefix_and_contiguity() {
        let h = h(&[
            "git status",
            "sudo apt install git",
            "gitsome",
            "install git",
        ]);
        let r = h.search("git");
        // Both `git status` and `gitsome` are prefix hits; equal scores
        // break by recency, so the newer entry leads. Prefix still beats
        // everything non-prefix.
        assert_eq!(r[0], "gitsome");
        assert_eq!(r[1], "git status");
        assert!(r.contains(&"install git"));
        assert!(h.search("xyz").is_empty());
    }

    #[test]
    fn roundtrip_escape() {
        let mut h = History::default();
        h.push("echo 'line1\nline2'"); // literal backslash-n in the command
        h.push("multi\nline"); // actual newline (agent prompt)
        let dir = std::env::temp_dir().join(format!("squirm-hist-{}", std::process::id()));
        let path = dir.join("history");
        h.save(&path).unwrap();
        let loaded = History::load(&path);
        assert_eq!(loaded.entries, h.entries);
        std::fs::remove_dir_all(dir).ok();
    }
}
