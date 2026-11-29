//! The host of `rio init` in the interactive UI: I1's data from this machine
//! and the user config, and the effects the init screens ask for. Every step
//! runs the same code as the command without the UI: the dry-run plan, the
//! named deployment steps of `deployment.rs`, and `rio init --endpoint`.

use std::{
    path::Path,
    sync::{Arc, Mutex, atomic::Ordering, mpsc::Sender},
};

use clap::Parser;
use rio_git::Repo;
use rio_tui::{
    Effect, Msg, Outcome,
    init::{
        Account, Check, CheckState, ConfigureData, ConnectData, CredentialStore, Handoff, InitData,
        Provider, Runner, TokenSource,
    },
};
use serde_json::{Value, json};

use crate::{
    Cli, Command,
    deployment::{self, DeployArgs, Deployer, Stopped},
};

/// How the session ended, for the summary printed after the UI closes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Ended {
    /// Nothing ran or was written.
    #[default]
    Nothing,
    /// Deployed: the endpoint.
    Deployed(String),
    /// A deployment stopped at the step, with the error.
    Stopped(String, String),
    /// Connected to an existing endpoint: the config file written.
    Connected(String),
    /// Connecting failed: the error.
    ConnectFailed(String),
    /// Local only: nothing written.
    Local,
    /// A repository or personal profile was written.
    ProfileWritten(String),
}

/// Fast, non-blocking initial data for `rio init` (<5ms: local filesystem + git only).
/// External probes (`docker`, `cf`, Cloudflare `/accounts`) run asynchronously via
/// [`spawn_preflight_probes`] once the alternate screen is already open.
pub fn init_data_fast(skip_probes: bool) -> InitData {
    let directory = crate::config::config_directory().unwrap_or_default();
    let saved = deployment::choices(&DeployArgs::default(), &directory).unwrap_or_default();
    let config = std::fs::read_to_string(directory.join("config.toml"))
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok());
    let endpoint = config
        .as_ref()
        .and_then(|c| c.get("endpoint")?.get("url")?.as_str().map(str::to_owned));
    let has_deployment = config
        .as_ref()
        .is_some_and(|c| c.get("deployment").is_some());
    let env_keys: Vec<String> = [Provider::OpenRouter, Provider::OpenAi, Provider::Anthropic]
        .iter()
        .map(|p| p.key_name().to_owned())
        .filter(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
        .collect();
    let token = std::env::var_os("CLOUDFLARE_API_TOKEN").is_some();
    let cf = on_path("cf");
    let preflight = if skip_probes {
        Vec::new()
    } else {
        vec![
            if token {
                check(CheckState::Ok, "CLOUDFLARE_API_TOKEN set", None)
            } else if cf {
                check(CheckState::Ok, "cf CLI found", None)
            } else {
                check(
                    CheckState::Missing,
                    "cf CLI not found",
                    Some("install cf and run cf auth login, or set CLOUDFLARE_API_TOKEN"),
                )
            },
            check(CheckState::Missing, "checking docker daemon…", None),
            match env_keys.first() {
                Some(key) => check(CheckState::Ok, &format!("{key} set"), None),
                None => check(
                    CheckState::Missing,
                    "no model key in the environment",
                    Some("key will be asked, echo off"),
                ),
            },
        ]
    };
    let mut accounts = Vec::new();
    if let Some(id) = &saved.account_id {
        accounts.push(Account {
            name: "saved account".into(),
            id: id.clone(),
        });
    }
    let provider = match env_keys.first().map(String::as_str) {
        Some("OPENAI_API_KEY") => Provider::OpenAi,
        Some("ANTHROPIC_API_KEY") => Provider::Anthropic,
        _ => Provider::OpenRouter,
    };
    let existing = match (&endpoint, has_deployment) {
        (Some(url), true) => format!("deployment {} · {url}", saved.name),
        (Some(url), false) => format!("endpoint {url}"),
        (None, true) => format!("deployment {} · not finished", saved.name),
        (None, false) => "no deployment yet".into(),
    };
    let (reviewer, verifier) = crate::personal_default_models(&directory);
    let cwd = std::env::current_dir().ok();
    let discovered_repo = cwd
        .as_deref()
        .and_then(|d| rio_git::GixRepo::discover(d).ok())
        .map(|r| r.root().to_owned());
    let repo_has_default_profile = discovered_repo
        .as_deref()
        .is_some_and(|r| r.join(".rio/profiles/default.yaml").exists());
    let repo_root = discovered_repo.as_deref().map(shown_path);
    let global_configured = endpoint.is_some() || has_deployment;
    let custom_provider = saved
        .custom_providers
        .first()
        .map(|cp| rio_tui::init::CustomProviderForm {
            slug: cp.slug.clone(),
            protocol: match cp.protocol {
                crate::providers::Protocol::Anthropic => rio_tui::init::CustomProtocol::Anthropic,
                crate::providers::Protocol::Openai => rio_tui::init::CustomProtocol::OpenAi,
            },
            base_url: cp.base_url.clone(),
            prompt_cache_breakpoints: cp.prompt_cache
                == Some(crate::providers::PromptCache::Breakpoints),
        })
        .unwrap_or_default();

    InitData {
        version: env!("CARGO_PKG_VERSION").into(),
        config_dir: shown_path(&directory),
        preflight,
        existing,
        pending: deployment::pending(),
        configure: ConfigureData {
            accounts,
            account: 0,
            name: saved.name.clone(),
            runner: match saved.runner {
                deployment::Runner::Sandbox => Runner::Sandbox,
                deployment::Runner::SelfHosted => Runner::SelfHosted,
            },
            runner_image: saved.runner_image.clone().unwrap_or_else(|| {
                format!("ghcr.io/pixelinfinito/rio-runner:{}", env!("RIO_VERSION"))
            }),
            provider,
            env_keys,
            credential_store: match saved.credential_store {
                deployment::CredentialStore::Keychain => CredentialStore::Keychain,
                deployment::CredentialStore::File => CredentialStore::File,
            },
            subdomain: saved.workers_subdomain.clone(),
            scopes: Vec::new(),
            plan: None,
            reviewer,
            verifier,
            custom_provider,
        },
        connect: ConnectData {
            url: endpoint.clone().unwrap_or_default(),
            source: TokenSource::Stdin,
            env_token: std::env::var_os("RIO_API_TOKEN").is_some(),
        },
        handoff: Handoff::default(),
        repo_root,
        repo_has_default_profile,
        global_configured,
        existing_endpoint: endpoint,
        loading_probes: !skip_probes,
    }
}

/// Spawn background `docker`, `cf`, Cloudflare `/accounts`, and model catalog probes
/// after the TUI has already drawn its first frame.
pub fn spawn_preflight_probes(runtime: &tokio::runtime::Handle, reply: Sender<Msg>) {
    let reply_catalog = reply.clone();
    runtime.spawn(async move {
        let directory = crate::config::config_directory().unwrap_or_default();
        let saved = deployment::choices(&DeployArgs::default(), &directory).unwrap_or_default();
        let env_keys: Vec<String> = [Provider::OpenRouter, Provider::OpenAi, Provider::Anthropic]
            .iter()
            .map(|p| p.key_name().to_owned())
            .filter(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
            .collect();
        let docker = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            tokio::process::Command::new("docker")
                .args(["info", "--format", "{{.ServerVersion}}"])
                .stdin(std::process::Stdio::null())
                .output(),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .is_some_and(|out| out.status.success());
        let token = std::env::var_os("CLOUDFLARE_API_TOKEN").is_some();
        let cf = on_path("cf");
        let preflight = vec![
            if token {
                json!({"state": "ok", "text": "CLOUDFLARE_API_TOKEN set"})
            } else if cf {
                json!({"state": "ok", "text": "cf CLI found"})
            } else {
                json!({"state": "missing", "text": "cf CLI not found", "hint": "install cf and run cf auth login, or set CLOUDFLARE_API_TOKEN"})
            },
            if docker {
                json!({"state": "ok", "text": "docker daemon running"})
            } else {
                json!({"state": "missing", "text": "docker not running", "hint": "the Sandbox runner copies its image with Docker"})
            },
            match env_keys.first() {
                Some(key) => json!({"state": "ok", "text": format!("{key} set")}),
                None => json!({"state": "missing", "text": "no model key in the environment", "hint": "key will be asked, echo off"}),
            },
        ];
        let mut accounts: Vec<Value> = if token || cf {
            tokio::time::timeout(
                std::time::Duration::from_secs(15),
                deployment::accounts(&saved.cf_profile),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name)| json!({"id": id, "name": name}))
            .collect()
        } else {
            Vec::new()
        };
        if let Some(id) = &saved.account_id
            && !accounts.iter().any(|a| a.get("id").and_then(Value::as_str) == Some(id.as_str()))
        {
            accounts.insert(0, json!({"id": id, "name": "saved account"}));
        }
        let _ = reply.send(Msg::Done(Outcome::Value(
            "init:preflight".into(),
            json!({"preflight": preflight, "accounts": accounts}),
        )));
    });
    // Warm up the searchable model catalog in parallel without blocking startup.
    spawn_catalog_fetch(runtime, reply_catalog, "all".into());
}

pub(crate) fn spawn_catalog_fetch(
    runtime: &tokio::runtime::Handle,
    reply: Sender<Msg>,
    provider_key: String,
) {
    runtime.spawn(async move {
        let directory = crate::config::config_directory().unwrap_or_default();
        let svc = crate::models::ModelCatalogService::new(&directory);
        let (models, note) = if provider_key == "all" {
            let res = svc
                .load(&crate::models::CatalogProvider::OpenRouter, None, false)
                .await;
            let mut list = res.models;
            list.extend(crate::models::curated_models(
                &crate::models::CatalogProvider::OpenAi,
            ));
            list.extend(crate::models::curated_models(
                &crate::models::CatalogProvider::Anthropic,
            ));
            (list, res.note)
        } else {
            let prov = crate::models::CatalogProvider::from_name(&provider_key);
            let key = match prov {
                crate::models::CatalogProvider::OpenAi => std::env::var("OPENAI_API_KEY").ok(),
                crate::models::CatalogProvider::Anthropic => {
                    std::env::var("ANTHROPIC_API_KEY").ok()
                }
                _ => None,
            };
            let res = svc.load(&prov, key.as_deref(), false).await;
            let note = res.note.or_else(|| match res.source {
                crate::models::CatalogSource::Live => Some("live catalog".into()),
                crate::models::CatalogSource::Cached => Some("cached catalog".into()),
                crate::models::CatalogSource::CuratedFallback => {
                    Some("curated fallback (offline)".into())
                }
            });
            (res.models, note)
        };
        let _ = reply.send(Msg::Done(Outcome::Value(
            "models:catalog".into(),
            json!({"models": models, "note": note}),
        )));
    });
}

/// Shared profile writer used by `init:write-profile:<json>` and `review:write-profile:<json>`.
pub(crate) fn write_profile_from_json(
    payload_json: &str,
) -> Result<(String, String, String), String> {
    let payload: Value =
        serde_json::from_str(payload_json).map_err(|e| format!("invalid profile payload: {e}"))?;
    let global = payload
        .get("global")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let default_model = payload
        .get("default_model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let verifier_model = payload
        .get("verifier_model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let posture = payload
        .get("posture")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let write_review_md = payload
        .get("write_review_md")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo_root = rio_git::GixRepo::discover(&cwd)
        .ok()
        .map(|r| r.root().to_owned());
    let config_dir = crate::config::config_directory().map_err(|e| e.to_string())?;
    let target = if global {
        config_dir.join("profiles/default.yaml")
    } else {
        let root = repo_root
            .as_deref()
            .ok_or_else(|| "not inside a Git repository".to_owned())?;
        root.join(".rio/profiles/default.yaml")
    };

    let yaml = if target.exists() {
        let existing = std::fs::read_to_string(&target).map_err(|e| e.to_string())?;
        // If existing YAML is invalid (user recreating broken default.yaml), scaffold fresh.
        match rio_profile::update_profile_models(
            &existing,
            Some(&default_model),
            Some(&verifier_model),
        ) {
            Ok(updated) => updated,
            Err(_) => rio_profile::render_default_profile(&rio_profile::ProfileScaffoldOptions {
                name: if global { "rio-default" } else { "default" },
                extends: "rio/base",
                default_model: &default_model,
                verifier_model: &verifier_model,
                posture,
            })?,
        }
    } else {
        rio_profile::render_default_profile(&rio_profile::ProfileScaffoldOptions {
            name: if global { "rio-default" } else { "default" },
            extends: "rio/base",
            default_model: &default_model,
            verifier_model: &verifier_model,
            posture,
        })?
    };

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    rio_engine::atomic_write(&target, yaml.as_bytes()).map_err(|e| e.to_string())?;

    // Validate written file against ProfileLoader.
    let config = crate::config::MachineConfig::load(repo_root.as_deref().unwrap_or(&cwd))
        .map_err(|e| e.to_string())?;
    crate::loader(repo_root.clone(), &config, cwd)
        .load(Some(&target.display().to_string()))
        .map_err(|e| e.to_string())?;

    if !global
        && write_review_md
        && let Some(root) = repo_root.as_deref()
    {
        let review_md = root.join("REVIEW.md");
        if !review_md.exists() {
            let starter = "# Review Guidance\n\nAdd repository-specific invariants, architecture rules, and review expectations here.\nRio includes this file automatically during hosted reviews.\n";
            let _ = rio_engine::atomic_write(&review_md, starter.as_bytes());
        }
    }

    Ok((shown_path(&target), default_model, verifier_model))
}

fn check(state: CheckState, text: &str, hint: Option<&str>) -> Check {
    Check {
        state,
        text: text.into(),
        hint: hint.map(str::to_owned),
    }
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// A path with the home directory shown as `~`.
fn shown_path(path: &Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let shown = path.display().to_string();
    match shown.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => shown,
    }
}

/// The deployment arguments of `rio init …` as the screens left them.
fn deploy_args(args: &[String]) -> Result<DeployArgs, String> {
    match Cli::try_parse_from(std::iter::once("rio".to_owned()).chain(args.iter().cloned())) {
        Ok(Cli {
            command:
                Command::Init {
                    endpoint: None,
                    deployment,
                    ..
                },
        }) => Ok(deployment),
        Ok(_) => Err("only rio init deploys from here".into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Runs the init flow's effects.
pub struct InitHost {
    /// The user config directory `rio init --endpoint` writes to.
    directory: std::path::PathBuf,
    runtime: tokio::runtime::Handle,
    reply: Sender<Msg>,
    handoff: Handoff,
    /// The deployment, kept between a stop and a retry.
    deployer: Arc<Mutex<Option<Deployer>>>,
    /// Stops a running deployment before its next step.
    cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub ended: Arc<Mutex<Ended>>,
    /// The session ended itself (`init:first-review`, `init:local`).
    done: bool,
    /// `init:first-review` was chosen.
    pub first_review: bool,
    /// `init:repo-setup` was chosen after deploying/connecting.
    pub repo_setup: bool,
    /// The second Ctrl-C ended the session (exit 130).
    pub killed: bool,
}

impl InitHost {
    pub fn new(runtime: tokio::runtime::Handle, reply: Sender<Msg>, handoff: Handoff) -> Self {
        Self {
            directory: crate::config::config_directory().unwrap_or_default(),
            runtime,
            reply,
            handoff,
            deployer: Arc::default(),
            cancel: None,
            thread: None,
            ended: Arc::default(),
            done: false,
            first_review: false,
            repo_setup: false,
            killed: false,
        }
    }

    fn send(&self, outcome: Outcome) {
        let _ = self.reply.send(Msg::Done(outcome));
    }

    fn plan(&self) {
        let outcome = deploy_args(&self.handoff.args()).and_then(|args| {
            deployment::plan(&args).map_err(|e| rio_core::redact(&format!("{e:#}")))
        });
        self.send(match outcome {
            Ok(plan) => Outcome::Value("init:plan".into(), plan),
            Err(error) => Outcome::Failed(error),
        });
    }

    fn save_choices(&self) {
        let outcome = deploy_args(&self.handoff.args()).and_then(|args| {
            (|| {
                let directory = crate::config::config_directory()?;
                rio_git::private_directory(&directory)?;
                let choices = deployment::choices(&args, &directory)?;
                deployment::save_deployment(&directory, &choices)?;
                anyhow::Ok(directory.join("config.toml"))
            })()
            .map_err(|e| rio_core::redact(&format!("{e:#}")))
        });
        self.send(match outcome {
            Ok(file) => Outcome::Ok(format!(
                "choices saved in {} · rio init --from replays them",
                shown_path(&file)
            )),
            Err(error) => Outcome::Failed(error),
        });
    }

    /// `rio init --endpoint <url> [--token-stdin]`, the token from the handoff.
    fn connect(&self, args: &[String]) {
        let url = args
            .iter()
            .position(|a| a == "--endpoint")
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_default();
        let token = if args.iter().any(|a| a == "--token-stdin") {
            match self.handoff.take_secret() {
                Some((name, value)) if name == "stdin" => Some(value),
                _ => return self.send(Outcome::Failed("paste the API token first".into())),
            }
        } else {
            None
        };
        let outcome = crate::connect_endpoint_in(&self.directory, url.clone(), token);
        let mut ended = self.ended.lock().unwrap_or_else(|e| e.into_inner());
        match outcome {
            Ok(file) => {
                *ended = Ended::Connected(file.display().to_string());
                drop(ended);
                self.send(Outcome::Ok(format!(
                    "connected to {} · {} written",
                    rio_core::redact(&url),
                    shown_path(&file)
                )));
            }
            Err(error) => {
                let error = rio_core::redact(&format!("{error:#}"));
                *ended = Ended::ConnectFailed(error.clone());
                drop(ended);
                self.send(Outcome::Failed(error));
            }
        }
    }

    /// Start a deployment of the screens' choices: the same steps as `rio init`.
    fn deploy(&mut self, args: &[String]) {
        if self.thread.as_ref().is_some_and(|t| !t.is_finished()) {
            return self.send(Outcome::Failed("a deployment is running".into()));
        }
        let args = match deploy_args(args) {
            Ok(args) => args,
            Err(error) => return self.fail_start(error),
        };
        let reply = self.reply.clone();
        let reporter: deployment::Reporter = Arc::new(move |progress| {
            if let Ok(value) = serde_json::to_value(&progress) {
                let _ = reply.send(Msg::Done(Outcome::Value("init:step".into(), value)));
            }
        });
        let mut deployer = match Deployer::new(args, false, false, reporter) {
            Ok(deployer) => deployer,
            Err(error) => return self.fail_start(rio_core::redact(&format!("{error:#}"))),
        };
        // The typed key goes to the secrets step only, never into arguments or logs.
        if let Some((name, value)) = self.handoff.take_secret()
            && let Err(error) = deployer.supply(&name, value)
        {
            return self.fail_start(error.to_string());
        }
        self.spawn(deployer);
    }

    /// A deployment that could not start, shown on I4 at the first step.
    fn fail_start(&self, error: String) {
        self.fail_at(deployment::STEPS[0], error);
    }

    /// Back to I4 at `step`: the deploying screen waits for `init:failed`.
    fn fail_at(&self, step: &str, error: String) {
        self.send(Outcome::Value(
            "init:failed".into(),
            json!({"step": step, "error": error}),
        ));
    }

    /// Resume a stopped deployment at its stopped step.
    fn resume(&mut self, self_hosted: bool) {
        if self.thread.as_ref().is_some_and(|t| !t.is_finished()) {
            return self.send(Outcome::Failed("a deployment is running".into()));
        }
        let taken = self
            .deployer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let Some(mut deployer) = taken else {
            return self.fail_start(
                "nothing to resume here; rio deploy resumes a stopped deployment".into(),
            );
        };
        if self_hosted && let Err(error) = deployer.switch_to_self_hosted() {
            let message = rio_core::redact(&format!("{error:#}"));
            let step = deployer.next_step();
            *self.deployer.lock().unwrap_or_else(|e| e.into_inner()) = Some(deployer);
            return self.fail_at(step, message);
        }
        deployer.cancel.store(false, Ordering::Relaxed);
        self.spawn(deployer);
    }

    fn spawn(&mut self, mut deployer: Deployer) {
        self.cancel = Some(deployer.cancel.clone());
        let reply = self.reply.clone();
        let slot = self.deployer.clone();
        let ended = self.ended.clone();
        let runtime = self.runtime.clone();
        self.thread = Some(std::thread::spawn(move || {
            let result = runtime.block_on(deployer.run());
            let (value, end) = match result {
                Ok(()) => {
                    let endpoint = deployer.endpoint().unwrap_or_default().to_owned();
                    (
                        Outcome::Value("init:deployed".into(), deployed(&deployer)),
                        Ended::Deployed(endpoint),
                    )
                }
                Err(stopped) => {
                    let value = failed(&deployer, &stopped);
                    let end = Ended::Stopped(
                        stopped.step.into(),
                        rio_core::redact(&format!("{:#}", stopped.error)),
                    );
                    (Outcome::Value("init:failed".into(), value), end)
                }
            };
            *ended.lock().unwrap_or_else(|e| e.into_inner()) = end;
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(deployer);
            let _ = reply.send(Msg::Done(value));
        }));
    }

    /// Wait for a running deployment (it stops before its next step once cancelled).
    pub fn stop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The `"init:deployed"` value: the endpoint, what was saved, and the resources.
fn deployed(deployer: &Deployer) -> Value {
    let d = &deployer.deployment;
    let directory = deployer.directory();
    let secrets = match d.credential_store {
        deployment::CredentialStore::Keychain => json!({"label": "keychain",
            "path": format!("rio-deployment/{}/{}", d.account_id.as_deref().unwrap_or(""), d.name),
            "note": "Worker secrets copy"}),
        deployment::CredentialStore::File => json!({"label": "secrets",
            "path": shown_path(&directory.join(format!("secrets-{}-{}.json",
                d.account_id.as_deref().unwrap_or("unknown"), d.name))),
            "note": "private file · 0600"}),
    };
    let profile = directory.join("profiles/default.yaml");
    let provider = [
        ("OPENROUTER_API_KEY", "OpenRouter"),
        ("OPENAI_API_KEY", "OpenAI"),
        ("ANTHROPIC_API_KEY", "Anthropic"),
    ]
    .iter()
    .find(|(key, _)| deployer.has_secret(key))
    .map(|(_, name)| *name)
    .unwrap_or("custom provider");
    json!({
        "endpoint": deployer.endpoint().unwrap_or_default(),
        "artifacts": [
            {"label": "config", "path": shown_path(&directory.join("config.toml")),
             "note": "choices only · no secrets"},
            secrets,
            {"label": "profile", "path": shown_path(&profile),
             "note": if deployer.profile_written { "written" } else { "kept" }},
        ],
        "resources": deployer.resources.iter()
            .filter(|(kind, _, _)| !kind.is_empty())
            .map(|(kind, name, reused)| json!({"kind": kind, "name": name, "reused": reused}))
            .collect::<Vec<_>>(),
        "provider": provider,
        "retries": deployer.retries,
    })
}

/// The `"init:failed"` value: the stopped step, the provider's error, what is
/// kept, and the ways on.
fn failed(deployer: &Deployer, stopped: &Stopped) -> Value {
    let message = rio_core::redact(&format!("{:#}", stopped.error));
    let title = rio_core::redact(&stopped.error.to_string());
    // `Cloudflare <path> failed (HTTP …)` names the request.
    let request = title
        .strip_prefix("Cloudflare ")
        .and_then(|rest| rest.split_once(" failed"))
        .map(|(path, _)| path.to_owned())
        .unwrap_or_default();
    let account = deployer.deployment.account_id.clone().unwrap_or_default();
    let dashboard = if account.is_empty() {
        "https://dash.cloudflare.com".to_owned()
    } else {
        format!("https://dash.cloudflare.com/{account}")
    };
    let mut fixes = vec![
        json!({"key": "r", "title": format!("retry from {}", stopped.step),
        "hint": "completed steps are kept and not repeated"}),
    ];
    if ["runner-image", "registry-copy", "sandbox-rollout"].contains(&stopped.step) {
        fixes.push(
            json!({"key": "s", "title": "continue with the self-hosted runner",
            "hint": "rio init --runner self-hosted"}),
        );
    }
    fixes.push(json!({"key": "o", "title": "open the Cloudflare dashboard", "hint": dashboard}));
    fixes.push(json!({"key": "q", "title": "resume later", "hint": "rio deploy resumes it"}));
    let mut created: Vec<String> = Vec::new();
    for (kind, _, _) in &deployer.resources {
        if !kind.is_empty() && !created.contains(kind) {
            created.push(kind.clone());
        }
    }
    json!({
        "step": stopped.step,
        "error": {"title": title, "request": request, "message": message},
        "created": created,
        "fixes": fixes,
        "dashboard": dashboard,
    })
}

impl rio_tui::terminal::Host for InitHost {
    fn run(&mut self, effect: Effect, _reply: &Sender<Msg>) {
        match effect {
            Effect::Step(name) => match name.as_str() {
                "init:plan" => self.plan(),
                "init:save-choices" => self.save_choices(),
                "init:retry" => self.resume(false),
                "init:self-hosted" => self.resume(true),
                "init:first-review" => {
                    self.first_review = true;
                    self.done = true;
                }
                "init:repo-setup" => {
                    self.repo_setup = true;
                    self.done = true;
                }
                "init:local" => {
                    *self.ended.lock().unwrap_or_else(|e| e.into_inner()) = Ended::Local;
                    self.done = true;
                }
                other if other.starts_with("init:write-profile:") => {
                    let payload = other.trim_start_matches("init:write-profile:");
                    match write_profile_from_json(payload) {
                        Ok((path, default_model, verifier_model)) => {
                            *self.ended.lock().unwrap_or_else(|e| e.into_inner()) =
                                Ended::ProfileWritten(path.clone());
                            self.send(Outcome::Value(
                                "init:profile-written".into(),
                                json!({
                                    "path": path,
                                    "default_model": default_model,
                                    "verifier_model": verifier_model,
                                }),
                            ));
                            self.send(Outcome::Ok(format!("saved {path}")));
                        }
                        Err(err) => self.send(Outcome::Failed(err)),
                    }
                }
                other => self.send(Outcome::Failed(format!("{other} is not part of rio init"))),
            },
            Effect::Fetch(name) if name.starts_with("models:catalog:") => {
                let key = name.trim_start_matches("models:catalog:").to_owned();
                spawn_catalog_fetch(&self.runtime, self.reply.clone(), key);
            }
            Effect::Start(args) if args.iter().any(|a| a == "--endpoint") => self.connect(&args),
            Effect::Start(args) => self.deploy(&args),
            Effect::Open(target) => {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                match std::process::Command::new(opener)
                    .arg(&target)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    Ok(_) => self.send(Outcome::Ok(format!("opened {target}"))),
                    Err(error) => self.send(Outcome::Failed(format!("{opener}: {error}"))),
                }
            }
            Effect::Copy(text) => {
                super::review::copy(&text);
                self.send(Outcome::Ok("copied to the clipboard".into()));
            }
            // First Ctrl-C: the deployment stops before its next step; the
            // stopped step stays recorded for `rio deploy`.
            Effect::Cancel => {
                if let Some(cancel) = &self.cancel {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            Effect::Kill => self.killed = true,
            // `deployment.pending` stays recorded, so a later `rio init` offers to resume.
            Effect::Quit => {}
            other => self.send(Outcome::Failed(format!(
                "{} is not part of rio init",
                match other {
                    Effect::Export { .. } => "export",
                    Effect::Feedback { .. } => "feedback",
                    Effect::Edit { .. } => "editing",
                    _ => "this action",
                }
            ))),
        }
    }

    fn finished(&mut self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deploy_arguments_parse_as_rio_init_does() {
        let args: Vec<String> = [
            "init",
            "--account",
            &"a".repeat(32),
            "--name",
            "rio",
            "--runner",
            "self-hosted",
            "--credential-store",
            "file",
        ]
        .map(String::from)
        .into();
        let parsed = deploy_args(&args).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("rio"));
        assert_eq!(parsed.runner, Some(deployment::Runner::SelfHosted));
        assert!(deploy_args(&["review".to_owned()]).is_err());
    }

    #[test]
    fn failure_and_result_values_are_what_the_screens_read() {
        let dir = tempfile::tempdir().unwrap();
        let deployer = Deployer::at(
            dir.path().into(),
            DeployArgs::default(),
            false,
            false,
            Arc::new(|_| {}),
        )
        .unwrap();
        let stopped = Stopped {
            step: "sandbox-rollout",
            error: anyhow::anyhow!(
                "Cloudflare /accounts/a/containers/applications failed (HTTP 400, API codes: 1)"
            ),
        };
        let update: rio_tui::init::FailureUpdate =
            serde_json::from_value(failed(&deployer, &stopped)).unwrap();
        let failure = rio_tui::init::FailureData::from(update);
        assert_eq!(failure.step, "sandbox-rollout");
        assert_eq!(failure.error.request, "/accounts/a/containers/applications");
        assert!(failure.fixes.iter().any(|f| f.key == Some('s')));
        let done: rio_tui::init::DeployedData =
            serde_json::from_value(deployed(&deployer)).unwrap();
        assert_eq!(done.artifacts[0].label, "config");
    }

    fn data() -> InitData {
        InitData {
            version: "0.1.0".into(),
            config_dir: "~/.config/rio".into(),
            preflight: Vec::new(),
            existing: "no deployment yet".into(),
            pending: None,
            configure: ConfigureData {
                accounts: Vec::new(),
                account: 0,
                name: "rio".into(),
                runner: Runner::SelfHosted,
                runner_image: String::new(),
                provider: Provider::OpenRouter,
                env_keys: Vec::new(),
                credential_store: CredentialStore::File,
                subdomain: None,
                scopes: Vec::new(),
                plan: None,
                reviewer: String::new(),
                verifier: String::new(),
                custom_provider: Default::default(),
            },
            connect: ConnectData {
                url: String::new(),
                source: TokenSource::Stdin,
                env_token: false,
            },
            handoff: Handoff::default(),
            repo_root: None,
            repo_has_default_profile: false,
            global_configured: false,
            existing_endpoint: None,
            loading_probes: false,
        }
    }

    #[test]
    fn a_retry_with_nothing_to_resume_returns_to_the_failure_screen() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (reply, messages) = std::sync::mpsc::channel();
        let mut host = InitHost::new(runtime.handle().clone(), reply.clone(), data().handoff);
        for step in ["init:retry", "init:self-hosted"] {
            rio_tui::terminal::Host::run(&mut host, Effect::Step(step.into()), &reply);
            // The deploying screen leaves only on `init:failed`.
            let Msg::Done(Outcome::Value(name, value)) = messages.recv().unwrap() else {
                panic!("{step}: not an init:failed value");
            };
            assert_eq!(name, "init:failed");
            assert_eq!(value["step"], deployment::STEPS[0]);
            assert!(
                value["error"]
                    .as_str()
                    .unwrap()
                    .contains("nothing to resume")
            );
        }
    }

    #[test]
    fn connecting_from_the_screen_writes_what_rio_init_endpoint_token_stdin_writes() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let (ui, cli) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (url, token) = ("https://rio.example.test", "tok-0123456789abcdef0123456789");
        let data = data();
        let mut app = rio_tui::App::new(
            Box::new(rio_tui::init::ConnectExisting::new(data.clone())),
            rio_tui::Theme::select(true, true),
        );
        let mut press = |code| app.update(Msg::Key(KeyEvent::from(code)));
        for ch in url.chars() {
            press(KeyCode::Char(ch));
        }
        press(KeyCode::Tab);
        press(KeyCode::Tab);
        for ch in token.chars() {
            press(KeyCode::Char(ch));
        }
        assert!(
            press(KeyCode::Enter).is_empty(),
            "Enter on Token advances to Submit rather than submitting early"
        );
        let effects = press(KeyCode::Enter);
        assert_eq!(
            effects,
            vec![Effect::Start(
                ["init", "--endpoint", url, "--token-stdin"]
                    .map(String::from)
                    .into()
            )]
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (reply, messages) = std::sync::mpsc::channel();
        let mut host = InitHost::new(
            runtime.handle().clone(),
            reply.clone(),
            data.handoff.clone(),
        );
        host.directory = ui.path().into();
        for effect in effects {
            rio_tui::terminal::Host::run(&mut host, effect, &reply);
        }
        let Msg::Done(Outcome::Ok(text)) = messages.recv().unwrap() else {
            panic!("connected");
        };
        assert!(!text.contains(token));
        assert!(
            data.handoff.secret_name().is_none(),
            "the token is taken once"
        );
        crate::connect_endpoint_in(cli.path(), url.into(), Some(token.into())).unwrap();
        for file in ["config.toml", "credentials"] {
            assert_eq!(
                std::fs::read(ui.path().join(file)).unwrap(),
                std::fs::read(cli.path().join(file)).unwrap(),
                "{file}"
            );
        }
        assert_eq!(
            *host.ended.lock().unwrap(),
            Ended::Connected(ui.path().join("config.toml").display().to_string())
        );
    }
}
