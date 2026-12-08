//! The text of a one-line input, its cursor and its selection. Pure: no GPUI, so it is
//! tested directly.

use std::ops::Range;

/// One line of text with a cursor and an optional selection. The cursor and the anchor
/// are byte indexes that always sit on a character boundary, so no edit can split a
/// UTF-8 character. The selection runs between the anchor and the cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextBuffer {
    text: String,
    cursor: usize,
    /// The other end of the selection; `None` when nothing is selected.
    anchor: Option<usize>,
}

/// The text cut where the selection starts and ends, for drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts<'a> {
    /// Before the selection (or before the cursor).
    pub before: &'a str,
    /// Selected; empty when nothing is.
    pub selected: &'a str,
    /// After the selection (or after the cursor).
    pub after: &'a str,
    /// The cursor is at the end of the selection, not at its start.
    pub cursor_at_end: bool,
}

impl TextBuffer {
    /// The selected byte range, when something is selected.
    pub fn selection(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    /// The selected text, when something is selected.
    pub fn selected_text(&self) -> Option<&str> {
        self.text.get(self.selection()?)
    }

    /// The text around the selection, for drawing.
    pub fn parts(&self) -> Parts<'_> {
        let range = self.selection().unwrap_or(self.cursor..self.cursor);
        Parts {
            before: self.text.get(..range.start).unwrap_or_default(),
            selected: self.text.get(range.clone()).unwrap_or_default(),
            after: self.text.get(range.end..).unwrap_or_default(),
            cursor_at_end: self.cursor == range.end && range.start != range.end,
        }
    }

    /// Removes the selected text. True if there was a selection.
    pub fn delete_selection(&mut self) -> bool {
        let Some(range) = self.selection() else {
            self.anchor = None;
            return false;
        };
        self.text.replace_range(range.clone(), "");
        self.cursor = range.start;
        self.anchor = None;
        true
    }

    /// Selects everything, the cursor at the end.
    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
    }

    /// Puts the cursor at `index` (a click), nothing selected.
    pub fn move_to(&mut self, index: usize) {
        self.anchor = None;
        self.cursor = self.snap(index);
    }

    /// Moves the cursor to `index` and selects from where the selection started (a drag,
    /// or a click with Shift).
    pub fn select_to(&mut self, index: usize) {
        let anchor = self.anchor.unwrap_or(self.cursor);
        self.cursor = self.snap(index);
        self.anchor = Some(anchor);
    }

    /// Runs a cursor motion and selects what it passes over (Shift with an arrow key).
    pub fn extend(&mut self, motion: impl FnOnce(&mut Self)) {
        let anchor = self.anchor.unwrap_or(self.cursor);
        motion(self);
        self.anchor = Some(anchor);
    }

    /// Selects the word at `index` (a double click): the word the index is in or just
    /// after; between two separators, the separator after it.
    pub fn select_word_at(&mut self, index: usize) {
        let index = self.snap(index);
        let before = self.text.get(..index).unwrap_or_default();
        let after = self.text.get(index..).unwrap_or_default();
        let next_is_word = after.chars().next().is_some_and(is_word);
        let previous_is_word = before.chars().next_back().is_some_and(is_word);
        if !next_is_word && !previous_is_word {
            self.move_to(index);
            self.extend(Self::right);
            return;
        }
        let start = before
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(index, |(at, _)| at);
        let end = if next_is_word {
            after
                .char_indices()
                .take_while(|(_, c)| is_word(*c))
                .last()
                .map_or(index, |(at, c)| index + at + c.len_utf8())
        } else {
            index
        };
        self.anchor = Some(start);
        self.cursor = end;
    }

    /// `index` clamped to the text and moved back onto a character boundary.
    fn snap(&self, index: usize) -> usize {
        let mut index = index.min(self.text.len());
        while index > 0 && !self.text.is_char_boundary(index) {
            index -= 1;
        }
        index
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// True when there is no text.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Text before and after the cursor.
    #[cfg(test)]
    pub fn split(&self) -> (&str, &str) {
        (
            self.text.get(..self.cursor).unwrap_or_default(),
            self.text.get(self.cursor..).unwrap_or_default(),
        )
    }

    /// Inserts at the cursor, replacing the selection, dropping control characters
    /// (newlines, tabs). True if it changed.
    pub fn insert(&mut self, input: &str) -> bool {
        let clean: String = input.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return false;
        }
        self.delete_selection();
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        true
    }

    /// Deletes the selection, or the character before the cursor. True if it changed.
    pub fn backspace(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let Some(start) = self.previous_boundary() else {
            return false;
        };
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
        true
    }

    /// Deletes the selection, or the character after the cursor. True if it changed.
    pub fn delete(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let Some(end) = self.next_boundary() else {
            return false;
        };
        self.text.replace_range(self.cursor..end, "");
        true
    }

    /// Moves one character left.
    pub fn left(&mut self) {
        self.anchor = None;
        if let Some(index) = self.previous_boundary() {
            self.cursor = index;
        }
    }

    /// Moves one character right.
    pub fn right(&mut self) {
        self.anchor = None;
        if let Some(index) = self.next_boundary() {
            self.cursor = index;
        }
    }

    /// Moves to the start.
    pub fn home(&mut self) {
        self.anchor = None;
        self.cursor = 0;
    }

    /// Moves to the end.
    pub fn end(&mut self) {
        self.anchor = None;
        self.cursor = self.text.len();
    }

    /// Moves to the start of the word before the cursor (separators first, then the word).
    pub fn word_left(&mut self) {
        self.anchor = None;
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
        self.anchor = None;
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

    /// Deletes the selection, or the word before the cursor. True if it changed.
    pub fn delete_word_back(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let end = self.cursor;
        self.word_left();
        if self.cursor == end {
            return false;
        }
        self.text.replace_range(self.cursor..end, "");
        true
    }

    /// Deletes the selection, or everything before the cursor. True if it changed.
    pub fn delete_to_start(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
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
    fn dragging_selects_and_typing_replaces_the_selection() {
        let mut buffer = typed("midnight harbor");
        buffer.move_to(0);
        buffer.select_to(8);
        assert_eq!(buffer.selected_text(), Some("midnight"));
        let parts = buffer.parts();
        assert_eq!(
            (parts.before, parts.selected, parts.after),
            ("", "midnight", " harbor")
        );
        assert!(parts.cursor_at_end);
        assert!(buffer.insert("quiet"));
        assert_eq!(buffer.text(), "quiet harbor");
        assert_eq!(buffer.selection(), None);
    }

    #[test]
    fn shift_arrows_extend_and_a_plain_arrow_collapses() {
        let mut buffer = typed("abc");
        buffer.extend(TextBuffer::left);
        buffer.extend(TextBuffer::left);
        assert_eq!(buffer.selected_text(), Some("bc"));
        assert!(!buffer.parts().cursor_at_end);
        buffer.right();
        assert_eq!(buffer.selection(), None);
        buffer.select_all();
        assert!(buffer.backspace());
        assert!(buffer.is_empty());
    }

    #[test]
    fn a_double_click_selects_a_word_and_indexes_snap_to_characters() {
        let mut buffer = typed("ažb  cd");
        buffer.select_word_at(2);
        assert_eq!(buffer.selected_text(), Some("ažb"));
        buffer.select_word_at(4);
        assert_eq!(buffer.selected_text(), Some("ažb"));
        buffer.select_word_at(5);
        assert_eq!(buffer.selected_text(), Some(" "));
        buffer.select_word_at(7);
        assert_eq!(buffer.selected_text(), Some("cd"));
        buffer.move_to(2);
        assert_eq!(buffer.split().0, "a");
        buffer.move_to(99);
        assert_eq!(buffer.split().1, "");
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
