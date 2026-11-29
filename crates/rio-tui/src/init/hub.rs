//! Repository-first landing hub when `rio init` runs inside a Git repository
//! on a machine that already has a global gateway configured.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::{
    InitData,
    mode::ChooseMode,
    repo_init::RepoInit,
    widgets::{
        BANNER_TEXT, Radio, chip, clip, content_end, header, heading, hint_row, logo, radio, rule,
        separator, split, tall,
    },
};
use crate::{
    Action, Msg, Outcome, Screen, Session,
    canvas::{Canvas, bold, run},
    chrome::{Board, Key, key, keybar, quiet, status},
    theme::Token,
};

const KEYS: &[Key] = &[
    key("↑↓", "choose"),
    key("⏎", "continue"),
    key("?", "help"),
    key("q", "quit"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubChoice {
    RepoProfile,
    GlobalModels,
    ManageGateway,
}

const CHOICES: [HubChoice; 3] = [
    HubChoice::RepoProfile,
    HubChoice::GlobalModels,
    HubChoice::ManageGateway,
];

/// State-aware hub shown when a global gateway is already configured and the
/// user invokes `rio init` inside a Git repository.
pub struct InitHub {
    data: InitData,
    selected: usize,
}

impl InitHub {
    pub fn new(data: InitData) -> Self {
        Self { data, selected: 0 }
    }

    pub fn choice(&self) -> HubChoice {
        CHOICES[self.selected]
    }
}

impl Screen for InitHub {
    fn title(&self) -> &'static str {
        "Init"
    }
    fn board(&self) -> Board {
        Board::V2
    }
    fn keys(&self) -> &'static [Key] {
        KEYS
    }

    fn draw(&self, c: &mut Canvas<'_>, _session: &Session) {
        c.clear(Token::Bg);
        let context = format!(
            "rio init · {}",
            self.data
                .repo_root
                .as_deref()
                .unwrap_or(&self.data.config_dir)
        );
        header(
            c,
            &context,
            &[
                status("● ready", Token::Pass),
                quiet(format!("rio {}", self.data.version)),
            ],
        );
        let w = c.width();
        let left = split(c, 72);
        let end = content_end(c);

        let (title_y, top) = if tall(c) {
            logo(c, 2, Token::Fg);
            (3, 8)
        } else {
            (2, 5)
        };
        let tx = if tall(c) { BANNER_TEXT } else { 2 };
        c.put(
            tx,
            title_y,
            &bold("Initialize this repository", Token::Fg, Token::Bg),
        );
        let gw_line = match &self.data.existing_endpoint {
            Some(url) => format!("✓ global gateway already configured · {url}"),
            None => format!("✓ global config found · {}", self.data.existing),
        };
        clip(
            c,
            tx,
            title_y + 1,
            w,
            &[run(gw_line, Token::Pass, Token::Bg)],
        );
        clip(
            c,
            tx,
            title_y + 2,
            w,
            &[run(
                "no need to redeploy your gateway — configure this repository or update models below",
                Token::Dim,
                Token::Bg,
            )],
        );
        rule(c, top);
        separator(c, left, top, c.height().saturating_sub(1));

        let mut y = top + 1;
        clip(c, 2, y, left, &[heading("WHAT WOULD YOU LIKE TO DO?")]);
        y += 2;

        let repo_title = if self.data.repo_has_default_profile {
            "Edit this repository's profile"
        } else {
            "Initialize this repository"
        };
        let repo_l1 = if self.data.repo_has_default_profile {
            "Update .rio/profiles/default.yaml models and review posture."
        } else {
            "Create .rio/profiles/default.yaml using your configured gateway."
        };
        let repo_l2 = "Searchable model picker · optional REVIEW.md · keeps secrets out of Git.";

        let items: [(&str, &str, &str, Option<&str>); 3] = [
            (repo_title, repo_l1, repo_l2, Some("recommended")),
            (
                "Edit global default models",
                "Update reviewer and verifier models in ~/.config/rio/profiles/default.yaml.",
                "Applies to repositories without their own .rio/profiles/default.yaml.",
                None,
            ),
            (
                "Manage or redeploy global gateway",
                "Deploy to Cloudflare, connect another teammate endpoint, or switch to local-only.",
                "Re-opens global gateway setup (same as rio init --global).",
                None,
            ),
        ];

        for (i, (title, line1, line2, tag)) in items.iter().enumerate() {
            if y + 2 > end {
                break;
            }
            let focused = i == self.selected;
            radio(
                c,
                y,
                2,
                left,
                Radio {
                    label: title,
                    chosen: focused,
                    focused,
                    note: None,
                    tag: tag.map(|t| run(t, Token::Pass, Token::Bg)),
                },
            );
            let bg = if focused { Token::Raise } else { Token::Bg };
            for (k, (line, fg)) in [
                (line1, if focused { Token::Dim } else { Token::Faint }),
                (line2, Token::Faint),
            ]
            .into_iter()
            .enumerate()
            {
                let ly = y + 1 + k as u16;
                if focused {
                    c.fill(ly, 0, left, bg);
                    c.put(0, ly, &run("▌", Token::Signal, bg));
                }
                clip(c, 6, ly, left.saturating_sub(2), &[run(*line, fg, bg)]);
                if focused {
                    c.cursor(ly, 0, left);
                }
            }
            y += 4;
        }

        let hy = hint_row(c);
        chip(c, 2, hy, "⏎ continue", 13);

        // Right sidebar: Global status + Repo status
        let x = left + 2;
        let mut ry = top + 1;
        let line = |c: &mut Canvas<'_>, ry: &mut u16, runs: &[crate::canvas::Run]| {
            if *ry <= end {
                clip(c, x, *ry, w, runs);
            }
            *ry += 1;
        };
        line(c, &mut ry, &[heading("GLOBAL GATEWAY")]);
        line(
            c,
            &mut ry,
            &[
                run("✓ ", Token::Pass, Token::Bg),
                run(self.data.existing.as_str(), Token::Fg, Token::Bg),
            ],
        );
        line(
            c,
            &mut ry,
            &[run(self.data.config_file(), Token::Faint, Token::Bg)],
        );
        ry += 1;
        line(c, &mut ry, &[heading("THIS REPOSITORY")]);
        if let Some(root) = &self.data.repo_root {
            line(c, &mut ry, &[run(root.as_str(), Token::Dim, Token::Bg)]);
        }
        if self.data.repo_has_default_profile {
            line(
                c,
                &mut ry,
                &[
                    run("✓ ", Token::Pass, Token::Bg),
                    run(".rio/profiles/default.yaml found", Token::Dim, Token::Bg),
                ],
            );
        } else {
            line(
                c,
                &mut ry,
                &[
                    run("· ", Token::Warn, Token::Bg),
                    run("no .rio/profiles/default.yaml yet", Token::Warn, Token::Bg),
                ],
            );
        }
        ry += 1;
        line(c, &mut ry, &[heading("CURRENT MODELS")]);
        line(
            c,
            &mut ry,
            &[
                run("reviews   ", Token::Faint, Token::Bg),
                run(self.data.configure.reviewer.as_str(), Token::Dim, Token::Bg),
            ],
        );
        line(
            c,
            &mut ry,
            &[
                run("verifies  ", Token::Faint, Token::Bg),
                run(self.data.configure.verifier.as_str(), Token::Dim, Token::Bg),
            ],
        );

        keybar(c, KEYS);
    }

    fn on_key(&mut self, key: KeyEvent, _session: &mut Session) -> Action {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(CHOICES.len() - 1);
            }
            KeyCode::Enter => match self.choice() {
                HubChoice::RepoProfile => {
                    return Action::Push(Box::new(RepoInit::for_repo(
                        self.data.clone(),
                        "init:write-profile",
                    )));
                }
                HubChoice::GlobalModels => {
                    return Action::Push(Box::new(RepoInit::for_global(
                        self.data.clone(),
                        "init:write-profile",
                    )));
                }
                HubChoice::ManageGateway => {
                    return Action::Push(Box::new(ChooseMode::new(self.data.clone())));
                }
            },
            _ => {}
        }
        Action::None
    }

    fn on_msg(&mut self, msg: &Msg, _session: &mut Session) -> Action {
        if let Msg::Done(Outcome::Value(name, val)) = msg {
            if name == "init:preflight" {
                self.data.apply_preflight_json(val);
            } else if name == "init:profile-written" {
                self.data.repo_has_default_profile = true;
                if let Some(d) = val.get("default_model").and_then(serde_json::Value::as_str) {
                    self.data.configure.reviewer = d.to_owned();
                }
                if let Some(v) = val
                    .get("verifier_model")
                    .and_then(serde_json::Value::as_str)
                {
                    self.data.configure.verifier = v.to_owned();
                }
            }
        }
        Action::None
    }
}
