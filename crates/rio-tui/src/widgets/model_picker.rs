//! Reusable fuzzy-searchable model picker overlay for TUI screens.
//!
//! Shared by `rio init` (`Configure`), repository profile initialization, and
//! `rio profile models`. Filters models live as the user types, displays
//! context window and pricing metadata, warns when a verifier matches the
//! reviewer model, and accepts either a catalog entry or a custom typed route.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    canvas::{Canvas, bold, fit, pad, run},
    chrome::{Key, key, keybar},
    theme::Token,
    widgets::TextInput,
};

/// A searchable model item passed from the CLI's `ModelCatalogService`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogEntry {
    pub id: String,
    pub display_name: String,
    pub context_length: Option<u64>,
    pub input_per_million: Option<f64>,
    pub output_per_million: Option<f64>,
    pub recommended: bool,
}

/// Outcome returned by [`ModelPickerOverlay::on_key`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelPickerResult {
    /// Picker remains open.
    Open,
    /// User confirmed a model route.
    Selected(String),
    /// User pressed `Esc` to cancel without changing the field.
    Cancelled,
}

pub const PICKER_KEYS: &[Key] = &[
    key("type", "search"),
    key("↑↓", "choose"),
    key("⏎", "select"),
    key("esc", "cancel"),
];

#[derive(Debug, Clone)]
pub struct ModelPickerOverlay {
    pub title: String,
    pub subtitle: Option<String>,
    /// When picking a verifier model, holds the reviewer model ID so we can
    /// warn if the user highlights or picks the same model.
    pub peer_model: Option<String>,
    pub catalog: Vec<CatalogEntry>,
    pub query: TextInput,
    pub selected: usize,
    pub scroll: usize,
}

impl ModelPickerOverlay {
    pub fn new(
        title: impl Into<String>,
        catalog: Vec<CatalogEntry>,
        current_value: &str,
        peer_model: Option<String>,
        subtitle: Option<String>,
    ) -> Self {
        let mut query = TextInput::new("");
        query.editing = true;
        let selected = catalog
            .iter()
            .position(|m| m.id == current_value)
            .unwrap_or(0);
        Self {
            title: title.into(),
            subtitle,
            peer_model,
            catalog,
            query,
            selected,
            scroll: 0,
        }
    }

    pub fn update_catalog(&mut self, catalog: Vec<CatalogEntry>, subtitle: Option<String>) {
        self.catalog = catalog;
        self.subtitle = subtitle;
        let len = self.filtered().len();
        if len == 0 {
            self.selected = 0;
        } else if self.selected >= len {
            self.selected = len - 1;
        }
    }

    /// Return filtered catalog entries ranked by fuzzy match score.
    pub fn filtered(&self) -> Vec<&CatalogEntry> {
        let q = self.query.value().trim().to_ascii_lowercase();
        if q.is_empty() {
            let mut all: Vec<&CatalogEntry> = self.catalog.iter().collect();
            all.sort_by(|a, b| {
                b.recommended
                    .cmp(&a.recommended)
                    .then_with(|| a.id.cmp(&b.id))
            });
            return all;
        }
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let mut scored: Vec<(i32, &CatalogEntry)> = self
            .catalog
            .iter()
            .filter_map(|entry| {
                let score = fuzzy_score(&entry.id, &entry.display_name, &q, &tokens)?;
                let bonus = if entry.recommended { 15 } else { 0 };
                Some((score + bonus, entry))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        scored.into_iter().map(|(_, e)| e).collect()
    }

    pub fn on_key(&mut self, key: KeyEvent) -> ModelPickerResult {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => ModelPickerResult::Cancelled,
            KeyCode::Up => {
                self.move_selection(-1);
                ModelPickerResult::Open
            }
            KeyCode::Down => {
                self.move_selection(1);
                ModelPickerResult::Open
            }
            KeyCode::Char('p') if ctrl => {
                self.move_selection(-1);
                ModelPickerResult::Open
            }
            KeyCode::Char('n') if ctrl => {
                self.move_selection(1);
                ModelPickerResult::Open
            }
            KeyCode::PageUp => {
                self.move_selection(-6);
                ModelPickerResult::Open
            }
            KeyCode::PageDown => {
                self.move_selection(6);
                ModelPickerResult::Open
            }
            KeyCode::Enter => {
                let matches = self.filtered();
                if let Some(entry) = matches.get(self.selected) {
                    return ModelPickerResult::Selected(entry.id.clone());
                }
                let raw = self.query.value().trim();
                if !raw.is_empty() && !raw.chars().any(char::is_whitespace) {
                    return ModelPickerResult::Selected(raw.to_owned());
                }
                ModelPickerResult::Open
            }
            _ => {
                let before = self.query.value().to_owned();
                let _ = self.query.on_key(key);
                if self.query.value() != before {
                    self.selected = 0;
                    self.scroll = 0;
                }
                ModelPickerResult::Open
            }
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let count = self.filtered().len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        let next = (self.selected as isize + delta).clamp(0, count as isize - 1) as usize;
        self.selected = next;
    }

    pub fn draw(&self, c: &mut Canvas<'_>) {
        c.fade(1);
        let w = c.width();
        let h = c.height();
        let box_w = w.saturating_sub(8).clamp(64, 96).min(w.saturating_sub(2));
        let box_h = h.saturating_sub(5).clamp(12, 22).min(h.saturating_sub(3));
        let x0 = (w.saturating_sub(box_w)) / 2;
        let y0 = (h.saturating_sub(box_h)) / 2;
        let x1 = x0 + box_w;
        let inner = usize::from(box_w.saturating_sub(4));

        for y in y0..y0 + box_h {
            c.fill(y, x0, x1, Token::Panel);
        }

        // Top border + title
        c.puts(
            x0 + 2,
            y0,
            &[bold(
                fit(&self.title, inner.saturating_sub(20)),
                Token::Fg,
                Token::Panel,
            )],
        );
        if let Some(sub) = &self.subtitle {
            c.put_right(
                x1 - 2,
                y0,
                &[run(fit(sub, inner / 2), Token::Faint, Token::Panel)],
            );
        }
        let hrule = "─".repeat(usize::from(x1.saturating_sub(x0)));
        c.put(x0, y0 + 1, &run(hrule.as_str(), Token::Rule, Token::Panel));

        // Search input row
        let search_y = y0 + 2;
        c.put(x0 + 2, search_y, &bold("/", Token::Signal, Token::Panel));
        self.query.draw(
            c,
            x0 + 4,
            search_y,
            inner.saturating_sub(3),
            true,
            "search models or type provider/model…",
        );

        let matches = self.filtered();
        let list_y = y0 + 4;
        let list_rows = usize::from(box_h.saturating_sub(7)).max(1);
        let scroll = if self.selected >= self.scroll + list_rows {
            self.selected + 1 - list_rows
        } else if self.selected < self.scroll {
            self.selected
        } else {
            self.scroll
        };

        // Determine if current highlight triggers verifier == reviewer warning.
        let highlighted_id = matches
            .get(self.selected)
            .map(|e| e.id.as_str())
            .or_else(|| {
                let raw = self.query.value().trim();
                (!raw.is_empty()).then_some(raw)
            });
        let same_as_peer = self
            .peer_model
            .as_deref()
            .zip(highlighted_id)
            .is_some_and(|(peer, cur)| !peer.is_empty() && peer == cur);

        if matches.is_empty() {
            let raw = self.query.value().trim();
            if raw.is_empty() {
                c.put(
                    x0 + 2,
                    list_y,
                    &run(
                        "No catalog entries — type any provider/model ID and press ⏎",
                        Token::Dim,
                        Token::Panel,
                    ),
                );
            } else {
                c.puts(
                    x0 + 2,
                    list_y,
                    &[
                        run("No catalog match. Press ", Token::Dim, Token::Panel),
                        bold("⏎", Token::Signal, Token::Panel),
                        run(
                            format!(
                                " to use custom route: {}",
                                fit(raw, inner.saturating_sub(38))
                            ),
                            Token::Fg,
                            Token::Panel,
                        ),
                    ],
                );
            }
        } else {
            for (row_idx, entry) in matches.iter().skip(scroll).take(list_rows).enumerate() {
                let idx = scroll + row_idx;
                let y = list_y + row_idx as u16;
                let active = idx == self.selected;
                let bg = if active { Token::Raise } else { Token::Panel };
                c.fill(y, x0 + 1, x1 - 1, bg);
                if active {
                    c.put(x0 + 1, y, &bold("▌", Token::Signal, bg));
                }
                let meta = format_meta(entry);
                let meta_w = crate::canvas::width(&meta);
                let id_room = inner.saturating_sub(meta_w + 4).max(16);
                let marker = if entry.recommended { "★ " } else { "  " };
                c.puts(
                    x0 + 2,
                    y,
                    &[
                        run(
                            marker,
                            if entry.recommended {
                                Token::Warn
                            } else {
                                Token::Faint
                            },
                            bg,
                        ),
                        if active {
                            bold(pad(&entry.id, id_room), Token::Fg, bg)
                        } else {
                            run(pad(&entry.id, id_room), Token::Fg, bg)
                        },
                    ],
                );
                if !meta.is_empty() {
                    c.put_right(x1 - 2, y, &[run(meta, Token::Faint, bg)]);
                }
            }
        }

        // Footer row inside modal: warning or count
        let foot_y = y0 + box_h - 2;
        c.put(
            x0,
            foot_y - 1,
            &run(hrule.as_str(), Token::Rule, Token::Panel),
        );
        if same_as_peer {
            c.put(
                x0 + 2,
                foot_y,
                &run(
                    fit(
                        "⚠ same as reviewer · --preset quick (1 voter) requires an independent verifier",
                        inner,
                    ),
                    Token::Warn,
                    Token::Panel,
                ),
            );
        } else {
            let summary = if matches.is_empty() {
                "0 matches · custom ID allowed".to_owned()
            } else {
                format!(
                    "{}/{} models · ★ recommended · type any provider/model",
                    self.selected + 1,
                    matches.len()
                )
            };
            c.put(
                x0 + 2,
                foot_y,
                &run(fit(&summary, inner), Token::Faint, Token::Panel),
            );
        }

        keybar(c, PICKER_KEYS);
    }
}

fn format_meta(entry: &CatalogEntry) -> String {
    let mut parts = Vec::new();
    if let Some(ctx) = entry.context_length {
        if ctx >= 1_000_000 {
            parts.push(format!("{:.1}M", ctx as f64 / 1_000_000.0));
        } else if ctx >= 1_000 {
            parts.push(format!("{}k", ctx / 1_000));
        }
    }
    if let (Some(i), Some(o)) = (entry.input_per_million, entry.output_per_million) {
        parts.push(format!("${i:.2}/${o:.2}"));
    }
    parts.join(" · ")
}

fn fuzzy_score(id: &str, display_name: &str, query: &str, tokens: &[&str]) -> Option<i32> {
    let id_l = id.to_ascii_lowercase();
    let name_l = display_name.to_ascii_lowercase();
    let combined = format!("{id_l} {name_l}");

    // Every whitespace-separated token must match as substring or subsequence.
    let mut score = 0i32;
    for token in tokens {
        if id_l.contains(token) {
            score += 30;
            if id_l.starts_with(token) || id_l.contains(&format!("/{token}")) {
                score += 20;
            }
        } else if name_l.contains(token) {
            score += 20;
        } else if is_subsequence(token, &combined) {
            score += 8;
        } else {
            return None;
        }
    }
    if id_l == query {
        score += 100;
    } else if id_l.contains(query) {
        score += 40;
    }
    Some(score)
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = needle.chars();
    let Some(mut target) = chars.next() else {
        return true;
    };
    for h in haystack.chars() {
        if h == target {
            match chars.next() {
                Some(next) => target = next,
                None => return true,
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_catalog() -> Vec<CatalogEntry> {
        vec![
            CatalogEntry {
                id: "openrouter/anthropic/claude-sonnet-4".into(),
                display_name: "Claude Sonnet 4".into(),
                context_length: Some(200_000),
                input_per_million: Some(3.0),
                output_per_million: Some(15.0),
                recommended: true,
            },
            CatalogEntry {
                id: "openrouter/openai/gpt-4.1".into(),
                display_name: "GPT-4.1".into(),
                context_length: Some(1_047_576),
                input_per_million: Some(2.0),
                output_per_million: Some(8.0),
                recommended: true,
            },
            CatalogEntry {
                id: "openrouter/google/gemini-2.5-pro".into(),
                display_name: "Gemini 2.5 Pro".into(),
                context_length: Some(1_048_576),
                input_per_million: Some(1.25),
                output_per_million: Some(10.0),
                recommended: false,
            },
        ]
    }

    #[test]
    fn typing_filters_live_and_enter_selects() {
        let mut picker =
            ModelPickerOverlay::new("Select reviewer model", sample_catalog(), "", None, None);
        for ch in "sonnet".chars() {
            assert_eq!(
                picker.on_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE)),
                ModelPickerResult::Open
            );
        }
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(
            picker.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            ModelPickerResult::Selected("openrouter/anthropic/claude-sonnet-4".into())
        );
    }

    #[test]
    fn custom_route_accepted_when_no_catalog_match_and_esc_cancels() {
        let mut picker = ModelPickerOverlay::new(
            "Select verifier model",
            sample_catalog(),
            "",
            Some("openrouter/anthropic/claude-sonnet-4".into()),
            None,
        );
        assert_eq!(
            picker.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            ModelPickerResult::Cancelled
        );

        let mut custom = ModelPickerOverlay::new("Select model", sample_catalog(), "", None, None);
        for ch in "custom-lab/my-model".chars() {
            custom.on_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
        assert!(custom.filtered().is_empty());
        assert_eq!(
            custom.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            ModelPickerResult::Selected("custom-lab/my-model".into())
        );
    }
}
