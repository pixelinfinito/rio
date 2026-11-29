//! I6 — connect to an existing endpoint, as `rio init --endpoint URL --token-stdin`.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{
    InitData, TokenSource,
    repo_init::RepoInit,
    widgets::{Radio, chip, clip, content_end, header, heading, hint_row, key_hint, radio, rule},
};
use crate::{
    Action, Effect, Msg, Outcome, Screen, Session,
    canvas::{Canvas, Run, bold, pad, run},
    chrome::{Board, Key, key, keybar, quiet, status},
    theme::Token,
    widgets::{InputOutcome, TextInput},
};

const KEYS: &[Key] = &[
    key("tab", "field"),
    key("↑↓", "token source"),
    key("⏎", "next/connect"),
    key("esc", "back"),
];

const CONNECTED_KEYS: &[Key] = &[
    key("↑↓", "action"),
    key("⏎", "continue"),
    key("esc", "back"),
    key("q", "quit"),
];

/// The form's fields, in `tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Url,
    Source,
    Token,
    Submit,
}

/// An endpoint URL `rio init --endpoint` accepts: HTTPS, or plain HTTP to loopback.
pub fn valid_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| {
            ["http://localhost", "http://127.0.0.1", "http://[::1]"]
                .iter()
                .find(|p| url.starts_with(**p))
                .map(|_| url)
        })
        .unwrap_or("");
    !rest.is_empty() && !rest.chars().any(char::is_whitespace)
}

/// I6: endpoint URL and API token source, plus post-connect next-actions state.
pub struct ConnectExisting {
    data: InitData,
    url_input: TextInput,
    source: TokenSource,
    focus: Field,
    token_input: TextInput,
    problem: Option<String>,
    outcome: Option<Outcome>,
    connected_summary: Option<String>,
    post_choice: usize,
}

impl ConnectExisting {
    pub fn new(data: InitData) -> Self {
        let mut url_input = TextInput::new(data.connect.url.clone());
        url_input.editing = true;
        let token_input = TextInput::new("").masked();
        Self {
            url_input,
            source: data.connect.source,
            focus: Field::Url,
            token_input,
            problem: None,
            outcome: None,
            connected_summary: None,
            post_choice: 0,
            data,
        }
    }

    pub fn field(&self) -> Field {
        self.focus
    }

    fn order(&self) -> &'static [Field] {
        match self.source {
            TokenSource::Stdin => &[Field::Url, Field::Source, Field::Token, Field::Submit],
            TokenSource::Env => &[Field::Url, Field::Source, Field::Submit],
        }
    }

    fn set_focus(&mut self, field: Field) {
        self.url_input.editing = false;
        self.token_input.editing = false;
        self.focus = field;
        match field {
            Field::Url => self.url_input.editing = true,
            Field::Token => self.token_input.editing = true,
            Field::Source | Field::Submit => {}
        }
    }

    fn next_field(&mut self, back: bool) {
        let order = self.order();
        let i = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        let n = order.len();
        let next = order[if back { (i + n - 1) % n } else { (i + 1) % n }];
        self.set_focus(next);
    }

    fn active_input(&self) -> Option<&TextInput> {
        match self.focus {
            Field::Url => Some(&self.url_input),
            Field::Token => Some(&self.token_input),
            Field::Source | Field::Submit => None,
        }
    }

    fn active_input_mut(&mut self) -> Option<&mut TextInput> {
        match self.focus {
            Field::Url => Some(&mut self.url_input),
            Field::Token => Some(&mut self.token_input),
            Field::Source | Field::Submit => None,
        }
    }

    fn connect(&mut self) -> Action {
        let url = self.url_input.value().trim().to_owned();
        if !valid_url(&url) {
            self.problem = Some("an https:// URL is needed (http only for loopback)".into());
            self.set_focus(Field::Url);
            return Action::Many(vec![]);
        }
        let mut args = vec!["init".to_owned(), "--endpoint".into(), url];
        match self.source {
            TokenSource::Stdin => {
                let tok = self.token_input.value().trim();
                if tok.is_empty() {
                    self.problem = Some("paste the API token first".into());
                    self.set_focus(Field::Token);
                    return Action::Many(vec![]);
                }
                args.push("--token-stdin".into());
                self.data
                    .handoff
                    .set_secret(Some(("stdin".into(), tok.to_owned())));
            }
            TokenSource::Env => self.data.handoff.set_secret(None),
        }
        self.problem = None;
        self.data.handoff.set_args(args.clone());
        Action::Effect(Effect::Start(args))
    }

    fn post_actions(&self) -> Vec<(&'static str, &'static str)> {
        let mut items = Vec::new();
        if self.data.repo_root.is_some() && !self.data.repo_has_default_profile {
            items.push((
                "Initialize this repository (.rio/profiles/default.yaml)",
                "Pick reviewer & verifier models so hosted reviews work right away.",
            ));
        }
        items.push((
            "Open rio review",
            "Start reviewing changes against the connected endpoint.",
        ));
        items.push(("Back to setup modes", "Return to previous setup screen."));
        items.push(("Quit", "Leave setup and return to your shell."));
        items
    }
}

impl Screen for ConnectExisting {
    fn title(&self) -> &'static str {
        "Connect existing"
    }
    fn board(&self) -> Board {
        Board::V2
    }
    fn keys(&self) -> &'static [Key] {
        if self.connected_summary.is_some() {
            CONNECTED_KEYS
        } else {
            KEYS
        }
    }
    fn wants_text(&self) -> bool {
        self.connected_summary.is_none() && self.active_input().is_some_and(|i| i.editing)
    }

    fn draw(&self, c: &mut Canvas<'_>, _session: &Session) {
        c.clear(Token::Bg);
        let right = c.width().saturating_sub(2);
        let w = c.width();
        let end = content_end(c);

        if let Some(summary) = &self.connected_summary {
            header(
                c,
                "rio init · connected",
                &[
                    status("✓ connected", Token::Pass),
                    quiet(format!("rio {}", self.data.version)),
                ],
            );
            c.put(2, 2, &bold("Endpoint connected", Token::Pass, Token::Bg));
            clip(
                c,
                2,
                3,
                right,
                &[run(summary.as_str(), Token::Dim, Token::Bg)],
            );
            rule(c, 5);
            let mut y = 7u16;
            clip(c, 2, y, right, &[heading("NEXT STEPS")]);
            y += 2;
            for (i, (label, desc)) in self.post_actions().iter().enumerate() {
                if y + 1 > end {
                    break;
                }
                let focused = i == self.post_choice;
                radio(
                    c,
                    y,
                    2,
                    w,
                    Radio {
                        label,
                        chosen: focused,
                        focused,
                        note: None,
                        tag: (i == 0).then(|| run("recommended", Token::Pass, Token::Bg)),
                    },
                );
                let bg = if focused { Token::Raise } else { Token::Bg };
                if focused {
                    c.fill(y + 1, 0, w, bg);
                    c.put(0, y + 1, &run("▌", Token::Signal, bg));
                }
                clip(c, 6, y + 1, right, &[run(*desc, Token::Faint, bg)]);
                y += 3;
            }
            keybar(c, CONNECTED_KEYS);
            return;
        }

        header(
            c,
            "rio init · --endpoint",
            &[
                status("● connect", Token::Signal),
                quiet(format!("rio {}", self.data.version)),
            ],
        );
        c.put(
            2,
            2,
            &bold("Connect to an existing rio endpoint", Token::Fg, Token::Bg),
        );
        clip(
            c,
            2,
            3,
            right,
            &[run(
                "a teammate already deployed rio in their Cloudflare account",
                Token::Dim,
                Token::Bg,
            )],
        );
        rule(c, 5);
        let mut y = 6;
        let mark = |c: &mut Canvas<'_>, y: u16, on: bool| {
            if on {
                c.put(0, y, &run("▌", Token::Signal, Token::Bg));
                c.cursor(y, 0, w);
            }
        };
        let line = |c: &mut Canvas<'_>, y: &mut u16, x: u16, runs: &[Run]| {
            if *y <= end {
                clip(c, x, *y, right, runs);
            }
            *y += 1;
        };

        line(c, &mut y, 2, &[heading("ENDPOINT")]);
        if y <= end {
            self.url_input.draw(
                c,
                2,
                y,
                usize::from(60.min(right.saturating_sub(2))),
                self.focus == Field::Url,
                "https://rio.<subdomain>.workers.dev",
            );
            mark(c, y, self.focus == Field::Url);
        }
        y += 1;
        let policy = "HTTPS (plain http only for loopback development)";
        let trimmed_url = self.url_input.value().trim();
        let check = if trimmed_url.is_empty() {
            [
                run("·", Token::Faint, Token::Bg),
                run(policy, Token::Faint, Token::Bg),
            ]
        } else if valid_url(trimmed_url) {
            [
                run("✓", Token::Pass, Token::Bg),
                run(policy, Token::Dim, Token::Bg),
            ]
        } else {
            [
                run("✕", Token::Fail, Token::Bg),
                run(
                    "HTTPS required (plain http only for loopback development)",
                    Token::Fg,
                    Token::Bg,
                ),
            ]
        };
        let [glyph, text] = check;
        line(c, &mut y, 2, &[glyph, run(" ", Token::Fg, Token::Bg), text]);
        line(
            c,
            &mut y,
            2,
            &[
                run("✓", Token::Pass, Token::Bg),
                run(" ", Token::Fg, Token::Bg),
                run(
                    "redirects disabled · the bearer token never leaves this origin",
                    Token::Dim,
                    Token::Bg,
                ),
            ],
        );
        y += 1;

        line(c, &mut y, 2, &[heading("API TOKEN")]);
        for (source, label, note) in [
            (
                TokenSource::Stdin,
                "paste token (saved privately, mode 0600)",
                "stored in your Rio config dir · CLI equivalent: rio init --endpoint URL --token-stdin",
            ),
            (
                TokenSource::Env,
                "RIO_API_TOKEN env var",
                "read from environment at review time · takes precedence over any stored token",
            ),
        ] {
            let chosen = self.source == source;
            let focused = chosen && self.focus == Field::Source;
            if y + 1 > end {
                break;
            }
            radio(
                c,
                y,
                2,
                w,
                Radio {
                    label,
                    chosen,
                    focused,
                    note: None,
                    tag: None,
                },
            );
            let bg = if focused { Token::Raise } else { Token::Bg };
            if focused {
                c.fill(y + 1, 0, w, bg);
                c.put(0, y + 1, &run("▌", Token::Signal, bg));
            }
            clip(c, 6, y + 1, right, &[run(note, Token::Faint, bg)]);
            if focused {
                c.cursor(y + 1, 0, w);
            }
            y += 2;
        }
        if y <= end {
            clip(c, 6, y, right, &[run("token", Token::Faint, Token::Bg)]);
            match self.source {
                TokenSource::Stdin => {
                    let focused = self.focus == Field::Token;
                    let cells = 40.min(right.saturating_sub(13 + 22));
                    self.token_input.draw(
                        c,
                        13,
                        y,
                        usize::from(cells),
                        focused,
                        "paste token here",
                    );
                    let (text, fg) = if self.token_input.is_empty() {
                        ("· paste here, echo off", Token::Faint)
                    } else {
                        ("✓ token entered", Token::Pass)
                    };
                    clip(c, 15 + cells, y, right, &[run(text, fg, Token::Bg)]);
                    mark(c, y, focused);
                }
                TokenSource::Env => {
                    let (text, fg) = if self.data.connect.env_token {
                        ("✓ RIO_API_TOKEN is set · nothing stored", Token::Pass)
                    } else {
                        ("· set RIO_API_TOKEN before reviewing", Token::Faint)
                    };
                    clip(c, 13, y, right, &[run(text, fg, Token::Bg)]);
                }
            }
        }
        y += 2;

        line(c, &mut y, 2, &[heading("WRITES")]);
        let config = self.data.config_file();
        let mut writes = vec![(
            config,
            "endpoint.url · existing deployment settings preserved",
        )];
        if self.source == TokenSource::Stdin {
            writes.push((
                format!("{}/credentials", self.data.config_dir),
                "API token · mode 0600",
            ));
        }
        for (path, note) in writes {
            line(
                c,
                &mut y,
                2,
                &[
                    run("+", Token::Pass, Token::Bg),
                    run(format!(" {}", pad(&path, 32)), Token::Fg, Token::Bg),
                    run(note, Token::Faint, Token::Bg),
                ],
            );
        }
        y += 1;
        line(c, &mut y, 2, &[heading("OVERRIDES")]);
        for (name, note) in [
            (
                "RIO_ENDPOINT_URL",
                "replaces the saved endpoint for one shell",
            ),
            ("RIO_API_TOKEN", "replaces the stored token"),
        ] {
            line(
                c,
                &mut y,
                2,
                &[
                    run(pad(name, 18), Token::Signal, Token::Bg),
                    run(note, Token::Faint, Token::Bg),
                ],
            );
        }
        y += 1;
        line(c, &mut y, 2, &[heading("THEN")]);
        for (cmd, note) in [
            (
                "rio review --preset quick",
                "checks run in the endpoint's isolated runner",
            ),
            (
                "rio review --offline",
                "keeps the local deterministic review",
            ),
        ] {
            line(
                c,
                &mut y,
                2,
                &[
                    run(pad(cmd, 28), Token::Fg, Token::Bg),
                    run(note, Token::Faint, Token::Bg),
                ],
            );
        }

        let hy = hint_row(c);
        if self.focus == Field::Submit {
            mark(c, hy, true);
        }
        let x = chip(c, 2, hy, "⏎ connect", 11);
        let mut runs = vec![run("   ", Token::Fg, Token::Bg)];
        runs.extend(key_hint("esc", "back to modes", Token::Bg));
        let x = clip(c, x, hy, right, &runs);
        let notice = match (&self.problem, &self.outcome) {
            (Some(problem), _) => Some(run(format!("✕ {problem}"), Token::Fail, Token::Bg)),
            (None, Some(Outcome::Failed(error))) => {
                Some(run(format!("✕ {error}"), Token::Fail, Token::Bg))
            }
            _ => None,
        };
        if let Some(notice) = notice {
            clip(c, x + 3, hy, right, &[notice]);
        }
        keybar(c, KEYS);
    }

    fn on_key(&mut self, key: KeyEvent, _session: &mut Session) -> Action {
        if self.connected_summary.is_some() {
            let count = self.post_actions().len();
            return match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.post_choice = self.post_choice.saturating_sub(1);
                    Action::None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.post_choice = (self.post_choice + 1).min(count - 1);
                    Action::None
                }
                KeyCode::Esc => Action::Pop,
                KeyCode::Enter => {
                    let needs_repo =
                        self.data.repo_root.is_some() && !self.data.repo_has_default_profile;
                    let idx = self.post_choice;
                    if needs_repo && idx == 0 {
                        return Action::Push(Box::new(RepoInit::for_repo(
                            self.data.clone(),
                            "init:write-profile",
                        )));
                    }
                    let offset = usize::from(needs_repo);
                    match idx.saturating_sub(offset) {
                        0 => Action::Effect(Effect::Step("init:first-review".into())),
                        1 => Action::Pop,
                        _ => Action::Effect(Effect::Quit),
                    }
                }
                _ => Action::None,
            };
        }

        if key.code == KeyCode::Enter && key.modifiers.contains(KeyModifiers::CONTROL) {
            return self.connect();
        }

        match key.code {
            KeyCode::Tab => {
                self.next_field(false);
                return Action::None;
            }
            KeyCode::BackTab => {
                self.next_field(true);
                return Action::None;
            }
            KeyCode::Esc => {
                if let Some(input) = self.active_input_mut()
                    && input.editing
                {
                    input.editing = false;
                    return Action::None;
                }
                return Action::Pop;
            }
            _ => {}
        }

        if let Some(input) = self.active_input_mut() {
            if !input.editing {
                match key.code {
                    KeyCode::Char('i') => {
                        input.editing = true;
                        return Action::None;
                    }
                    KeyCode::Enter => {
                        self.next_field(false);
                        return Action::None;
                    }
                    _ => return Action::None,
                }
            }
            match input.on_key(key) {
                InputOutcome::Handled => {
                    self.problem = None;
                    return Action::None;
                }
                InputOutcome::Blurred => return Action::None,
                InputOutcome::Submitted => {
                    // Advance to next field; on Token, advance to Submit (or connect if URL valid).
                    self.next_field(false);
                    return Action::None;
                }
                InputOutcome::Ignored => return Action::None,
            }
        }

        match (self.focus, key.code) {
            (Field::Source, KeyCode::Up | KeyCode::Char('k')) => {
                self.source = TokenSource::Stdin;
            }
            (Field::Source, KeyCode::Down | KeyCode::Char('j')) => {
                self.source = TokenSource::Env;
            }
            (Field::Source, KeyCode::Enter) => self.next_field(false),
            (Field::Submit, KeyCode::Enter) => return self.connect(),
            _ => {}
        }
        Action::None
    }

    fn on_msg(&mut self, msg: &Msg, _session: &mut Session) -> Action {
        if let Msg::Done(outcome) = msg {
            match outcome {
                Outcome::Ok(text) => {
                    self.outcome = Some(outcome.clone());
                    self.connected_summary = Some(text.clone());
                    self.url_input.editing = false;
                    self.token_input.editing = false;
                }
                Outcome::Failed(_) => {
                    self.outcome = Some(outcome.clone());
                }
                Outcome::Value(_, _) => {}
            }
        }
        Action::None
    }
}
