//! squirm-dashboard — the state behind the Dashboard view (docs/UX.md →
//! "Dashboard").
//!
//! One page you can watch: active agent sessions, a running feed of
//! actions required by the human, token counts per model, and per-session
//! activity + context %. This crate holds the *model* only — the TUI and
//! GUI render it, neither front owns the bookkeeping.
//!
//! Honesty rules baked in:
//! * Token counts prefer the endpoint's `usage` block; when it is absent
//!   we fall back to [`estimate_tokens`] (chars/4) and every consumer must
//!   mark such numbers as estimated — never present an estimate as fact.
//! * The action queue is the single funnel for "the human must decide",
//!   so the Dashboard's flashing and the feed can't drift from what the
//!   policy gate actually owes an answer.

use squirm_policy::Risk;

/// Rough token count when the endpoint doesn't report usage: ~4 chars per
/// token. Good enough for a context gauge; always labelled "est".
pub fn estimate_tokens(text: &str) -> u64 {
    // Integer ceil division over chars (not bytes — accented/CJK text is
    // counted as people actually tokenize it, roughly).
    (text.chars().count() as u64).div_ceil(4)
}

/// Context window fill percentage, clamped to 0..=100.
pub fn context_pct(used_tokens: u64, window: u64) -> u32 {
    if window == 0 {
        return 0;
    }
    ((used_tokens.saturating_mul(100)) / window).min(100) as u32
}

/// Estimated tokens for a chat history, given the message contents.
/// Callers pass `messages.iter().map(|m| m.content.as_str())` so this
/// crate stays free of a squirm-ai dependency.
pub fn history_tokens<'a>(contents: impl Iterator<Item = &'a str>) -> u64 {
    contents.map(estimate_tokens).sum()
}

/// Per-model token totals, live.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelUsage {
    pub requests: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// True when any contribution was estimated rather than reported by
    /// the endpoint. UIs render estimated totals with a `~` prefix.
    pub estimated: bool,
}

/// Token ledger keyed by model id. The Dashboard's "tokens by model in
/// realtime" line reads straight off this.
#[derive(Debug, Default)]
pub struct UsageLedger {
    by_model: std::collections::BTreeMap<String, ModelUsage>,
}

impl UsageLedger {
    pub fn record(&mut self, model: &str, tokens_in: u64, tokens_out: u64, estimated: bool) {
        let e = self.by_model.entry(model.to_string()).or_default();
        e.requests += 1;
        e.tokens_in += tokens_in;
        e.tokens_out += tokens_out;
        e.estimated |= estimated;
    }

    pub fn get(&self, model: &str) -> Option<ModelUsage> {
        self.by_model.get(model).copied()
    }

    pub fn models(&self) -> impl Iterator<Item = (&str, ModelUsage)> {
        self.by_model.iter().map(|(k, v)| (k.as_str(), *v))
    }

    pub fn total(&self) -> ModelUsage {
        self.by_model
            .values()
            .fold(ModelUsage::default(), |mut acc, u| {
                acc.requests += u.requests;
                acc.tokens_in += u.tokens_in;
                acc.tokens_out += u.tokens_out;
                acc.estimated |= u.estimated;
                acc
            })
    }
}

/// Something the human must answer before work continues. `detail` carries
/// pre-rendered card lines (e.g. `ElevationRequest::render_card` lines).
#[derive(Debug, Clone)]
pub struct ActionItem {
    pub id: u64,
    /// Session label the item belongs to (for flashing the right widget).
    pub session: String,
    /// One-line summary, e.g. `sudo apt-get install ripgrep`.
    pub title: String,
    pub risk: Risk,
    pub detail: Vec<String>,
}

/// FIFO queue of pending human decisions. Resolution is removal: the
/// consumer (front-end) takes the item out and acts on it, so an item can
/// never be answered twice.
#[derive(Debug, Default)]
pub struct ActionQueue {
    next_id: u64,
    items: Vec<ActionItem>,
}

impl ActionQueue {
    pub fn push(&mut self, session: &str, title: &str, risk: Risk, detail: Vec<String>) -> u64 {
        self.next_id += 1;
        self.items.push(ActionItem {
            id: self.next_id,
            session: session.to_string(),
            title: title.to_string(),
            risk,
            detail,
        });
        self.next_id
    }

    pub fn pending(&self) -> &[ActionItem] {
        &self.items
    }

    pub fn pending_for(&self, session: &str) -> usize {
        self.items.iter().filter(|i| i.session == session).count()
    }

    pub fn needs_attention(&self, session: &str) -> bool {
        self.pending_for(session) > 0
    }

    /// Remove and return the oldest pending item (the feed's head).
    pub fn take_top(&mut self) -> Option<ActionItem> {
        (!self.items.is_empty()).then(|| self.items.remove(0))
    }

    /// Remove and return a specific pending item (e.g. answered from the
    /// session widget). Returns None if already resolved elsewhere.
    pub fn take(&mut self, id: u64) -> Option<ActionItem> {
        let idx = self.items.iter().position(|i| i.id == id)?;
        Some(self.items.remove(idx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_is_char_based_not_byte_based() {
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        // 5 accented chars = 10 bytes, but 5 chars -> 2 tokens
        assert_eq!(estimate_tokens("ééééé"), 2);
    }

    #[test]
    fn context_pct_clamps() {
        assert_eq!(context_pct(500, 1000), 50);
        assert_eq!(context_pct(5000, 1000), 100);
        assert_eq!(context_pct(1, 0), 0);
    }

    #[test]
    fn ledger_tracks_models_and_estimation() {
        let mut l = UsageLedger::default();
        l.record("qwen3:32b", 100, 40, false);
        l.record("qwen3:32b", 50, 10, false);
        l.record("llama3:8b", 20, 5, true);
        let q = l.get("qwen3:32b").unwrap();
        assert_eq!(
            (q.requests, q.tokens_in, q.tokens_out, q.estimated),
            (2, 150, 50, false)
        );
        let t = l.total();
        assert_eq!(
            (t.requests, t.tokens_in, t.tokens_out, t.estimated),
            (3, 170, 55, true)
        );
    }

    #[test]
    fn queue_answers_once_and_flashes_right_session() {
        let mut q = ActionQueue::default();
        let a = q.push("agent 1", "sudo reboot", Risk::High, vec![]);
        q.push("agent 1", "sudo apt update", Risk::Medium, vec![]);
        q.push("agent 2", "sudo systemctl stop fw", Risk::High, vec![]);
        assert!(q.needs_attention("agent 1"));
        assert_eq!(q.pending_for("agent 2"), 1);
        let top = q.take_top().unwrap();
        assert_eq!(top.id, a); // FIFO: oldest first
        assert!(q.take(a).is_none()); // can't answer twice
        q.take_top();
        q.take_top();
        assert!(!q.needs_attention("agent 1"));
        assert!(q.take_top().is_none());
    }
}
