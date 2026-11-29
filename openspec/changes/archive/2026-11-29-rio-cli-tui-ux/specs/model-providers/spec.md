# Spec Delta

## ADDED Requirements

### Requirement: Provider model catalog discovery
Rio SHALL discover searchable models across `openrouter` (via OpenRouter's public `/api/v1/models` without requiring a key), `openai`, `anthropic`, and configured `custom-*` OpenAI-compatible providers (via `/models` when credentials or base URL are available). Every entry SHALL normalize its identifier to Rio's route format (`openrouter/...`, `openai/...`, `anthropic/...`, `custom-<slug>/...`) and retain display name, context length, and pricing when available.

#### Scenario: OpenRouter catalog fetched without key
- **WHEN** a user opens the model picker for OpenRouter with network available and no cached catalog
- **THEN** Rio fetches the model list from OpenRouter and displays searchable normalized `openrouter/...` entries with context and pricing metadata

### Requirement: Model catalog caching and offline fallback
Fetched provider catalogs SHALL be cached under the Rio config cache directory with a 24-hour TTL and SHALL NEVER store API keys, tokens, or authentication headers. When offline, unauthenticated, or when an upstream `/models` request fails or times out, Rio SHALL fall back cleanly to a curated built-in model catalog while still allowing manual entry of any custom model ID.

#### Scenario: Offline or failed catalog fetch falls back to curated models
- **WHEN** a user opens the model picker while offline or when the provider `/models` request times out
- **THEN** Rio displays the curated built-in model list for that provider with a non-blocking status indicator noting offline/cached fallback and still allows entering a custom model ID manually

#### Scenario: Cached catalog never stores secrets
- **WHEN** Rio caches model lists fetched with an OpenAI, Anthropic, or custom provider API key
- **THEN** the cache file contains only model metadata and zero tokens, headers, or credentials

### Requirement: Interactive custom provider setup in TUI
`rio init` in TUI mode SHALL support configuring custom AI Gateway providers (`slug`, `protocol` of `openai` or `anthropic`, `base_url`, optional `prompt_cache = "breakpoints"` for `anthropic`, and API key with echo off), matching the validation rules and saved `config.toml` format of non-interactive `--custom-provider`.

#### Scenario: Custom provider configured through TUI
- **WHEN** a user selects Custom Provider in `rio init`'s TUI configuration screen and enters a valid slug, protocol, HTTPS base URL, and key
- **THEN** the dry-run plan and saved `config.toml` contain the custom provider definition and its key is stored only in the credential store, never in `config.toml`

### Requirement: Explicit model choices update personal default profile
When `rio init` or `rio deploy` runs with explicit reviewer/verifier model choices (from interactive input or `--default-model` / `--verifier-model`), Rio SHALL initialize the form defaults from the existing `~/.config/rio/profiles/default.yaml` when present and SHALL apply any changed model choices to `~/.config/rio/profiles/default.yaml` instead of silently ignoring them when the file already exists.

#### Scenario: Re-running init with new models updates personal default profile
- **WHEN** `~/.config/rio/profiles/default.yaml` already exists with `models.default: openai/gpt-4.1-mini` and the user changes the reviewer model in `rio init` to `openai/gpt-4.1`
- **THEN** `~/.config/rio/profiles/default.yaml` is updated to `openai/gpt-4.1` while preserving other profile fields
