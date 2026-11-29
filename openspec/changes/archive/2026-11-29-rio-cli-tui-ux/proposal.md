# Proposal

## Why

Real-user QA and code review of `rio init`, `rio review`, and `rio-tui` revealed severe onboarding and navigation friction: `rio init` repeatedly prompts for full Cloudflare gateway deployment even when a global gateway is already configured, `rio review` fails or silently degrades on repositories lacking `.rio/profiles/default.yaml` without offering to create one, model configuration requires memorizing and hand-typing opaque `provider/model` strings, and the TUI traps users in dead-end screens where `Esc` does nothing, feedback notices are silently dropped, and startup freezes the terminal for 2.5–2.7 seconds.

## What Changes

- **State-aware `rio init` (Global vs. Repository setup)**:
  - Automatically detect existing global configuration (`~/.config/rio/config.toml` endpoint/deployment) and whether the current directory is inside a Git repository.
  - When a global gateway is already configured and `rio init` is run inside a repository, default to **Repository Setup** (creating/updating `.rio/profiles/default.yaml`, optional `.rio/qa.yaml`, and optional `REVIEW.md`) while keeping global gateway management and model editing one selection away.
  - Add explicit `--repo` and `--global` scope flags, surface an active `"Resume deployment at <step>"` primary action when `deployment.pending` is recorded, and stop deleting `[deployment]` metadata when reconnecting an endpoint (`rio init --endpoint`).
- **Profile creation & missing `default.yaml` intelligence**:
  - Add `rio profile init` (interactive + non-interactive flags) to scaffold `.rio/profiles/default.yaml` (inheriting `rio/base`, detecting repo roots, and choosing reviewer/verifier models) and `rio profile models` to update configured models without hand-editing YAML.
  - Detect missing `.rio/profiles/default.yaml` or empty `models: {}` before `rio review` fails on the worker (e.g., `single verifier must use a different model` on `--preset quick` or `--profile default` exit 2) or silently runs zero agents; show an actionable prompt in both TUI (`StartScreen` inline creation flow) and CLI (`--no-tui` / TTY prompt + suggestion).
- **Searchable model picker & provider catalog**:
  - Add an async-cached provider model catalog fetcher (OpenRouter public `/api/v1/models`, OpenAI `/v1/models`, Anthropic `/v1/models`, optional OpenAI-compatible custom provider `/models`, plus a curated offline fallback catalog).
  - Replace bare text inputs for reviewer and verifier models with a fuzzy-searchable model picker modal in the TUI and a searchable interactive selector in CLI mode, enforcing verifier/reviewer independence warnings for single-voter presets.
  - Bring Custom AI Gateway Provider setup to the TUI (`Configure`), initialize form models from existing profiles when present, and honor explicit model updates in `deployment.rs` instead of silently skipping when `~/.config/rio/profiles/default.yaml` already exists.
- **Unified TUI back navigation & screen stack**:
  - Replace destructive `Action::Replace` transitions (`StartScreen → LiveScreen`, `LiveScreen → FindingsScreen`) with a reversible navigation stack so users can always return to `StartScreen` after a failed, cancelled, or finished review.
  - Establish a universal `Esc` layer-peel contract: close active overlay/picker → blur active text field → return from detail pane to list pane → pop back to previous screen (including from Deploy `Failed`, `LiveScreen` on failure/completion, `Findings`, `Publish`, and `ConnectExisting`).
  - Add breadcrumb navigation in the top chrome and always show `esc back` in the bottom keybar when a previous screen exists.
  - Fix `Configure` and `ConnectExisting` focus/key handling so text fields do not hijack global keys (`?`, `:`, `q`, `p`, `s`) when unfocused, `Enter` advances form fields instead of immediately triggering deploy, and `Up`/`Down` never mutates sibling radio groups while typing.
  - Make `Deployed` (`I5`) transition directly into repo init / review `StartScreen` instead of exiting the process, and give `ConnectExisting` (`I6`) a clear post-connect completion state.
- **TUI feedback, startup responsiveness & QA polish**:
  - Render `session.notice` in a unified global toast bar in `App` so copy/save/doctor actions never fail silently; make `d` on `StartScreen` open an actual scrollable Doctor modal.
  - Enter the TUI alternate screen immediately (<50ms) and run `docker`, `cf`, git selection, and `preflight` checks asynchronously with loading indicators instead of freezing the terminal for 2.5s+ and corrupting typeahead.
  - Make `Configure` vertically scrollable for `80×24` terminals and upgrade single-line text inputs with cursor movement (`←/→`, `Home`/`End`, `Ctrl-A`/`Ctrl-E`, `Ctrl-U`/`Ctrl-W`) and paste newline trimming.
  - Fix broken promises and keybinding bugs discovered in live QA: `ExportScreen` real overwrite confirmation and accurate Tab hint, `Palette` honest action labeling (`⏎ copy` vs `⏎ run`), duplicate `secrets` row in `LiveScreen`, stale `from <profile>` and blank offline `preset` row on `StartScreen`, non-interactive `▾` chevrons (`origin/main ▾`, `sort: policy ▾`), `FindingsScreen` 0-finding empty summary + skip `QuitDialog` on clean unsaved 0-finding runs, `HistoryScreen` `j` key conflict, `MatrixScreen` `l` key conflict + active-run `Esc` guard, `QuitDialog` `j/k` support, `Help` QA tab count, `PublishScreen` `e` label, and missing `rio --help` command/flag descriptions.

## Capabilities

### New Capabilities
- `cli/init`: State-aware global vs. repository initialization, pending deployment resume, endpoint connection preservation, and `--repo`/`--global` scopes.
- `terminal-ui`: Universal TUI back-navigation stack, searchable model picker modal, global toast feedback, non-blocking async startup, scrollable `80×24` forms, full text-field editing, and accurate keybindings/affordances (builds on and reconciles the unarchived `rio-tui-pr-comments` `terminal-ui` delta).

### Modified Capabilities
- `cli/profile`: Add `rio profile init` and `rio profile models` subcommands for interactive and flag-driven profile creation and model updates.
- `cli/review`: Add missing `.rio/profiles/default.yaml` / unconfigured-models detection with actionable creation suggestions in CLI and interactive inline creation in TUI, plus complete CLI help documentation.
- `model-providers`: Add provider model catalog fetching, local caching, curated offline fallback, TUI custom provider setup, and honoring explicit model updates over an existing personal `default.yaml`.

## Impact

- **Crates modified**: `crates/rio-cli` (`main.rs`, `config.rs`, `deployment.rs`, `providers.rs`, `tui/{mod,init,review,qa,team}.rs`, new `models.rs` catalog module), `crates/rio-tui` (`app.rs`, `chrome.rs`, `init/*`, `review/*`, `qa/*`, `team/*`, `guide/*`, shared `text_input` & `model_picker` widgets), and `crates/rio-profile` (profile scaffolding/serialization helper).
- **Specs & Tests**: Reconciles/extends unarchived `openspec/changes/rio-tui-pr-comments/specs/terminal-ui/spec.md` (golden snapshots under `crates/rio-tui/tests/snapshots/` will need updating where chrome/keybars/layouts intentionally improve).
- **Compatibility**: Preserves all non-interactive CLI flags, exit codes, JSON/SARIF/Markdown output contracts, and `CI`/`--no-tui` scripting behavior. No breaking changes to `config.toml` or `profile-v1` YAML schema.
