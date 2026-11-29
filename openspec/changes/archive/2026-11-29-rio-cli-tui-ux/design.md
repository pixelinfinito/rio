# Design

## Context

See `proposal.md` for motivation and `specs/` for the full behavioral contract. Today:
- `rio-cli` implements `rio init` solely as a global Cloudflare deployment or endpoint-connection flow (`crates/rio-cli/src/tui/init.rs`, `crates/rio-cli/src/deployment.rs`), performing synchronous `docker info`, `cf auth whoami`, and Cloudflare API requests before entering the TUI alternate screen.
- `rio-cli` implements `rio review` TUI startup (`crates/rio-cli/src/tui/review.rs`) by running git diff selection across all three modes and tool `preflight()` synchronously before entering raw mode, and drops out to streaming stderr whenever profile loading fails.
- `rio-tui` uses a `Vec<Box<dyn Screen>>` stack in `App` (`crates/rio-tui/src/app.rs`), but `StartScreen → LiveScreen` and `LiveScreen → FindingsScreen` use `Action::Replace`, `Failed::on_key` swallows `Esc`, text inputs are bare `String` push/pop fields without cursor or edit-mode separation, and `session.notice` is ignored by 5 core screens.
- Unarchived change `openspec/changes/rio-tui-pr-comments` currently defines the baseline `terminal-ui` delta and golden cell-grid snapshots (`crates/rio-tui/tests/snapshots/`). This design reconciles and extends that architecture cleanly without breaking non-interactive CLI contracts, `config.toml`, or `profile-v1` YAML schemas.

## Goals / Non-Goals

**Goals:**
- Provide an instant-render (<50ms) async startup architecture for both `rio init` and `rio review`.
- Establish a single, predictable `Esc` layer-peel and push/pop navigation stack across all `rio-tui` screens.
- Introduce a reusable, cached provider model catalog + fuzzy-search modal shared by `rio init`, `rio profile init`, `rio profile models`, and inline `rio review` recovery.
- Separate global gateway setup from repository initialization cleanly while keeping all existing non-interactive CLI flags backward-compatible.
- Eliminate every P0/P1/P2 TUI UX defect verified during live PTY QA.

**Non-Goals:**
- Changing the `profile-v1` YAML schema, `config.toml` schema, or Cloudflare Worker API contracts.
- Changing exit codes or `--format json|md|sarif` output formats for scripts and CI.
- Adding remote model-benchmarking or interactive multi-line YAML editors inside the TUI.

## Decisions

### 1. State-Aware `rio init` Dispatch & Mode Taxonomy
- **Decision**: Introduce a dedicated `InitContext` probe (cheap, local-only filesystem + git check: `<5ms`) before choosing the landing screen:
  - `has_global_endpoint`: `config.endpoint_url.is_some()`
  - `has_global_deployment`: `config.deployment.is_some()`
  - `pending_step`: `config.deployment.as_ref().and_then(|d| d.pending.as_ref())`
  - `repo_root`: `rio_git::discover_repo(cwd).ok()`
  - `repo_default_profile`: `repo_root.join(".rio/profiles/default.yaml").exists()`
- When `scope == Auto`:
  - If `repo_root.is_some()` and `(has_global_endpoint || has_global_deployment)` and `pending_step.is_none()` → land on a **Repository & Workspace Hub** (`InitHub` screen) with `"Initialize this repository"` (or `"Edit repository profile"` if already present) preselected, `"Edit global models & credentials"`, and `"Manage or redeploy gateway"` below it.
  - If `pending_step.is_some()` → land on `ChooseMode` with `"Resume deployment at <step>"` as option 0.
  - Otherwise → land on `ChooseMode` (Deploy / Connect Existing / Local Only).
- `--repo` forces `RepoInit` directly without ever spawning `cf` or `docker`. `--global` forces `ChooseMode`.
- **Alternative considered**: Keeping `rio init` global-only and adding a separate `rio repo-init` command. Rejected because users naturally type `rio init` inside a repo and should not have to remember two init commands; `rio profile init` still exists for focused profile scaffolding and scripting.

### 2. Profile Scaffolding & Comment-Preserving YAML Model Updates
- **Decision**: Add a small `rio_profile::scaffold` module in `crates/rio-profile`:
  - `render_default_profile(extends, default_model, verifier_model, posture)` generates clean, documented `version: 1` YAML and validates it through `ProfileLoader` before returning.
  - `update_profile_models(yaml_source, default_model, verifier_model)` updates `models.default` / `models.verifier` while preserving all other sections (`steps`, `suppress`, `fail_on`, `budget`, `always_human`). Use targeted YAML mapping mutation (or structured round-trip via `serde_yaml` / `yaml_edit` preserving sections) and re-validate against `ProfileLoader` before writing atomically (write temp + rename).
- **Missing-profile detection in `rio review`**:
  - Distinguish three states during `review` startup:
    1. `ProfileState::ExplicitMissingDefault` (`--profile default` not found)
    2. `ProfileState::ImplicitBaseNoModels` (no `--profile`, fell back to `rio/base`, `models.default` missing, online mode with endpoint)
    3. `ProfileState::Invalid(err)` (broken `.rio/profiles/default.yaml`)
  - In TUI mode, `StartScreen` still opens (never silently aborts on `ImplicitBaseNoModels` or `ExplicitMissingDefault`) with a prominent warning banner + `n create .rio/profiles/default.yaml` action that pushes the `RepoProfileWizard` screen; on save, `StartScreen` reloads profile/preflight data in place.
  - In `--no-tui` interactive TTY mode, print the diagnostic and prompt `[Y/n] Create .rio/profiles/default.yaml now?`; in non-TTY / CI / `--format json`, preserve exact exit code 2 and enrich the error message/details with the `rio profile init` / `--offline` hint.
- **Alternative considered**: Auto-creating `.rio/profiles/default.yaml` silently on `rio review`. Rejected because writing tracked repository files without user consent violates least surprise and breaks read-only CI environments.

### 3. Provider Model Catalog & Searchable Picker Architecture
- **Decision**: Create `crates/rio-cli/src/models.rs` (`ModelCatalogService`) and `crates/rio-tui/src/widgets/model_picker.rs` (`ModelPickerOverlay`):
  - **Data model**: `CatalogModel { id: String, display_name: String, provider: ProviderKind, context_length: Option<u64>, input_per_million: Option<f64>, output_per_million: Option<f64>, recommended: bool }`.
  - **Fetching**: Async HTTP calls via existing `reqwest` client with a tight timeout (4s):
    - OpenRouter: `GET https://openrouter.ai/api/v1/models` (public, no auth required).
    - OpenAI: `GET https://api.openai.com/v1/models` (when key available, filter chat/reasoning families).
    - Anthropic: `GET https://api.anthropic.com/v1/models` (when key available, `anthropic-version` header).
    - Custom OpenAI-compatible: `GET <base_url>/models` (best-effort, non-fatal).
  - **Caching**: Write JSON to `<config_dir>/cache/model-catalog-v1.json` (keyed by provider slug + timestamp, 24h TTL, mode `0600`, strictly excluding any API key/header).
  - **Curated fallback**: Embed an up-to-date curated list per built-in provider so offline/unauthenticated users immediately get sensible searchable options and can still press `Enter` to confirm any custom typed ID.
  - **Fuzzy matching**: Simple zero-dependency subsequence + token-prefix scorer in `rio-tui` (prioritizing exact prefix, then token matches across vendor/model/name, then `recommended` flag).
  - **CLI fallback (`--no-tui` TTY)**: Numbered filterable prompt loop (type substring to filter, number to pick, or exact `provider/model` string) so non-TUI users also get model search.
- **Alternative considered**: Requiring an API key before fetching OpenRouter models or bundling a huge static list. Rejected because OpenRouter's `/api/v1/models` is free/public and models change rapidly; hybrid cached-live + curated-fallback gives both freshness and offline resilience.

### 4. Reversible TUI Screen Stack & Universal `Esc` Layer-Peel
- **Decision**: Refactor `App` (`crates/rio-tui/src/app.rs`) and screen transitions:
  - Keep `StartScreen` on the stack when pushing `LiveScreen` (`Action::Push(live)` instead of `Action::Replace`). When `LiveScreen` finishes, `Action::Replace(findings)` replaces `LiveScreen` with `FindingsScreen` — keeping `StartScreen` right underneath at index 0! Thus:
    - `StartScreen` → `LiveScreen` (failed/cancelled) → `Esc` pops cleanly back to `StartScreen`.
    - `StartScreen` → `FindingsScreen` → `Esc` (from list) pops cleanly back to `StartScreen` (and `FindingsScreen` Detail → `Esc` returns to List first).
  - Add `Screen::breadcrumb(&self) -> &'static str` so `chrome::draw_header` automatically renders breadcrumbs (`Setup › Deploy › Configure`) when `stack.len() > 1`, and `App` ensures `esc back` is surfaced when `stack.len() > 1`.
  - Remove `Esc` swallowing in `Failed` (`init/deploying.rs:871`) so `Esc` pops back to `Configure`.
  - On `Deployed` (`I5`), wire `init:first-review` / `init:repo-init` through a shared in-process `TuiHost` router (or host handoff loop in `rio-cli/src/tui/mod.rs`) so transitioning from `rio init` into `RepoInit` or `StartScreen` stays inside the same TUI session without dropping to shell.
  - On `ConnectExisting` (`I6`), add a `Connected` completion state after save with explicit actions (`Initialize this repo` if applicable, `Open review`, `Back to modes`, `Quit`).
  - On `MatrixScreen` (`Q2`), guard `Esc` when `run_active` with an inline confirm bar (`QA run is still active — esc again to leave live view, c to cancel run`).
- **Alternative considered**: Adding a separate `Backspace` key for back navigation. Rejected because `Esc` is already documented as the global back key in `terminal-ui` and expected by terminal users.

### 5. Explicit Text-Input Widget & Modal Edit Focus
- **Decision**: Introduce a shared `TextInput` component (`crates/rio-tui/src/widgets/text_input.rs`) with `value: String`, `cursor: usize` (UTF-8 char boundary safe), horizontal viewport offset, and `editing: bool` state:
  - Supports `←/→`, `Home/End`, `Ctrl-A/Ctrl-E`, `Backspace`, `Delete`, `Ctrl-U`, `Ctrl-W`, and paste sanitization (stripping `\r\n`).
  - On forms (`Configure`, `ConnectExisting`), `Enter` on an intermediate field advances to the next field (or opens the `ModelPickerOverlay` for model fields); explicit Submit button / `Ctrl-Enter` / `Enter` on the final action row triggers `deploy()` / `connect()`.
  - When a text field is actively editing, `Esc` blurs edit mode first so global keys (`?`, `:`, `q`, `p`, `s`) work predictably without corrupting field values; pressing `Esc` again pops the screen.
  - Wrap `Configure` body in a vertical scroll container keyed to the focused section's y-offset so `80×24` terminals never clip `CREDENTIALS`, `WORKERS.DEV`, or `ENDPOINT`.

### 6. Unified Toast Bar & Async Non-Blocking Startup
- **Decision**:
  - **Toast bar**: Render `session.notice` centrally in `App::draw` (1 row above the key bar when present, styled by `NoticeKind::{Info, Success, Warn, Error}`), removing ad-hoc per-screen notice plumbing so no screen can ever drop notices. Clear on the next unrelated keypress or after 4s tick.
  - **Async startup**: Split `tui/init.rs` and `tui/review.rs` into:
    1. Instant synchronous phase (<50ms): load `config.toml`, detect git root, open terminal raw mode + alternate screen, render initial frame with `"checking…"` placeholders.
    2. Background async tasks (`tokio::spawn` sending typed `HostEvent` messages over the existing event channel):
       - `init`: `docker info`, `cf auth whoami`, Cloudflare `/accounts`, model catalog warmup.
       - `review`: `git` diffs for working-tree/staged/branch, `preflight()` tool probes, profile load & council/model validation.
    - When profile selection changes on `StartScreen`, dispatch a lightweight background `ReloadProfile(name)` event to refresh `profile_source`, warnings, and agent/preset counts accurately.
  - **Live QA polish fixes**:
    - Deduplicate `CheckKind::Secrets` in `review/start.rs` when building `LiveData`.
    - Hide/skip the `preset` row on `StartScreen` when `offline == true`.
    - Replace `d` notice stub on `StartScreen` with a real scrollable `DoctorOverlay`.
    - Remove fake `▾` chevrons on non-interactive `origin/main` and `sort: policy` (or wire real base/sort cycling where trivial — specifically make `sort` cycle `policy / severity / file` on `s` or remove `▾`, and keep base ref honest).
    - Update `FindingsScreen` empty state to render a clean summary panel when `report.findings.is_empty()`, and suppress `QuitDialog` when `findings.is_empty() && !session.modified`.
    - Implement real overwrite confirmation modal/inline prompt in `ExportScreen` and make `Tab` hint truthful (and add basic path completion on `Tab` when Path is focused, `↓` to move to Options).
    - Fix keybinding conflicts (`HistoryScreen` `j` → move down, `y`/`J` → copy JSON; `MatrixScreen` `l` → move right, `f` → follow log; `QuitDialog` `j/k`; `Palette` `⏎ copy` label for CLI-only items; `Help` QA tab count; `PublishScreen` `e` label).
    - Populate clap `///` doc comments across `crates/rio-cli/src/main.rs`.

## Risks / Trade-offs

- **[Golden snapshot churn]** Updating `chrome`, keybars (`esc back`), `Configure` scroll layout, and `FindingsScreen` empty state will intentionally alter existing TUI golden snapshots in `crates/rio-tui/tests/snapshots/` (introduced by unarchived `rio-tui-pr-comments`). → **Mitigation**: Update snapshots deliberately in the same PR and document each intentional visual delta; verify both `120×40` and `80×24` snapshot suites pass.
- **[Overlap with unarchived `rio-tui-pr-comments`]** Both changes touch `terminal-ui`. → **Mitigation**: Keep `specs/terminal-ui/spec.md` purely additive/reconciling with `rio-tui-pr-comments` requirements (e.g., fulfilling its `Global keys` and `Resumable init failure` contracts that the current code violates) so either archive order merges cleanly.
- **[Live provider catalog API changes / rate limits]** Upstream `/models` responses could change shape or time out. → **Mitigation**: Defensive JSON parsing ignoring unknown fields, 4s timeout, 24h local cache, and always-available curated fallback + raw custom model entry.
- **[Async startup race with immediate user `Enter`]** A user might press `Enter` on `StartScreen` before `preflight()` finishes. → **Mitigation**: Allow `Enter` immediately once the active selection's diff & profile are ready (or queue start until the active profile resolves) while non-blocking preflight probes finish independently.

## Migration Plan

No user migration or schema migration is required:
- Existing `~/.config/rio/config.toml` and `.rio/profiles/default.yaml` files work unchanged.
- Existing scripts, CI pipelines, and `--no-tui` invocations preserve identical flags and exit codes.
- Model catalog cache is created lazily under `<config_dir>/cache/` and can be deleted safely at any time.
