# cli/init Specification

## Purpose

Make `rio init` state-aware by distinguishing global machine gateway configuration (`~/.config/rio/`) from repository configuration (`.rio/`), so developers who already configured their global gateway once can initialize repositories cleanly without being repeatedly prompted to redeploy Cloudflare infrastructure.

## Requirements

### Requirement: State-aware global vs. repository landing
When `rio init` runs without `--global`, `--endpoint`, or deploy-only flags, it SHALL inspect `config.toml` and whether the current directory is inside a Git repository. When a global endpoint or deployment is already configured inside a Git repository, `rio init` SHALL default to repository setup (`.rio/profiles/default.yaml`, optional `.rio/qa.yaml` and `REVIEW.md`) while keeping global model and gateway management selectable. Without global configuration, it SHALL open global onboarding.

#### Scenario: Running rio init inside a repo when global gateway already exists
- **WHEN** `~/.config/rio/config.toml` already has a configured endpoint or deployment and the user runs `rio init` inside a Git repository without `.rio/profiles/default.yaml`
- **THEN** `rio init` displays the connected global gateway status and selects "Initialize this repository" as the default action instead of "Deploy to my Cloudflare account"

#### Scenario: Running rio init inside a repo that is already initialized
- **WHEN** `~/.config/rio/config.toml` has a configured gateway and `.rio/profiles/default.yaml` already exists
- **THEN** `rio init` reports both global and repository status and offers to edit repository profile models, edit global models/credentials, or manage/redeploy the gateway without overwriting `.rio/profiles/default.yaml` unless confirmed

#### Scenario: Running rio init on a fresh machine
- **WHEN** `~/.config/rio/config.toml` has no endpoint and no deployment
- **THEN** `rio init` opens the global onboarding mode chooser (deploy to Cloudflare, connect an existing endpoint, or local only)

### Requirement: Explicit initialization scope flags
`rio init` SHALL accept mutually exclusive `--repo` and `--global` flags. `--repo` SHALL run repository initialization only, fail with exit code 3 outside a Git repository, and NEVER trigger Cloudflare deployment or probe `cf`/`docker`. `--global` SHALL open global gateway setup directly regardless of repository state.

#### Scenario: Repository-only init skips infrastructure probes
- **WHEN** `rio init --repo` runs inside a Git repository
- **THEN** Rio does not invoke `cf` or `docker` and proceeds directly to repository profile setup

#### Scenario: Conflicting scope flags
- **WHEN** `rio init --repo --global` is run
- **THEN** the command exits with code 2 stating that `--repo` and `--global` are mutually exclusive

### Requirement: Repository setup after global onboarding
When a user finishes deploying or connecting a global gateway inside a Git repository that lacks `.rio/profiles/default.yaml`, `rio init` SHALL offer a direct one-step transition to initialize that repository's `.rio/profiles/default.yaml` using the configured models as defaults, without exiting the session.

#### Scenario: First-time deploy inside a repository
- **WHEN** a user completes Cloudflare deployment or connects an existing endpoint via `rio init` while inside a Git repository without `.rio/profiles/default.yaml`
- **THEN** the completion screen offers "Initialize this repository" alongside "Run your first review"

### Requirement: Primary resume action for interrupted deployments
When `config.toml` records a `deployment.pending` step from an interrupted deployment, `rio init` (in global mode or when no endpoint is active) SHALL present "Resume deployment at `<step>`" as the primary selectable action rather than a passive sidebar note.

#### Scenario: Resuming an interrupted deployment from rio init
- **WHEN** `deployment.pending` is recorded at step `secrets` and the user runs `rio init`
- **THEN** the first preselected action resumes deployment from `secrets`, and starting fresh requires an explicit secondary choice

### Requirement: Connecting an endpoint preserves deployment metadata
Connecting an existing endpoint via `rio init --endpoint <url>` (or through the Connect Existing TUI flow) SHALL update `[endpoint]` in `config.toml` without silently deleting an existing `[deployment]` section unless the user explicitly clears deployment state.

#### Scenario: Reconnecting an endpoint keeps prior deployment record
- **WHEN** `config.toml` contains both `[deployment]` and `[endpoint]` and the user runs `rio init --endpoint https://team.workers.dev --token-stdin`
- **THEN** `[endpoint].url` is updated to `https://team.workers.dev` and the existing `[deployment]` fields remain intact
