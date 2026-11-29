# Spec Delta

## ADDED Requirements

### Requirement: Actionable missing default profile detection in CLI
When `rio review` runs online and either `--profile default` is missing or implicit fallback to `rio/base` has empty `models`, Rio SHALL explain that no `default.yaml` with configured models was found. In non-TUI interactive TTY mode, it SHALL offer to create `.rio/profiles/default.yaml` (or continue `--offline`); in non-interactive, CI, or `--format json` mode, it SHALL preserve exit code 2 and JSON schema while suggesting `rio profile init`, `rio init --repo`, or `--offline`.

#### Scenario: Explicit --profile default when missing in non-interactive CLI
- **WHEN** `rio review --no-tui --profile default` runs in a repository with no `.rio/profiles/default.yaml` and no personal `default.yaml` and stdin is not a terminal
- **THEN** the command exits 2 with a message explaining that `default.yaml` was not found and suggesting `rio profile init` or `rio init --repo`

#### Scenario: Interactive TTY offers to create missing default profile
- **WHEN** `rio review --no-tui --profile default` runs in an interactive terminal with no `default.yaml`
- **THEN** Rio prompts to create `.rio/profiles/default.yaml` before aborting

### Requirement: Inline missing or invalid profile recovery in TUI
When `rio review` opens the TUI in online mode without `.rio/profiles/default.yaml` (or when `rio/base` has no configured models), `StartScreen` SHALL show a visible callout with a one-key action to create `.rio/profiles/default.yaml` inline and immediately reload `StartScreen`. When `.rio/profiles/default.yaml` fails validation, the TUI SHALL display the YAML error and suggest `rio profile validate` or recreating with `rio profile init --force`.

#### Scenario: Online review falls back to rio/base with empty models in TUI
- **WHEN** `rio review` opens the TUI in a repository with a configured endpoint, no `.rio/profiles/default.yaml`, and no personal `default.yaml`
- **THEN** `StartScreen` displays a visible callout stating that `rio/base` has no configured models and offers a direct key to create `.rio/profiles/default.yaml`

#### Scenario: Creating default.yaml inline from review TUI
- **WHEN** the user activates the create-profile action from `StartScreen`, selects models, and saves `.rio/profiles/default.yaml`
- **THEN** `StartScreen` refreshes automatically with `default` selected as the active profile, updated command preview, and updated preflight summary without exiting `rio review`

#### Scenario: Invalid repository profile offers recovery in TUI
- **WHEN** `.rio/profiles/default.yaml` has a YAML or schema error and `rio review` runs interactively in a terminal
- **THEN** Rio reports the exact YAML path/line error and suggests validating with `rio profile validate` or recreating with `rio profile init --force` instead of abruptly dumping raw streaming output without context

### Requirement: Complete CLI help documentation
`rio --help` and every top-level subcommand's `--help` (`review`, `init`, `deploy`, `profile`, `doctor`, `qa`, `feedback`, `suppressions`, `docs`) SHALL include concise non-empty descriptions for every subcommand and user-facing flag.

#### Scenario: Top-level help lists descriptions for all commands
- **WHEN** `rio --help` is executed
- **THEN** every listed subcommand has a non-empty summary description
