//! Real input editing for the prompt — the single biggest usability win of
//! the Warp/Zap model (docs/UX.md §2): the prompt is a text field, not a
//! line buffer. Shared by the TUI now and the GUI later.

#[derive(Debug, Default, Clone)]
pub struct InputEditor {
    chars: Vec<char>,
    cursor: usize,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\')
}

impl InputEditor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Cursor index in chars (0..=len).
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Replace the whole buffer (history recall, palette output).
    pub fn set(&mut self, s: &str) {
        self.chars = s.chars().collect();
        self.cursor = self.chars.len();
    }

    pub fn clear(&mut self) {
        self.chars.clear();
        self.cursor = 0;
    }

    pub fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }

    /// Delete the char before the cursor (Backspace). True if something went.
    pub fn backspace(&mut self) -> bool {
        if self.cursor > 0 {
            self.chars.remove(self.cursor - 1);
            self.cursor -= 1;
            true
        } else {
            false
        }
    }

    /// Delete the char at the cursor (Del). True if something went.
    pub fn delete(&mut self) -> bool {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
            true
        } else {
            false
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.chars.len());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.chars.len();
    }

    pub fn word_left(&mut self) {
        // skip whitespace, then the word
        while self.cursor > 0 && !is_word_char(self.chars[self.cursor - 1]) {
            self.cursor -= 1;
        }
        while self.cursor > 0 && is_word_char(self.chars[self.cursor - 1]) {
            self.cursor -= 1;
        }
    }

    pub fn word_right(&mut self) {
        let n = self.chars.len();
        while self.cursor < n && !is_word_char(self.chars[self.cursor]) {
            self.cursor += 1;
        }
        while self.cursor < n && is_word_char(self.chars[self.cursor]) {
            self.cursor += 1;
        }
    }

    /// Ctrl+A — start of line.
    pub fn ctrl_a(&mut self) {
        self.home();
    }

    /// Ctrl+E — end of line.
    pub fn ctrl_e(&mut self) {
        self.end();
    }

    /// Ctrl+U — kill everything before the cursor.
    pub fn ctrl_u(&mut self) {
        self.chars.drain(0..self.cursor);
        self.cursor = 0;
    }

    /// Ctrl+K — kill from the cursor to end of line.
    pub fn ctrl_k(&mut self) {
        self.chars.truncate(self.cursor);
    }

    /// Ctrl+W — delete the word before the cursor.
    pub fn ctrl_w(&mut self) {
        let before = self.cursor;
        self.word_left();
        let from = self.cursor;
        self.chars.drain(from..before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(s: &str) -> InputEditor {
        let mut e = InputEditor::new();
        e.set(s);
        e
    }

    #[test]
    fn insert_at_cursor() {
        let mut e = ed("ac");
        e.left();
        e.insert('b');
        assert_eq!(e.text(), "abc");
        assert_eq!(e.cursor(), 2);
    }

    #[test]
    fn backspace_and_delete() {
        let mut e = ed("abc");
        assert!(e.backspace());
        assert_eq!(e.text(), "ab");
        e.home();
        assert!(e.delete());
        assert_eq!(e.text(), "b");
        e.home();
        assert!(!e.backspace()); // at start: no-op, no panic
        e.end();
        assert!(!e.delete()); // at end: no-op
    }

    #[test]
    fn kill_lines() {
        let mut e = ed("hello world");
        e.ctrl_a();
        e.ctrl_k();
        assert_eq!(e.text(), "");
        e.set("hello world");
        e.ctrl_w();
        assert_eq!(e.text(), "hello ");
        e.left();
        e.ctrl_u();
        assert_eq!(e.text(), " "); // cursor sat between `o` and the space
        e.end();
        e.ctrl_u();
        assert_eq!(e.text(), "");
    }

    #[test]
    fn word_motion() {
        let mut e = ed("git commit -m 'msg'");
        e.home();
        e.word_right();
        assert_eq!(e.cursor(), 3);
        e.word_right();
        assert_eq!(e.cursor(), 10);
        e.end();
        e.word_left();
        assert_eq!(e.cursor(), 15); // start of `msg`, past the opening quote
    }

    #[test]
    fn unicode_safe() {
        let mut e = ed("héllo");
        e.left();
        e.insert('!');
        assert_eq!(e.text(), "héll!o");
        e.left();
        e.left();
        e.insert('?');
        assert_eq!(e.text(), "hél?l!o");
    }
}
