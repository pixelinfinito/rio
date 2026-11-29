//! I2 — the deploy form with live dry-run plan, Custom AI Gateway provider
//! support, cursor-aware text editing, and the searchable model picker.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{
    ConfigureData, CredentialStore, CustomProtocol, DeployingData, InitData, Plan, Provider,
    Runner,
    deploying::Deploying,
    repo_init::fallback_catalog,
    widgets::{
        Radio, chip, clip, content_end, header, heading, hint_row, key_hint, radio, scrolled,
        segments, separator, short_id, split, wrap_items,
    },
};
use crate::{
    Action, Effect, Msg, Outcome, Screen, Session,
    canvas::{Canvas, Run, bold, pad, run},
    chrome::{Board, Key, key, keybar, quiet, status},
    theme::Token,
    widgets::{InputOutcome, ModelPickerOverlay, ModelPickerResult, TextInput},
};

const KEYS: &[Key] = &[
    key("tab", "section"),
    key("↑↓", "select"),
    key("←→", "option"),
    key("⏎", "next/search/deploy"),
    key("p", "plan"),
    key("esc", "back"),
];

/// The form's sections, in `tab` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Account,
    Name,
    Runner,
    Provider,
    CustomSlug,
    CustomProtocol,
    CustomBaseUrl,
    CustomPromptCache,
    Key,
    Reviewer,
    Verifier,
    Credentials,
    Submit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerTarget {
    Reviewer,
    Verifier,
}

/// The `rio init` arguments equivalent to the form's choices. The provider
/// key is never an argument: it travels in the handoff under its env name.
pub fn deploy_args(data: &ConfigureData) -> Vec<String> {
    let mut args = vec!["init".to_owned()];
    if let Some(account) = data.accounts.get(data.account) {
        args.extend(["--account".into(), account.id.clone()]);
    }
    args.extend([
        "--name".into(),
        data.name.clone(),
        "--runner".into(),
        data.runner.flag().into(),
        "--credential-store".into(),
        data.credential_store.flag().into(),
    ]);
    if data.provider == Provider::Custom {
        let slug = data.custom_provider.slug.trim();
        let base_url = data.custom_provider.base_url.trim();
        if !slug.is_empty() && !base_url.is_empty() {
            args.extend([
                "--custom-provider".into(),
                format!(
                    "{slug}:{}:{base_url}",
                    data.custom_provider.protocol.as_str()
                ),
            ]);
        }
    }
    args
}

/// The arguments naming the default profile's models, when they are not the
/// provider's defaults (`rio init --default-model … --verifier-model …`).
pub fn model_args(provider: Provider, reviewer: &str, verifier: &str) -> Vec<String> {
    if provider != Provider::Custom && (reviewer, verifier) == provider.models() {
        return vec![];
    }
    vec![
        "--default-model".into(),
        reviewer.into(),
        "--verifier-model".into(),
        verifier.into(),
    ]
}

/// A model route as profiles write it: `PROVIDER/MODEL`, no spaces.
pub fn valid_model(route: &str) -> bool {
    route.contains('/')
        && !route.starts_with('/')
        && !route.ends_with('/')
        && !route.chars().any(char::is_whitespace)
}

/// A deployment name `rio init` accepts: 3–48 lowercase letters, digits or
/// hyphens, starting with a letter.
pub fn valid_name(name: &str) -> bool {
    (3..=48).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Custom provider slug: lowercase letters, digits or hyphens.
pub fn valid_custom_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 32
        && slug.starts_with(|c: char| c.is_ascii_lowercase())
        && slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Custom provider base URL: HTTPS, no whitespace, not ending in endpoint path.
pub fn valid_custom_base_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://")
        && trimmed.len() > "https://".len()
        && !trimmed.chars().any(char::is_whitespace)
        && !trimmed.contains('?')
        && !trimmed.contains('#')
        && !trimmed.contains('@')
        && !trimmed.ends_with("/chat/completions")
        && !trimmed.ends_with("/messages")
}

/// I2: account, name, runner, provider and key, searchable models, credential store, plan.
pub struct Configure {
    data: InitData,
    form: ConfigureData,
    focus: usize,
    name_input: TextInput,
    key_input: TextInput,
    custom_slug_input: TextInput,
    custom_url_input: TextInput,
    reviewer_input: TextInput,
    verifier_input: TextInput,
    picker: Option<(PickerTarget, ModelPickerOverlay)>,
    /// The choices changed since the plan was made.
    stale: bool,
    /// Why deploy did not start.
    problem: Option<String>,
}

impl Configure {
    pub fn new(data: InitData) -> Self {
        let form = data.configure.clone();
        let (def_rev, def_ver) = form.provider.models();
        let reviewer = if form.reviewer.trim().is_empty() {
            def_rev.to_owned()
        } else {
            form.reviewer.clone()
        };
        let verifier = if form.verifier.trim().is_empty() {
            def_ver.to_owned()
        } else {
            form.verifier.clone()
        };
        let name_input = TextInput::new(form.name.clone());
        let key_input = TextInput::new("").masked();
        let custom_slug_input = TextInput::new(form.custom_provider.slug.clone());
        let custom_url_input = TextInput::new(form.custom_provider.base_url.clone());
        let reviewer_input = TextInput::new(reviewer);
        let verifier_input = TextInput::new(verifier);
        Self {
            data,
            form,
            focus: 0,
            name_input,
            key_input,
            custom_slug_input,
            custom_url_input,
            reviewer_input,
            verifier_input,
            picker: None,
            stale: false,
            problem: None,
        }
    }

    fn sections(&self) -> Vec<Section> {
        let mut s = vec![
            Section::Account,
            Section::Name,
            Section::Runner,
            Section::Provider,
        ];
        if self.form.provider == Provider::Custom {
            s.push(Section::CustomSlug);
            s.push(Section::CustomProtocol);
            s.push(Section::CustomBaseUrl);
            if self.form.custom_provider.protocol == CustomProtocol::Anthropic {
                s.push(Section::CustomPromptCache);
            }
        }
        s.extend([
            Section::Key,
            Section::Reviewer,
            Section::Verifier,
            Section::Credentials,
            Section::Submit,
        ]);
        s
    }

    pub fn section(&self) -> Section {
        let secs = self.sections();
        secs[self.focus.min(secs.len() - 1)]
    }

    fn set_focus(&mut self, next: usize) {
        self.blur_all();
        let len = self.sections().len();
        self.focus = next % len;
        // Auto-activate editing on text inputs when tabbed into so typing works immediately,
        // while `Esc` exits edit mode so global keys (`?`, `:`, `q`, `p`, `s`) work cleanly.
        if let Some(input) = self.active_input_mut() {
            input.editing = true;
        }
    }

    fn advance(&mut self, back: bool) {
        let len = self.sections().len();
        let next = if back {
            (self.focus + len - 1) % len
        } else {
            (self.focus + 1) % len
        };
        self.set_focus(next);
    }

    fn blur_all(&mut self) {
        self.name_input.editing = false;
        self.key_input.editing = false;
        self.custom_slug_input.editing = false;
        self.custom_url_input.editing = false;
        self.reviewer_input.editing = false;
        self.verifier_input.editing = false;
    }

    fn active_input(&self) -> Option<&TextInput> {
        match self.section() {
            Section::Name => Some(&self.name_input),
            Section::Key => Some(&self.key_input),
            Section::CustomSlug => Some(&self.custom_slug_input),
            Section::CustomBaseUrl => Some(&self.custom_url_input),
            Section::Reviewer => Some(&self.reviewer_input),
            Section::Verifier => Some(&self.verifier_input),
            _ => None,
        }
    }

    fn active_input_mut(&mut self) -> Option<&mut TextInput> {
        match self.section() {
            Section::Name => Some(&mut self.name_input),
            Section::Key => Some(&mut self.key_input),
            Section::CustomSlug => Some(&mut self.custom_slug_input),
            Section::CustomBaseUrl => Some(&mut self.custom_url_input),
            Section::Reviewer => Some(&mut self.reviewer_input),
            Section::Verifier => Some(&mut self.verifier_input),
            _ => None,
        }
    }

    fn sync_form_from_inputs(&mut self) {
        self.form.name = self.name_input.value().to_ascii_lowercase();
        self.form.custom_provider.slug = self.custom_slug_input.value().to_ascii_lowercase();
        self.form.custom_provider.base_url = self.custom_url_input.value().trim().to_owned();
        self.form.reviewer = self.reviewer_input.value().to_owned();
        self.form.verifier = self.verifier_input.value().to_owned();
    }

    /// The choices as they stand.
    pub fn choices(&self) -> &ConfigureData {
        &self.form
    }

    /// The models as they stand.
    pub fn models(&self) -> (&str, &str) {
        (self.reviewer_input.value(), self.verifier_input.value())
    }

    /// `rio init` arguments for every choice of the form.
    fn args(&self) -> Vec<String> {
        let mut args = deploy_args(&self.form);
        args.extend(model_args(
            self.form.provider,
            self.reviewer_input.value(),
            self.verifier_input.value(),
        ));
        args
    }

    /// A new provider brings its own default models.
    fn provider_changed(&mut self) {
        let (reviewer, verifier) = if self.form.provider == Provider::Custom {
            let slug = if self.form.custom_provider.slug.is_empty() {
                "custom"
            } else {
                self.form.custom_provider.slug.as_str()
            };
            (
                format!("custom-{slug}/model"),
                format!("custom-{slug}/model"),
            )
        } else {
            let (r, v) = self.form.provider.models();
            (r.to_owned(), v.to_owned())
        };
        self.reviewer_input.set_value(reviewer);
        self.verifier_input.set_value(verifier);
        self.sync_form_from_inputs();
        self.changed();
    }

    fn changed(&mut self) {
        self.stale = self.form.plan.is_some();
        self.problem = None;
    }

    fn key_env_name(&self) -> String {
        if self.form.provider == Provider::Custom {
            self.form.custom_provider.key_env_name()
        } else {
            self.form.provider.key_name().into()
        }
    }

    fn key_in_env(&self) -> bool {
        let expected = self.key_env_name();
        self.form.env_keys.iter().any(|k| k == &expected)
    }

    fn endpoint(&self) -> String {
        match &self.form.subdomain {
            Some(sub) => format!("https://{}.{sub}.workers.dev", self.form.name),
            None => format!("https://{}.<new subdomain>.workers.dev", self.form.name),
        }
    }

    fn plan(&mut self) -> Action {
        self.sync_form_from_inputs();
        self.data.handoff.set_args(self.args());
        Action::Effect(Effect::Step("init:plan".into()))
    }

    fn open_picker(&mut self, target: PickerTarget, session: &Session) -> Action {
        let provider_prefix = match self.form.provider {
            Provider::OpenRouter => "openrouter/",
            Provider::OpenAi => "openai/",
            Provider::Anthropic => "anthropic/",
            Provider::Custom => "custom-",
        };
        let mut catalog: Vec<_> = session
            .model_catalog
            .iter()
            .filter(|m| m.id.starts_with(provider_prefix))
            .cloned()
            .collect();
        if catalog.is_empty() {
            catalog = fallback_catalog()
                .into_iter()
                .filter(|m| m.id.starts_with(provider_prefix))
                .collect();
        }
        let (title, current, peer) = match target {
            PickerTarget::Reviewer => (
                format!("Search {} reviewer model", self.form.provider.name()),
                self.reviewer_input.value(),
                None,
            ),
            PickerTarget::Verifier => (
                format!("Search {} verifier model", self.form.provider.name()),
                self.verifier_input.value(),
                Some(self.reviewer_input.value().to_owned()),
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
        Action::Effect(Effect::Fetch(format!(
            "models:catalog:{}",
            self.form.provider.catalog_key()
        )))
    }

    fn deploy(&mut self) -> Action {
        self.sync_form_from_inputs();
        if !valid_name(&self.form.name) {
            self.problem = Some(
                "name: 3–48 lowercase letters, digits or hyphens, starting with a letter".into(),
            );
            return Action::Many(vec![]);
        }
        let Some(account) = self.form.accounts.get(self.form.account).cloned() else {
            self.problem = Some("no Cloudflare account: run cf auth login".into());
            return Action::Many(vec![]);
        };
        if self.form.provider == Provider::Custom {
            if !valid_custom_slug(&self.form.custom_provider.slug) {
                self.problem = Some("custom slug: lowercase letters, digits or hyphens".into());
                return Action::Many(vec![]);
            }
            if !valid_custom_base_url(&self.form.custom_provider.base_url) {
                self.problem = Some(
                    "custom base URL: HTTPS root URL (must not end in /chat/completions or /messages)"
                        .into(),
                );
                return Action::Many(vec![]);
            }
        }
        if self.key_input.value().trim().is_empty() && !self.key_in_env() {
            self.problem = Some(format!("{} key needed", self.form.provider.name()));
            return Action::Many(vec![]);
        }
        if !valid_model(self.reviewer_input.value()) || !valid_model(self.verifier_input.value()) {
            self.problem = Some("models: write each as PROVIDER/MODEL".into());
            return Action::Many(vec![]);
        }
        let args = self.args();
        self.data.handoff.set_args(args.clone());
        let key_val = self.key_input.value().trim();
        self.data.handoff.set_secret(if key_val.is_empty() {
            None
        } else {
            Some((self.key_env_name(), key_val.to_owned()))
        });
        let deploying = DeployingData::new(
            &account,
            &self.form.name,
            self.form.runner,
            self.form.subdomain.as_deref(),
        );
        Action::Many(vec![
            Action::Effect(Effect::Start(args)),
            Action::Push(Box::new(Deploying::new(deploying))),
        ])
    }

    fn draw_plan(&self, c: &mut Canvas<'_>, x: u16, end: u16) {
        let w = c.width();
        let mut y = 2;
        let line = |c: &mut Canvas<'_>, y: &mut u16, runs: &[Run]| {
            if *y <= end {
                clip(c, x, *y, w, runs);
            }
            *y += 1;
        };
        line(c, &mut y, &[heading("PLAN · rio deploy --dry-run")]);
        match &self.form.plan {
            None => line(
                c,
                &mut y,
                &[run(
                    "p makes the plan · no login, no changes",
                    Token::Faint,
                    Token::Bg,
                )],
            ),
            Some(plan) => {
                let bundle: String = plan.bundle.chars().take(8).collect();
                let summary = format!(
                    "bundle {bundle} · worker {} · {}",
                    plan.worker_version,
                    if plan.changes {
                        "changes pending"
                    } else {
                        "no changes yet"
                    }
                );
                line(c, &mut y, &[run(summary, Token::Faint, Token::Bg)]);
                if self.stale {
                    line(
                        c,
                        &mut y,
                        &[run(
                            "choices changed · p plans again",
                            Token::Warn,
                            Token::Bg,
                        )],
                    );
                }
                y += 1;
                for r in &plan.resources {
                    let (glyph, fg) = match r.action.as_str() {
                        "reuse" => ("↺", Token::Signal),
                        "update" => ("→", Token::Warn),
                        _ => ("+", Token::Pass),
                    };
                    line(
                        c,
                        &mut y,
                        &[
                            run(glyph, fg, Token::Bg),
                            run(" ", Token::Fg, Token::Bg),
                            run(pad(&r.kind, 19), Token::Dim, Token::Bg),
                            run(pad(&r.name, 23), Token::Fg, Token::Bg),
                            run(r.action.as_str(), Token::Faint, Token::Bg),
                        ],
                    );
                }
                if !plan.bindings.is_empty() {
                    y += 1;
                    line(c, &mut y, &[heading("BINDINGS")]);
                    for l in wrap_items(&plan.bindings, 40) {
                        line(c, &mut y, &[run(l, Token::Dim, Token::Bg)]);
                    }
                }
            }
        }
        if !self.form.scopes.is_empty() {
            y += 1;
            line(c, &mut y, &[heading("TOKEN SCOPES · cf auth scopes")]);
            for scope in &self.form.scopes {
                line(
                    c,
                    &mut y,
                    &[
                        run("✓", Token::Pass, Token::Bg),
                        run(" ", Token::Fg, Token::Bg),
                        run(scope.as_str(), Token::Dim, Token::Bg),
                    ],
                );
            }
        }
        y += 1;
        line(c, &mut y, &[heading("SAVED TO")]);
        line(
            c,
            &mut y,
            &[run(self.data.config_file(), Token::Fg, Token::Bg)],
        );
        line(
            c,
            &mut y,
            &[run(
                "choices only · no secrets · no IDs in repo",
                Token::Faint,
                Token::Bg,
            )],
        );
    }

    /// The form's sections on a tall virtual canvas; returns the focused row span.
    fn draw_form(&self, c: &mut Canvas<'_>, left: u16) -> (u16, u16) {
        let end = 90u16;
        let mut focus = (2, 2);
        let section = self.section();
        let right = left.saturating_sub(2);
        let mut y = 2u16;
        let mark = |c: &mut Canvas<'_>, y: u16, on: bool| {
            if on {
                c.put(0, y, &run("▌", Token::Signal, Token::Bg));
                c.cursor(y, 0, left);
            }
        };

        // ACCOUNT
        clip(
            c,
            2,
            y,
            left,
            &[
                heading("ACCOUNT"),
                run(" ".repeat(21), Token::Fg, Token::Bg),
                run("from cf auth · --account ID", Token::Faint, Token::Bg),
            ],
        );
        y += 1;
        if section == Section::Account {
            focus = (y, y + self.form.accounts.len().max(1) as u16 - 1);
        }
        if self.form.accounts.is_empty() && self.data.loading_probes {
            clip(
                c,
                2,
                y,
                left,
                &[run("◐ loading Cloudflare accounts…", Token::Dim, Token::Bg)],
            );
            y += 1;
        }
        for (i, account) in self.form.accounts.iter().enumerate() {
            if y > end {
                break;
            }
            let chosen = i == self.form.account;
            let id = short_id(&account.id);
            radio(
                c,
                y,
                2,
                left,
                Radio {
                    label: &account.name,
                    chosen,
                    focused: chosen && section == Section::Account,
                    note: None,
                    tag: Some(run(id, Token::Faint, Token::Bg)),
                },
            );
            y += 1;
        }
        y += 1;

        // NAME
        if y < end {
            clip(c, 2, y, left, &[heading("NAME")]);
            self.name_input
                .draw(c, 2, y + 1, 20, section == Section::Name, "rio");
            clip(
                c,
                24,
                y + 1,
                right,
                &[run(
                    format!("prefix · {}-team for 2nd install", self.name_input.value()),
                    Token::Faint,
                    Token::Bg,
                )],
            );
            mark(c, y + 1, section == Section::Name);
            if section == Section::Name {
                focus = (y, y + 1);
            }
            y += 3;
        }

        // RUNNER
        if y + 2 < end {
            clip(c, 2, y, left, &[heading("RUNNER")]);
            let runner = usize::from(self.form.runner == Runner::SelfHosted);
            segments(
                c,
                2,
                y + 1,
                right,
                &["Cloudflare Sandbox", "Self-hosted Docker"],
                runner,
            );
            mark(c, y + 1, section == Section::Runner);
            if section == Section::Runner {
                focus = (y, y + 3);
            }
            let (l1, l2) = match self.form.runner {
                Runner::Sandbox => (
                    "standard-4 · 4 vCPU · 12 GiB · network off · fresh per job".to_owned(),
                    format!("copies {} to your registry", self.form.runner_image),
                ),
                Runner::SelfHosted => (
                    "your Docker host pulls jobs · network off · fresh per job".to_owned(),
                    format!("runs {} on your machine", self.form.runner_image),
                ),
            };
            clip(c, 2, y + 2, right, &[run(l1, Token::Dim, Token::Bg)]);
            clip(c, 2, y + 3, right, &[run(l2, Token::Faint, Token::Bg)]);
            y += 5;
        }

        // MODEL PROVIDER
        if y + 4 < end {
            let prov_top = y;
            clip(c, 2, y, left, &[heading("MODEL PROVIDER")]);
            let provider = Provider::ALL
                .iter()
                .position(|p| *p == self.form.provider)
                .unwrap_or(0);
            let names: Vec<&str> = Provider::ALL.iter().map(|p| p.name()).collect();
            segments(c, 2, y + 1, right, &names, provider);
            mark(c, y + 1, section == Section::Provider);
            if section == Section::Provider {
                focus = (prov_top, y + 1);
            }
            y += 2;

            // Custom provider fields
            if self.form.provider == Provider::Custom {
                clip(c, 2, y, right, &[run("slug", Token::Faint, Token::Bg)]);
                self.custom_slug_input.draw(
                    c,
                    11,
                    y,
                    usize::from(24.min(right.saturating_sub(12))),
                    section == Section::CustomSlug,
                    "my-gateway",
                );
                mark(c, y, section == Section::CustomSlug);
                if section == Section::CustomSlug {
                    focus = (prov_top, y);
                }
                y += 1;

                clip(c, 2, y, right, &[run("protocol", Token::Faint, Token::Bg)]);
                segments(
                    c,
                    11,
                    y,
                    right,
                    &["openai", "anthropic"],
                    usize::from(self.form.custom_provider.protocol == CustomProtocol::Anthropic),
                );
                mark(c, y, section == Section::CustomProtocol);
                if section == Section::CustomProtocol {
                    focus = (prov_top, y);
                }
                y += 1;

                clip(c, 2, y, right, &[run("base_url", Token::Faint, Token::Bg)]);
                self.custom_url_input.draw(
                    c,
                    11,
                    y,
                    usize::from(44.min(right.saturating_sub(12))),
                    section == Section::CustomBaseUrl,
                    "https://api.example.com/v1",
                );
                mark(c, y, section == Section::CustomBaseUrl);
                if section == Section::CustomBaseUrl {
                    focus = (prov_top, y);
                }
                y += 1;

                if self.form.custom_provider.protocol == CustomProtocol::Anthropic {
                    let check = if self.form.custom_provider.prompt_cache_breakpoints {
                        "[×]"
                    } else {
                        "[ ]"
                    };
                    clip(
                        c,
                        2,
                        y,
                        right,
                        &[
                            bold(check, Token::Signal, Token::Bg),
                            run(" prompt_cache = breakpoints", Token::Dim, Token::Bg),
                        ],
                    );
                    mark(c, y, section == Section::CustomPromptCache);
                    if section == Section::CustomPromptCache {
                        focus = (prov_top, y);
                    }
                    y += 1;
                }
            }

            // Key row
            let ky = y;
            clip(c, 2, ky, right, &[run("key", Token::Faint, Token::Bg)]);
            if self.key_input.is_empty() && self.key_in_env() {
                clip(
                    c,
                    7,
                    ky,
                    right,
                    &[run(
                        format!("from {}", self.key_env_name()),
                        Token::Dim,
                        Token::Bg,
                    )],
                );
            } else {
                let cells = 38.min(right.saturating_sub(7 + 12));
                self.key_input.draw(
                    c,
                    7,
                    ky,
                    usize::from(cells),
                    section == Section::Key,
                    "paste API key",
                );
                clip(
                    c,
                    9 + cells,
                    ky,
                    right,
                    &[run("✓ echo off", Token::Pass, Token::Bg)],
                );
            }
            mark(c, ky, section == Section::Key);
            if section == Section::Key {
                focus = (prov_top, ky);
            }
            y += 1;

            // Reviewer / Verifier searchable model rows
            for (label, input, this) in [
                ("reviews", &self.reviewer_input, Section::Reviewer),
                ("verifies", &self.verifier_input, Section::Verifier),
            ] {
                clip(c, 2, y, right, &[run(label, Token::Faint, Token::Bg)]);
                let hint_w = 10u16;
                let cells = 40.min(right.saturating_sub(11 + hint_w + 1)).max(12);
                input.draw(
                    c,
                    11,
                    y,
                    usize::from(cells),
                    section == this,
                    "provider/model",
                );
                clip(
                    c,
                    12 + cells,
                    y,
                    right,
                    &[run("⏎ search", Token::Signal, Token::Bg)],
                );
                mark(c, y, section == this);
                if section == this {
                    focus = (prov_top, y);
                }
                y += 1;
            }
            y += 1;
        }

        // CREDENTIALS
        if y + 2 < end {
            let cred_top = y;
            clip(c, 2, y, left, &[heading("CREDENTIALS")]);
            for (i, (store, label, note)) in [
                (CredentialStore::Keychain, "OS keychain", "default"),
                (CredentialStore::File, "file · 0600", "headless hosts"),
            ]
            .into_iter()
            .enumerate()
            {
                let chosen = self.form.credential_store == store;
                radio(
                    c,
                    y + 1 + i as u16,
                    2,
                    left,
                    Radio {
                        label,
                        chosen,
                        focused: chosen && section == Section::Credentials,
                        note: Some((18, run(note, Token::Faint, Token::Bg))),
                        tag: None,
                    },
                );
            }
            if section == Section::Credentials {
                focus = (cred_top, y + 3);
            }
            y += 4;
        }

        // WORKERS.DEV
        if y + 1 < end {
            clip(c, 2, y, left, &[heading("WORKERS.DEV")]);
            let (host, note) = match &self.form.subdomain {
                Some(sub) => (format!("{sub}.workers.dev"), "existing subdomain · reused"),
                None => (
                    "new subdomain".to_owned(),
                    "registered at deploy · --workers-subdomain",
                ),
            };
            clip(
                c,
                2,
                y + 1,
                right,
                &[
                    run(format!("{host}  "), Token::Fg, Token::Bg),
                    run(note, Token::Faint, Token::Bg),
                ],
            );
            y += 3;
        }

        // ENDPOINT + Submit anchor so scrolling to Submit reveals WORKERS.DEV & ENDPOINT at 80×24!
        if y + 1 < end {
            let ep_top = y;
            clip(c, 2, y, left, &[heading("ENDPOINT")]);
            clip(
                c,
                2,
                y + 1,
                right,
                &[bold(self.endpoint(), Token::Signal, Token::Bg)],
            );
            if section == Section::Submit {
                focus = (ep_top.saturating_sub(3), y + 2);
            }
        }
        focus
    }
}

impl Screen for Configure {
    fn title(&self) -> &'static str {
        "Configure"
    }
    fn board(&self) -> Board {
        Board::V2
    }
    fn keys(&self) -> &'static [Key] {
        KEYS
    }
    fn wants_text(&self) -> bool {
        self.picker.is_some() || self.active_input().is_some_and(|i| i.editing)
    }

    fn draw(&self, c: &mut Canvas<'_>, _session: &Session) {
        c.clear(Token::Bg);
        header(
            c,
            "rio init · deploy · step 2 of 3",
            &[
                status("● configure", Token::Signal),
                quiet(format!("rio {}", self.data.version)),
            ],
        );
        let left = split(c, 66);
        let end = content_end(c);
        scrolled(c, left, 2, end, |v| self.draw_form(v, left));
        separator(c, left, 1, c.height().saturating_sub(1));
        let right = left.saturating_sub(2);
        let hy = hint_row(c);
        if let Some(problem) = &self.problem {
            clip(
                c,
                2,
                hy.saturating_sub(1),
                right,
                &[run(format!("✕ {problem}"), Token::Fail, Token::Bg)],
            );
        }
        let deploy_focused = self.section() == Section::Submit;
        if deploy_focused {
            c.put(0, hy, &run("▌", Token::Signal, Token::Bg));
        }
        let mut x = chip(c, 2, hy, "⏎ deploy", 10);
        for (k, label) in [("p", "plan JSON"), ("s", "save choices for --from")] {
            let mut runs = key_hint(k, label, Token::Bg).to_vec();
            runs.insert(0, run("   ", Token::Fg, Token::Bg));
            x = clip(c, x, hy, right, &runs);
        }

        self.draw_plan(c, left + 2, end);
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
                        PickerTarget::Reviewer => self.reviewer_input.set_value(model),
                        PickerTarget::Verifier => self.verifier_input.set_value(model),
                    }
                    self.sync_form_from_inputs();
                    self.changed();
                    self.picker = None;
                    return Action::None;
                }
            }
        }

        let ctrl_enter =
            key.code == KeyCode::Enter && key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl_enter {
            return self.deploy();
        }

        match key.code {
            KeyCode::Tab => {
                self.advance(false);
                return Action::None;
            }
            KeyCode::BackTab => {
                self.advance(true);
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

        // Model fields: Enter or `/` (when not typing inside middle) opens searchable picker.
        if matches!(self.section(), Section::Reviewer | Section::Verifier)
            && key.code == KeyCode::Enter
        {
            let target = if self.section() == Section::Reviewer {
                PickerTarget::Reviewer
            } else {
                PickerTarget::Verifier
            };
            return self.open_picker(target, session);
        }

        // Route editing keys to active TextInput when on a text field.
        let section = self.section();
        if let Some(input) = self.active_input_mut() {
            if !input.editing {
                // While unfocused/blurred, allow `i` to resume editing, `Enter` to advance,
                // and let global/form shortcuts (`p`, `s`) work cleanly!
                match key.code {
                    KeyCode::Char('i') => {
                        input.editing = true;
                        return Action::None;
                    }
                    KeyCode::Enter => {
                        self.advance(false);
                        return Action::None;
                    }
                    KeyCode::Char('p') => return self.plan(),
                    KeyCode::Char('s') => {
                        self.sync_form_from_inputs();
                        self.data.handoff.set_args(self.args());
                        return Action::Effect(Effect::Step("init:save-choices".into()));
                    }
                    _ => return Action::None,
                }
            }
            match input.on_key(key) {
                InputOutcome::Handled => {
                    if section == Section::Name {
                        let clean: String = input
                            .value()
                            .chars()
                            .take(48)
                            .map(|c| c.to_ascii_lowercase())
                            .collect();
                        if clean != input.value() {
                            input.set_value(clean);
                        }
                    }
                    self.sync_form_from_inputs();
                    if section != Section::Key {
                        self.changed();
                    } else {
                        self.problem = None;
                    }
                    return Action::None;
                }
                InputOutcome::Blurred => return Action::None,
                InputOutcome::Submitted => {
                    // Enter in an intermediate text field advances to the next field
                    // instead of prematurely launching Cloudflare deployment.
                    self.sync_form_from_inputs();
                    self.advance(false);
                    return Action::None;
                }
                InputOutcome::Ignored => return Action::None,
            }
        }

        match (self.section(), key.code) {
            (Section::Submit, KeyCode::Enter) => return self.deploy(),
            (
                Section::Account
                | Section::Runner
                | Section::Provider
                | Section::CustomProtocol
                | Section::CustomPromptCache
                | Section::Credentials,
                KeyCode::Enter,
            ) => {
                self.advance(false);
                return Action::None;
            }
            (Section::Account, KeyCode::Up | KeyCode::Char('k')) => {
                self.form.account = self.form.account.saturating_sub(1);
                self.changed();
            }
            (Section::Account, KeyCode::Down | KeyCode::Char('j')) => {
                self.form.account =
                    (self.form.account + 1).min(self.form.accounts.len().saturating_sub(1));
                self.changed();
            }
            (Section::Credentials, KeyCode::Up | KeyCode::Char('k')) => {
                self.form.credential_store = CredentialStore::Keychain;
                self.changed();
            }
            (Section::Credentials, KeyCode::Down | KeyCode::Char('j')) => {
                self.form.credential_store = CredentialStore::File;
                self.changed();
            }
            (Section::Runner, KeyCode::Left | KeyCode::Char('h')) => {
                self.form.runner = Runner::Sandbox;
                self.changed();
            }
            (Section::Runner, KeyCode::Right | KeyCode::Char('l')) => {
                self.form.runner = Runner::SelfHosted;
                self.changed();
            }
            (Section::Provider, KeyCode::Left | KeyCode::Char('h')) => {
                let i = Provider::ALL
                    .iter()
                    .position(|p| *p == self.form.provider)
                    .unwrap_or(0);
                self.form.provider = Provider::ALL[i.saturating_sub(1)];
                self.provider_changed();
            }
            (Section::Provider, KeyCode::Right | KeyCode::Char('l')) => {
                let i = Provider::ALL
                    .iter()
                    .position(|p| *p == self.form.provider)
                    .unwrap_or(0);
                self.form.provider = Provider::ALL[(i + 1).min(Provider::ALL.len() - 1)];
                self.provider_changed();
            }
            (Section::CustomProtocol, KeyCode::Left | KeyCode::Char('h')) => {
                self.form.custom_provider.protocol = CustomProtocol::OpenAi;
                self.form.custom_provider.prompt_cache_breakpoints = false;
                self.changed();
            }
            (Section::CustomProtocol, KeyCode::Right | KeyCode::Char('l')) => {
                self.form.custom_provider.protocol = CustomProtocol::Anthropic;
                self.changed();
            }
            (Section::CustomPromptCache, KeyCode::Char(' ')) => {
                self.form.custom_provider.prompt_cache_breakpoints =
                    !self.form.custom_provider.prompt_cache_breakpoints;
                self.changed();
            }
            (_, KeyCode::Char('p')) => return self.plan(),
            (_, KeyCode::Char('s')) => {
                self.sync_form_from_inputs();
                self.data.handoff.set_args(self.args());
                return Action::Effect(Effect::Step("init:save-choices".into()));
            }
            _ => {}
        }
        Action::None
    }

    fn on_msg(&mut self, msg: &Msg, session: &mut Session) -> Action {
        if let Msg::Done(Outcome::Value(name, value)) = msg {
            if name == "init:plan"
                && let Ok(plan) = serde_json::from_value::<Plan>(value.clone())
            {
                self.form.plan = Some(plan);
                self.stale = false;
            } else if name == "init:preflight" {
                self.data.apply_preflight_json(value);
                if self.form.accounts.is_empty() && !self.data.configure.accounts.is_empty() {
                    self.form.accounts = self.data.configure.accounts.clone();
                    self.form.account = self.data.configure.account;
                }
            } else if name == "models:catalog"
                && let Some((_, picker)) = &mut self.picker
            {
                let provider_prefix = match self.form.provider {
                    Provider::OpenRouter => "openrouter/",
                    Provider::OpenAi => "openai/",
                    Provider::Anthropic => "anthropic/",
                    Provider::Custom => "custom-",
                };
                let filtered: Vec<_> = session
                    .model_catalog
                    .iter()
                    .filter(|m| m.id.starts_with(provider_prefix))
                    .cloned()
                    .collect();
                if !filtered.is_empty() {
                    picker.update_catalog(filtered, session.model_catalog_note.clone());
                }
            }
        }
        Action::None
    }
}
