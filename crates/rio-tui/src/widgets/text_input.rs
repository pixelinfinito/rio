//! Single-line UTF-8 cursor-aware text input widget with explicit edit mode.
//!
//! Supports `←/→`, `Home`/`End`/`Ctrl-A`/`Ctrl-E`, `Backspace`, `Delete`,
//! `Ctrl-U` (clear to start), `Ctrl-W` (delete previous word), paste newline
//! sanitization, horizontal scrolling within a fixed display width, and masked
//! rendering for secrets.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthStr;

use crate::{
    canvas::{Canvas, run},
    theme::Token,
};

/// Result of routing a key event to [`TextInput::on_key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputOutcome {
    /// Key was consumed by the text input.
    Handled,
    /// User pressed `Esc` while editing — edit mode exited without discarding text.
    Blurred,
    /// User pressed `Enter` — caller may advance focus or submit.
    Submitted,
    /// Key was not handled by the text input.
    Ignored,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    value: String,
    /// Byte offset into `value` (always on a valid UTF-8 char boundary).
    cursor: usize,
    /// Whether the input is actively capturing typed characters.
    pub editing: bool,
    /// Whether characters should be masked when drawn (`•`).
    pub masked: bool,
}

impl TextInput {
    pub fn new(initial: impl Into<String>) -> Self {
        let value = sanitize_single_line(&initial.into());
        let cursor = value.len();
        Self {
            value,
            cursor,
            editing: false,
            masked: false,
        }
    }

    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    pub fn set_value(&mut self, value: impl Into<String>) {
        self.value = sanitize_single_line(&value.into());
        self.cursor = self.value.len();
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    /// Insert a string (such as pasted text), stripping CR/LF newlines.
    pub fn insert_str(&mut self, text: &str) {
        let clean = sanitize_single_line(text);
        if clean.is_empty() {
            return;
        }
        self.value.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
    }

    pub fn insert_char(&mut self, ch: char) {
        if ch == '\r' || ch == '\n' {
            return;
        }
        self.value.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    pub fn move_left(&mut self) {
        if self.cursor == 0 {
            return;
        }
        if let Some((idx, _)) = self.value[..self.cursor].char_indices().next_back() {
            self.cursor = idx;
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor >= self.value.len() {
            return;
        }
        if let Some(ch) = self.value[self.cursor..].chars().next() {
            self.cursor += ch.len_utf8();
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.value.len();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        if let Some((idx, _)) = self.value[..self.cursor].char_indices().next_back() {
            self.value.drain(idx..self.cursor);
            self.cursor = idx;
        }
    }

    pub fn delete(&mut self) {
        if self.cursor >= self.value.len() {
            return;
        }
        if let Some(ch) = self.value[self.cursor..].chars().next() {
            self.value.drain(self.cursor..self.cursor + ch.len_utf8());
        }
    }

    /// Delete from start of line to cursor (`Ctrl-U`).
    pub fn delete_to_start(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.value.drain(..self.cursor);
        self.cursor = 0;
    }

    /// Delete previous word (`Ctrl-W`).
    pub fn delete_prev_word(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prefix = &self.value[..self.cursor];
        let trimmed = prefix.trim_end_matches(|c: char| c.is_whitespace() || c == '/' || c == '-');
        let cut = trimmed
            .rfind(|c: char| c.is_whitespace() || c == '/' || c == '-')
            .map_or(0, |i| i + 1);
        self.value.drain(cut..self.cursor);
        self.cursor = cut;
    }

    /// Handle a key event while focused. When `self.editing` is true, plain
    /// characters are inserted; `Esc` blurs edit mode; `Enter` signals submit.
    pub fn on_key(&mut self, key: KeyEvent) -> InputOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc if self.editing => {
                self.editing = false;
                InputOutcome::Blurred
            }
            KeyCode::Enter => InputOutcome::Submitted,
            KeyCode::Left if !ctrl && !alt => {
                self.move_left();
                InputOutcome::Handled
            }
            KeyCode::Right if !ctrl && !alt => {
                self.move_right();
                InputOutcome::Handled
            }
            KeyCode::Home => {
                self.move_home();
                InputOutcome::Handled
            }
            KeyCode::End => {
                self.move_end();
                InputOutcome::Handled
            }
            KeyCode::Char('a') if ctrl => {
                self.move_home();
                InputOutcome::Handled
            }
            KeyCode::Char('e') if ctrl => {
                self.move_end();
                InputOutcome::Handled
            }
            KeyCode::Char('u') if ctrl => {
                self.delete_to_start();
                InputOutcome::Handled
            }
            KeyCode::Char('w') if ctrl => {
                self.delete_prev_word();
                InputOutcome::Handled
            }
            KeyCode::Backspace => {
                self.backspace();
                InputOutcome::Handled
            }
            KeyCode::Delete => {
                self.delete();
                InputOutcome::Handled
            }
            KeyCode::Char(ch) if !ctrl && !alt && self.editing => {
                self.insert_char(ch);
                InputOutcome::Handled
            }
            _ => InputOutcome::Ignored,
        }
    }

    /// Render the single-line field at `(x, y)` with width `width` cells.
    /// Shows a visible cursor indicator when `focused` (solid `▏` while editing).
    pub fn draw(
        &self,
        c: &mut Canvas<'_>,
        x: u16,
        y: u16,
        width: usize,
        focused: bool,
        placeholder: &str,
    ) {
        if width == 0 {
            return;
        }
        let bg = if focused { Token::Raise } else { Token::Panel };
        c.fill(y, x, x.saturating_add(width as u16), bg);

        if self.value.is_empty() && !focused && !placeholder.is_empty() {
            let shown = crate::canvas::fit(placeholder, width.saturating_sub(1));
            c.put(x + 1, y, &run(shown, Token::Faint, bg));
            return;
        }

        let display: String = if self.masked {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        };
        let cursor_chars = self.value[..self.cursor].chars().count();
        let display_chars: Vec<char> = display.chars().collect();
        let inner_w = width.saturating_sub(2).max(1);

        // Compute horizontal scroll window so cursor stays inside `inner_w`.
        let mut before_w = 0usize;
        for ch in display_chars.iter().take(cursor_chars) {
            before_w += unicode_width::UnicodeWidthChar::width(*ch).unwrap_or(1);
        }
        let mut start_char = 0usize;
        if before_w + 1 > inner_w {
            let mut acc = 0usize;
            for (idx, ch) in display_chars[..cursor_chars].iter().enumerate().rev() {
                let cw = unicode_width::UnicodeWidthChar::width(*ch).unwrap_or(1);
                if acc + cw + 2 > inner_w {
                    start_char = idx + 1;
                    break;
                }
                acc += cw;
            }
        }

        let mut before = String::new();
        let mut after = String::new();
        let mut used = 0usize;
        if start_char > 0 {
            before.push('…');
            used += 1;
        }
        for &ch in &display_chars[start_char..cursor_chars] {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
            if used + cw + 1 > inner_w {
                break;
            }
            before.push(ch);
            used += cw;
        }
        let cursor_glyph = if focused && self.editing { "▏" } else { "" };
        if !cursor_glyph.is_empty() {
            used += 1;
        }
        for &ch in &display_chars[cursor_chars..] {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
            if used + cw > inner_w {
                break;
            }
            after.push(ch);
            used += cw;
        }

        let fg = if focused { Token::Fg } else { Token::Dim };
        let mut col = x + 1;
        if !before.is_empty() {
            col = c.put(col, y, &run(before, fg, bg));
        }
        if !cursor_glyph.is_empty() {
            col = c.put(col, y, &run(cursor_glyph, Token::Signal, bg));
        }
        if !after.is_empty() {
            c.put(col, y, &run(after, fg, bg));
        }
    }

    /// Display width helper for tests.
    pub fn display_width(&self) -> usize {
        self.value.width()
    }
}

pub fn sanitize_single_line(s: &str) -> String {
    s.trim_matches(['\r', '\n'])
        .replace(['\r', '\n'], "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(ch: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)
    }

    #[test]
    fn cursor_navigation_editing_and_word_delete() {
        let mut input = TextInput::new("openrouter/openai/gpt-4.1");
        input.editing = true;
        input.on_key(ctrl('a'));
        assert_eq!(input.cursor(), 0);
        input.on_key(key(KeyCode::Right));
        input.on_key(key(KeyCode::Delete));
        assert_eq!(input.value(), "oenrouter/openai/gpt-4.1");
        input.on_key(key(KeyCode::Char('p')));
        assert_eq!(input.value(), "openrouter/openai/gpt-4.1");

        input.on_key(ctrl('e'));
        assert_eq!(input.cursor(), input.value().len());
        input.on_key(ctrl('w'));
        assert_eq!(input.value(), "openrouter/openai/gpt-");
        input.on_key(ctrl('u'));
        assert_eq!(input.value(), "");
        assert_eq!(input.cursor(), 0);
    }

    #[test]
    fn paste_strips_newlines_and_esc_blurs_without_losing_text() {
        let mut input = TextInput::new("sk-abc\r\n");
        assert_eq!(input.value(), "sk-abc");
        input.editing = true;
        input.insert_str("123\n456\r");
        assert_eq!(input.value(), "sk-abc123456");

        let outcome = input.on_key(key(KeyCode::Esc));
        assert_eq!(outcome, InputOutcome::Blurred);
        assert!(!input.editing);
        assert_eq!(input.value(), "sk-abc123456");
    }
}
