# Spec Delta

## ADDED Requirements

### Requirement: Initialize a repository profile
`rio profile init` SHALL create `.rio/profiles/default.yaml` (or another name/path via `--name` / `--output`) with valid `version: 1` YAML extending `rio/base` (or `--extends`) and chosen `models.default` and `models.verifier`. Interactively it SHALL pre-fill personal defaults and offer the model picker; non-interactively it SHALL accept `--default-model`, `--verifier-model`, `--posture`, and `--force`, exiting 2 rather than overwriting without `--force`.

#### Scenario: Interactive profile initialization in a new repository
- **WHEN** `rio profile init` runs in a Git repository without `.rio/profiles/default.yaml`
- **THEN** `.rio/profiles/default.yaml` is written with `version: 1`, `extends: rio/base`, and the selected `models.default` and `models.verifier`, and `rio profile validate` exits 0 on the generated file

#### Scenario: Non-interactive profile initialization
- **WHEN** `rio profile init --default-model openrouter/anthropic/claude-sonnet-4 --verifier-model openrouter/openai/gpt-4.1 --no-tui` runs in a Git repository without `.rio/profiles/default.yaml`
- **THEN** `.rio/profiles/default.yaml` is created with those models without prompting and exits 0

#### Scenario: Refusing silent overwrite
- **WHEN** `.rio/profiles/default.yaml` already exists and `rio profile init` runs without `--force`
- **THEN** the existing file is unchanged and the command exits 2 stating the file already exists and suggesting `--force`

### Requirement: Update configured profile models
`rio profile models` SHALL inspect and update `models.default` and `models.verifier` in `.rio/profiles/default.yaml` (or `~/.config/rio/profiles/default.yaml` with `--global` or outside a repository) without modifying unrelated profile keys. Interactively it SHALL open the searchable model picker; non-interactively it SHALL accept `--default-model` and `--verifier-model` and validate the resulting YAML before saving.

#### Scenario: Updating models preserves existing suppressions and policy
- **WHEN** `.rio/profiles/default.yaml` contains custom `suppress` entries and `fail_on` rules, and `rio profile models --default-model openai/gpt-4.1 --verifier-model anthropic/claude-sonnet-4` runs
- **THEN** only `models.default` and `models.verifier` are updated, all existing `suppress` and `fail_on` entries are preserved, and the updated profile validates cleanly
