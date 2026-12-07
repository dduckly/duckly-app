//! The text of a one-line input and its cursor. Pure: no GPUI, so it is tested directly.

/// One line of text with a cursor. The cursor is a byte index that always sits on a
/// character boundary, so no edit can split a UTF-8 character.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextBuffer {
    text: String,
    cursor: usize,
}

impl TextBuffer {
    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// True when there is no text.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Text before and after the cursor.
    pub fn split(&self) -> (&str, &str) {
        (
            self.text.get(..self.cursor).unwrap_or_default(),
            self.text.get(self.cursor..).unwrap_or_default(),
        )
    }

    /// Inserts at the cursor, dropping control characters (newlines, tabs). True if it changed.
    pub fn insert(&mut self, input: &str) -> bool {
        let clean: String = input.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return false;
        }
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        true
    }

    /// Deletes the character before the cursor. True if it changed.
    pub fn backspace(&mut self) -> bool {
        let Some(start) = self.previous_boundary() else {
            return false;
        };
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
        true
    }

    /// Deletes the character after the cursor. True if it changed.
    pub fn delete(&mut self) -> bool {
        let Some(end) = self.next_boundary() else {
            return false;
        };
        self.text.replace_range(self.cursor..end, "");
        true
    }

    /// Moves one character left.
    pub fn left(&mut self) {
        if let Some(index) = self.previous_boundary() {
            self.cursor = index;
        }
    }

    /// Moves one character right.
    pub fn right(&mut self) {
        if let Some(index) = self.next_boundary() {
            self.cursor = index;
        }
    }

    /// Moves to the start.
    pub fn home(&mut self) {
        self.cursor = 0;
    }

    /// Moves to the end.
    pub fn end(&mut self) {
        self.cursor = self.text.len();
    }

    /// Moves to the start of the word before the cursor (separators first, then the word).
    pub fn word_left(&mut self) {
        let before = self.text.get(..self.cursor).unwrap_or_default();
        let mut index = self.cursor;
        let mut chars = before.char_indices().rev().peekable();
        while let Some(&(at, c)) = chars.peek() {
            if is_word(c) {
                break;
            }
            index = at;
            chars.next();
        }
        while let Some(&(at, c)) = chars.peek() {
            if !is_word(c) {
                break;
            }
            index = at;
            chars.next();
        }
        self.cursor = index;
    }

    /// Moves to the end of the word after the cursor.
    pub fn word_right(&mut self) {
        let after = self.text.get(self.cursor..).unwrap_or_default();
        let mut index = self.cursor;
        let mut chars = after.char_indices().peekable();
        while let Some(&(at, c)) = chars.peek() {
            if is_word(c) {
                break;
            }
            index = self.cursor + at + c.len_utf8();
            chars.next();
        }
        while let Some(&(at, c)) = chars.peek() {
            if !is_word(c) {
                break;
            }
            index = self.cursor + at + c.len_utf8();
            chars.next();
        }
        self.cursor = index;
    }

    /// Deletes the word before the cursor. True if it changed.
    pub fn delete_word_back(&mut self) -> bool {
        let end = self.cursor;
        self.word_left();
        if self.cursor == end {
            return false;
        }
        self.text.replace_range(self.cursor..end, "");
        true
    }

    /// Deletes everything before the cursor. True if it changed.
    pub fn delete_to_start(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.text.replace_range(..self.cursor, "");
        self.cursor = 0;
        true
    }

    fn previous_boundary(&self) -> Option<usize> {
        self.text
            .get(..self.cursor)?
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
    }

    fn next_boundary(&self) -> Option<usize> {
        self.text
            .get(self.cursor..)?
            .chars()
            .next()
            .map(|c| self.cursor + c.len_utf8())
    }
}

/// Letters, digits and `_` make words; everything else (`/`, `.`, `:`, space) separates.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> TextBuffer {
        let mut buffer = TextBuffer::default();
        buffer.insert(text);
        buffer
    }

    #[test]
    fn typing_appends_and_moves_the_cursor() {
        let buffer = typed("abc");
        assert_eq!(buffer.split(), ("abc", ""));
    }

    #[test]
    fn insert_in_the_middle() {
        let mut buffer = typed("ac");
        buffer.left();
        buffer.insert("b");
        assert_eq!(buffer.text(), "abc");
        assert_eq!(buffer.split(), ("ab", "c"));
    }

    #[test]
    fn control_characters_are_dropped() {
        let mut buffer = TextBuffer::default();
        assert!(buffer.insert("a\nb\tc"));
        assert_eq!(buffer.text(), "abc");
        assert!(!buffer.insert("\n"));
    }

    #[test]
    fn backspace_and_delete_respect_utf8() {
        let mut buffer = typed("ažb");
        buffer.left();
        assert!(buffer.backspace());
        assert_eq!(buffer.text(), "ab");
        buffer.home();
        assert!(buffer.delete());
        assert_eq!(buffer.text(), "b");
    }

    #[test]
    fn words_move_over_url_parts() {
        let mut buffer = typed("https://addon.test/manifest.json");
        buffer.word_left();
        assert_eq!(buffer.split().1, "json");
        buffer.word_left();
        assert_eq!(buffer.split().1, "manifest.json");
        buffer.word_right();
        assert_eq!(buffer.split().0, "https://addon.test/manifest");
        buffer.end();
        buffer.word_right();
        assert_eq!(buffer.split().1, "");
    }

    #[test]
    fn deleting_a_word_keeps_the_separator_before_it() {
        let mut buffer = typed("midnight harbor");
        assert!(buffer.delete_word_back());
        assert_eq!(buffer.text(), "midnight ");
        assert!(buffer.delete_word_back());
        assert_eq!(buffer.text(), "");
        assert!(!buffer.delete_word_back());
    }

    #[test]
    fn delete_to_start_keeps_what_is_after_the_cursor() {
        let mut buffer = typed("abc");
        buffer.left();
        assert!(buffer.delete_to_start());
        assert_eq!(buffer.split(), ("", "c"));
        assert!(!buffer.delete_to_start());
    }

    #[test]
    fn edits_at_the_edges_do_nothing() {
        let mut buffer = typed("x");
        assert!(!buffer.delete());
        buffer.home();
        assert!(!buffer.backspace());
        buffer.left();
        assert_eq!(buffer.split(), ("", "x"));
        buffer.end();
        buffer.right();
        assert_eq!(buffer.split(), ("x", ""));
    }
}
