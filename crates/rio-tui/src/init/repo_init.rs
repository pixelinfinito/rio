//! Interactive repository/global profile creation & model editor screen.
//!
//! Used by `rio init` (repo setup & global model edit), `rio init --repo`,
//! `rio profile init`, and inline from `rio review`'s `StartScreen` when
//! `.rio/profiles/default.yaml` is missing.

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde_json::json;

use super::{
    InitData,
    widgets::{chip, clip, content_end, header, heading, hint_row, key_hint, rule, segments},
};
use crate::{
    Action, Effect, Msg, Outcome, Screen, Session,
    canvas::{Canvas, bold, run},
    chrome::{Board, Key, key, keybar, quiet, status},
    theme::Token,
    widgets::{CatalogEntry, ModelPickerOverlay, ModelPickerResult},
};

const KEYS: &[Key] = &[
    key("↑↓/tab", "field"),
    key("⏎", "search/save"),
    key("←→", "option"),
    key("esc", "back"),
];

const POSTURES: [&str; 3] = ["balanced", "critical-only", "thorough"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoField {
    Reviewer,
    Verifier,
    Posture,
    WriteReviewMd,
    Submit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerTarget {
    Reviewer,
    Verifier,
}

/// Interactive profile wizard for `.rio/profiles/default.yaml` or personal defaults.
pub struct RepoInit {
    version: String,
    target_label: String,
    global: bool,
    step_prefix: String,
    reviewer: String,
    verifier: String,
    posture: usize,
    write_review_md: bool,
    overwrite_existing: bool,
    focus: usize,
    picker: Option<(PickerTarget, ModelPickerOverlay)>,
    saved_path: Option<String>,
    problem: Option<String>,
}

impl RepoInit {
    pub fn for_repo(data: InitData, step_prefix: impl Into<String>) -> Self {
        Self {
            version: data.version,
            target_label: ".rio/profiles/default.yaml".into(),
            global: false,
            step_prefix: step_prefix.into(),
            reviewer: data.configure.reviewer,
            verifier: data.configure.verifier,
            posture: 0,
            write_review_md: false,
            overwrite_existing: data.repo_has_default_profile,
            focus: 0,
            picker: None,
            saved_path: None,
            problem: None,
        }
    }

    pub fn for_global(data: InitData, step_prefix: impl Into<String>) -> Self {
        Self {
            version: data.version,
            target_label: format!("{}/profiles/default.yaml", data.config_dir),
            global: true,
            step_prefix: step_prefix.into(),
            reviewer: data.configure.reviewer,
            verifier: data.configure.verifier,
            posture: 0,
            write_review_md: false,
            overwrite_existing: true,
            focus: 0,
            picker: None,
            saved_path: None,
            problem: None,
        }
    }

    /// Standalone constructor for `rio review` inline creation without needing `InitData`.
    pub fn inline_for_review(
        version: impl Into<String>,
        default_model: impl Into<String>,
        verifier_model: impl Into<String>,
        overwrite_existing: bool,
    ) -> Self {
        Self {
            version: version.into(),
            target_label: ".rio/profiles/default.yaml".into(),
            global: false,
            step_prefix: "review:write-profile".into(),
            reviewer: default_model.into(),
            verifier: verifier_model.into(),
            posture: 0,
            write_review_md: false,
            overwrite_existing,
            focus: 0,
            picker: None,
            saved_path: None,
            problem: None,
        }
    }

    fn fields(&self) -> &'static [RepoField] {
        if self.global {
            &[RepoField::Reviewer, RepoField::Verifier, RepoField::Submit]
        } else {
            &[
                RepoField::Reviewer,
                RepoField::Verifier,
                RepoField::Posture,
                RepoField::WriteReviewMd,
                RepoField::Submit,
            ]
        }
    }

    fn current_field(&self) -> RepoField {
        let fields = self.fields();
        fields[self.focus.min(fields.len() - 1)]
    }

    fn open_picker(&mut self, target: PickerTarget, session: &Session) -> Action {
        let catalog = if session.model_catalog.is_empty() {
            fallback_catalog()
        } else {
            session.model_catalog.clone()
        };
        let (title, current, peer) = match target {
            PickerTarget::Reviewer => (
                "Search reviewer model (models.default)",
                self.reviewer.as_str(),
                None,
            ),
            PickerTarget::Verifier => (
                "Search verifier model (models.verifier)",
                self.verifier.as_str(),
                Some(self.reviewer.clone()),
            ),
        };
        let overlay = ModelPickerOverlay::new(
            title,
            catalog,
            current,
            peer,
            session.model_catalog_note.clone(),
        );
        self.picker = Some((target, overlay));
        if session.model_catalog.is_empty() {
            Action::Effect(Effect::Fetch("models:catalog:all".into()))
        } else {
            Action::None
        }
    }

    fn save(&mut self) -> Action {
        if self.reviewer.trim().is_empty() || !self.reviewer.contains('/') {
            self.problem = Some("reviewer model must be written as provider/model".into());
            return Action::None;
        }
        if self.verifier.trim().is_empty() || !self.verifier.contains('/') {
            self.problem = Some("verifier model must be written as provider/model".into());
            return Action::None;
        }
        self.problem = None;
        let payload = json!({
            "global": self.global,
            "default_model": self.reviewer.trim(),
            "verifier_model": self.verifier.trim(),
            "posture": POSTURES[self.posture],
            "write_review_md": self.write_review_md,
            "force": self.overwrite_existing,
        });
        Action::Effect(Effect::Step(format!("{}:{payload}", self.step_prefix)))
    }
}

impl Screen for RepoInit {
    fn title(&self) -> &'static str {
        if self.global {
            "Global models"
        } else {
            "Repo profile"
        }
    }
    fn board(&self) -> Board {
        Board::V2
    }
    fn keys(&self) -> &'static [Key] {
        KEYS
    }
    fn wants_text(&self) -> bool {
        self.picker.is_some()
    }

    fn draw(&self, c: &mut Canvas<'_>, _session: &Session) {
        c.clear(Token::Bg);
        header(
            c,
            &format!("profile · {}", self.target_label),
            &[
                status(
                    if self.saved_path.is_some() {
                        "✓ saved"
                    } else {
                        "● profile"
                    },
                    if self.saved_path.is_some() {
                        Token::Pass
                    } else {
                        Token::Signal
                    },
                ),
                quiet(format!("rio {}", self.version)),
            ],
        );

        let w = c.width();
        let right = w.saturating_sub(2);
        let end = content_end(c);
        let title = if self.global {
            "Configure global default models"
        } else if self.overwrite_existing {
            "Update repository profile"
        } else {
            "Create repository profile"
        };
        c.put(2, 2, &bold(title, Token::Fg, Token::Bg));
        clip(
            c,
            2,
            3,
            right,
            &[run(
                format!(
                    "writes {} · press ⏎ on a model row to search all available models",
                    self.target_label
                ),
                Token::Dim,
                Token::Bg,
            )],
        );
        rule(c, 5);

        let current = self.current_field();
        let mut y = 7u16;
        let mark = |c: &mut Canvas<'_>, y: u16, on: bool| {
            if on {
                c.put(0, y, &run("▌", Token::Signal, Token::Bg));
                c.cursor(y, 0, w);
            }
        };

        // Reviewer model row
        clip(
            c,
            2,
            y,
            right,
            &[heading("REVIEWER MODEL (models.default)")],
        );
        y += 1;
        let rev_focus = current == RepoField::Reviewer;
        let rev_bg = if rev_focus {
            Token::Raise
        } else {
            Token::Panel
        };
        c.fill(y, 2, right, rev_bg);
        clip(
            c,
            3,
            y,
            right.saturating_sub(16),
            &[if rev_focus {
                bold(&self.reviewer, Token::Fg, rev_bg)
            } else {
                run(&self.reviewer, Token::Fg, rev_bg)
            }],
        );
        c.put_right(
            right - 1,
            y,
            &[run("⏎ search models", Token::Signal, rev_bg)],
        );
        mark(c, y, rev_focus);
        y += 2;

        // Verifier model row
        clip(
            c,
            2,
            y,
            right,
            &[heading("VERIFIER MODEL (models.verifier)")],
        );
        y += 1;
        let ver_focus = current == RepoField::Verifier;
        let ver_bg = if ver_focus {
            Token::Raise
        } else {
            Token::Panel
        };
        c.fill(y, 2, right, ver_bg);
        clip(
            c,
            3,
            y,
            right.saturating_sub(16),
            &[if ver_focus {
                bold(&self.verifier, Token::Fg, ver_bg)
            } else {
                run(&self.verifier, Token::Fg, ver_bg)
            }],
        );
        c.put_right(
            right - 1,
            y,
            &[run("⏎ search models", Token::Signal, ver_bg)],
        );
        mark(c, y, ver_focus);
        y += 1;

        if !self.reviewer.is_empty() && self.reviewer == self.verifier {
            clip(
                c,
                2,
                y,
                right,
                &[run(
                    "⚠ verifier matches reviewer · profile will use risk_voters: 3 (pick a different model for 1-voter quick reviews)",
                    Token::Warn,
                    Token::Bg,
                )],
            );
            y += 1;
        }
        y += 1;

        if !self.global {
            if y < end {
                clip(c, 2, y, right, &[heading("POSTURE")]);
                y += 1;
                segments(c, 2, y, right, &POSTURES, self.posture);
                mark(c, y, current == RepoField::Posture);
                y += 2;
            }
            if y <= end {
                let checked = if self.write_review_md { "[×]" } else { "[ ]" };
                let focused = current == RepoField::WriteReviewMd;
                let bg = if focused { Token::Raise } else { Token::Bg };
                if focused {
                    c.fill(y, 0, w, bg);
                }
                clip(
                    c,
                    2,
                    y,
                    right,
                    &[
                        bold(checked, Token::Signal, bg),
                        run(
                            " also create starter REVIEW.md (team review guidance)",
                            Token::Fg,
                            bg,
                        ),
                    ],
                );
                mark(c, y, focused);
                y += 2;
            }
        }

        if let Some(path) = &self.saved_path {
            if y <= end {
                clip(
                    c,
                    2,
                    y,
                    right,
                    &[
                        bold("✓ Saved ", Token::Pass, Token::Bg),
                        run(path.as_str(), Token::Fg, Token::Bg),
                        run(" · press esc to go back", Token::Dim, Token::Bg),
                    ],
                );
            }
        } else if let Some(problem) = &self.problem
            && y <= end
        {
            clip(
                c,
                2,
                y,
                right,
                &[run(format!("✕ {problem}"), Token::Fail, Token::Bg)],
            );
        }

        let hy = hint_row(c);
        let save_label = if self.global {
            "⏎ save global models"
        } else {
            "⏎ write default.yaml"
        };
        let next_x = chip(c, 2, hy, save_label, save_label.len() + 2);
        if current == RepoField::Submit {
            mark(c, hy, true);
        }
        let mut back = key_hint("esc", "back", Token::Bg).to_vec();
        back.insert(0, run("   ", Token::Fg, Token::Bg));
        clip(c, next_x, hy, right, &back);

        keybar(c, KEYS);

        if let Some((_, picker)) = &self.picker {
            picker.draw(c);
        }
    }

    fn on_key(&mut self, key: KeyEvent, session: &mut Session) -> Action {
        if let Some((target, picker)) = &mut self.picker {
            match picker.on_key(key) {
                ModelPickerResult::Open => return Action::None,
                ModelPickerResult::Cancelled => {
                    self.picker = None;
                    return Action::None;
                }
                ModelPickerResult::Selected(model) => {
                    match target {
                        PickerTarget::Reviewer => self.reviewer = model,
                        PickerTarget::Verifier => self.verifier = model,
                    }
                    self.saved_path = None;
                    self.problem = None;
                    self.picker = None;
                    return Action::None;
                }
            }
        }

        let len = self.fields().len();
        match key.code {
            KeyCode::Esc => return Action::Pop,
            KeyCode::Tab | KeyCode::Down | KeyCode::Char('j') => {
                self.focus = (self.focus + 1) % len;
            }
            KeyCode::BackTab | KeyCode::Up | KeyCode::Char('k') => {
                self.focus = (self.focus + len - 1) % len;
            }
            KeyCode::Left | KeyCode::Char('h') if self.current_field() == RepoField::Posture => {
                self.posture = self.posture.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') if self.current_field() == RepoField::Posture => {
                self.posture = (self.posture + 1).min(POSTURES.len() - 1);
            }
            KeyCode::Char(' ') if self.current_field() == RepoField::WriteReviewMd => {
                self.write_review_md = !self.write_review_md;
            }
            KeyCode::Char('/') => match self.current_field() {
                RepoField::Reviewer => return self.open_picker(PickerTarget::Reviewer, session),
                RepoField::Verifier => return self.open_picker(PickerTarget::Verifier, session),
                _ => {}
            },
            KeyCode::Enter => match self.current_field() {
                RepoField::Reviewer => return self.open_picker(PickerTarget::Reviewer, session),
                RepoField::Verifier => return self.open_picker(PickerTarget::Verifier, session),
                RepoField::Posture => self.focus = (self.focus + 1) % len,
                RepoField::WriteReviewMd => {
                    self.write_review_md = !self.write_review_md;
                }
                RepoField::Submit => return self.save(),
            },
            _ => {}
        }
        Action::None
    }

    fn on_msg(&mut self, msg: &Msg, session: &mut Session) -> Action {
        if let Msg::Done(Outcome::Value(name, val)) = msg {
            if name == "models:catalog" {
                if let Some((_, picker)) = &mut self.picker {
                    picker.update_catalog(
                        session.model_catalog.clone(),
                        session.model_catalog_note.clone(),
                    );
                }
            } else if name == "init:profile-written" || name == "review:profile-written" {
                if let Some(path) = val.get("path").and_then(serde_json::Value::as_str) {
                    self.saved_path = Some(path.to_owned());
                    self.overwrite_existing = true;
                }
                // When opened inline from `rio review`, pop back straight to refreshed StartScreen!
                if name == "review:profile-written" {
                    return Action::Pop;
                }
            }
        }
        if let Msg::Done(Outcome::Failed(err)) = msg {
            self.problem = Some(err.clone());
        }
        Action::None
    }
}

pub(crate) fn fallback_catalog() -> Vec<CatalogEntry> {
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
            id: "openrouter/anthropic/claude-opus-4".into(),
            display_name: "Claude Opus 4".into(),
            context_length: Some(200_000),
            input_per_million: Some(15.0),
            output_per_million: Some(75.0),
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
            id: "openrouter/openai/gpt-4.1-mini".into(),
            display_name: "GPT-4.1 Mini".into(),
            context_length: Some(1_047_576),
            input_per_million: Some(0.4),
            output_per_million: Some(1.6),
            recommended: true,
        },
        CatalogEntry {
            id: "openrouter/google/gemini-2.5-pro".into(),
            display_name: "Gemini 2.5 Pro".into(),
            context_length: Some(1_048_576),
            input_per_million: Some(1.25),
            output_per_million: Some(10.0),
            recommended: true,
        },
        CatalogEntry {
            id: "openai/gpt-4.1".into(),
            display_name: "OpenAI GPT-4.1".into(),
            context_length: Some(1_047_576),
            input_per_million: Some(2.0),
            output_per_million: Some(8.0),
            recommended: true,
        },
        CatalogEntry {
            id: "openai/gpt-4.1-mini".into(),
            display_name: "OpenAI GPT-4.1 Mini".into(),
            context_length: Some(1_047_576),
            input_per_million: Some(0.4),
            output_per_million: Some(1.6),
            recommended: false,
        },
        CatalogEntry {
            id: "anthropic/claude-sonnet-4-20250514".into(),
            display_name: "Anthropic Claude Sonnet 4".into(),
            context_length: Some(200_000),
            input_per_million: Some(3.0),
            output_per_million: Some(15.0),
            recommended: true,
        },
        CatalogEntry {
            id: "anthropic/claude-3-5-haiku-20241022".into(),
            display_name: "Anthropic Claude 3.5 Haiku".into(),
            context_length: Some(200_000),
            input_per_million: Some(0.8),
            output_per_million: Some(4.0),
            recommended: false,
        },
    ]
}
