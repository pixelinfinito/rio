# Adjust checks with profiles

## Outcome

Change review behavior deliberately and validate it before running tools or models.

## Prerequisites

A project and a desired policy. Repository policy belongs in `.rio/profiles/default.yaml`; personal defaults live under the user configuration directory's `profiles/`. Credentials and machine limits belong in [machine configuration](configuration.md).

## Steps

### Inspect built-in and local profiles

```sh
rio profile list
rio profile show rio/base
rio profile show strict --raw
rio profile validate
```

Default resolution searches `.rio/profiles/default.yaml` (repository), then personal `profiles/default.yaml`, and finally `rio/base`. Named profiles (`rio review --profile strict`) search the repository, personal config directory, and built-ins; explicit file paths also work.

| Built-in profile | Purpose |
| --- | --- |
| `rio/base` | Local deterministic checks and impact graph; no model routes; `publish: never` |
| `rio/openrouter` | Hosted AI review with OpenRouter defaults (Anthropic Opus 5.5 reviewer, OpenAI GPT-6.1 Sol verifier) |
| `rio/security` | Thorough security catalog (`asvs-5.0`) and council triggers enabled (extend with your `models` and `budget`) |
| `rio/critical` | Extends `rio/security` with higher council caps and fails on both `defect` and `security` categories |
| `rio/qa` | Enables the browser QA step (`rio/qa`) with QA token and wall-time budgets |

### Create or update a repository profile

```sh
rio profile init                                   # write .rio/profiles/default.yaml (interactive model picker)
rio profile init --default-model PROVIDER/MODEL --verifier-model PROVIDER/MODEL --no-tui
rio profile models --default-model PROVIDER/MODEL --verifier-model PROVIDER/MODEL
```

`rio profile init` writes a valid `version: 1` profile extending `rio/base` (or `--extends`) with your chosen `models.default` and `models.verifier`; it refuses to overwrite an existing file (exit `2`) unless you pass `--force`. `rio profile models` later updates only those two model routes, preserving `suppress`, `fail_on`, and everything else; add `--global` to update your personal default profile instead.

### Require essential tools

Save this as `.rio/profiles/default.yaml`:

```yaml
version: 1
name: strict
extends: rio/base
fail_on:
  required_checks: [typecheck, lint]
```

Validate it with `rio profile validate`. Missing required tools now fail policy rather than being optional skips.

### Disable coverage for a small local workflow

Mappings merge across `extends`, but **lists replace the inherited list**. This complete local pipeline intentionally keeps only `prepare`, `checks`, `graph`, and `report`:

```yaml
version: 1
name: local-quick
extends: rio/base
steps:
  - id: prepare
    uses: rio/prepare
    with: {exclude: ['generated/**']}
  - id: checks
    uses: rio/checks
    needs: [prepare]
    with: {coverage: false}
  - id: graph
    uses: rio/graph
    needs: [prepare]
  - id: report
    uses: rio/report
    needs: [checks, graph]
```

For a hosted profile, start from `rio profile show` on its parent and keep every model and verification step you want. Never paste only the modified `checks` step and assume the others remain.

## Expected results

`rio profile show` displays resolved inheritance and pinned module versions. `rio profile validate` exits `0` when valid and `2` with YAML paths on errors; it may warn that model steps will be deferred locally without rejecting a valid profile.

Key policy settings:

- **`fail_on.incomplete: false`** changes exit policy for incomplete runs without hiding incomplete status.
- **`suppress`** accepts path, rule, or exact-finding entries to exclude from policy.
- **`publish`** controls GitHub PR publication: `never`, `ask`, or `auto`.
- **`posture`** adjusts agent evidence, severity, and caps: `critical-only`, `balanced`, or `thorough`.
- **`max_defects`** (default `10` under `balanced`) caps only findings the verifier left `plausible`: a `static_proven` or `reproduced` finding is always shown, a `plausible` finding with no supporting completed vote is held back, and a multi-part review adds half the cap for each part after the first.
- **`rio/prepare` `exclude` vs. `omit`:** `exclude` keeps matching globs out of the reviewed diff while tools and checks can still read them; `omit` removes them from both trees before anything else so they are never uploaded, built, or counted toward the 1.5 GiB snapshot limit. Omit only files no check needs (for example `design/exports/**`), and keep vendored dependencies required by offline builds.

See [budgets](budgets.md) for resource limits and the [module and schema reference](modules.md) for every step option and key.

## Troubleshooting

- **Validation errors:** unknown modules, cycles in `extends` or `needs`, and unknown options fail validation with YAML paths.
- **Unexpected missing steps:** lists replace inherited lists, while empty maps retain parent values. Relative `extends` paths resolve from the declaring file. Always inspect `rio profile show` before running.
- **Suppressions:** suppressing a finding excludes it from policy; it does not fix the underlying code.

## Next steps

[Inspect module/schema fields](modules.md), [set model limits](budgets.md), or [use suppression proposals](suppressions.md).


## Screenshots

![Inspect the resolved base profile before overriding steps.](../assets/cli-profile.png)

Inspect the resolved base profile before overriding steps. Demo data · actual Rio renderer · [Text transcript](../assets/cli-profile.txt).

<!-- commands:start -->

<details>
<summary>All command options</summary>

## Command reference

### `rio profile`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--help` | Show command syntax and supported options. | `—` |
### `rio profile list`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--help` | Show command syntax and supported options. | `—` |
### `rio profile show`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `<reference>` | Profile name or YAML path to inspect. | `—` |
| `--raw` | Print authored profile without resolving inheritance. | `false` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio profile validate`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `<reference>` | Profile name or YAML path to validate; omit to validate the default profile. | `—` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio profile init`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--name` | Profile name to write under `.rio/profiles/<name>.yaml`. | `default` |
| `--output` | Explicit output path for the generated profile YAML file. | `—` |
| `--extends` | Base profile that the generated profile extends. | `rio/base` |
| `--default-model` | Default model route for the generated profile. | `—` |
| `--verifier-model` | Select the verifier model route. | `—` |
| `--posture` | Optional review posture (`balanced`, `critical-only`, or `thorough`). | `—` |
| `--force` | Overwrite the target profile file if it already exists. | `false` |
| `--no-tui` | Use terminal prompts instead of the interactive model picker TUI. | `false` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio profile models`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--global` | Update the personal default profile in the user configuration directory instead of the repository profile. | `false` |
| `--profile` | Select a named profile or explicit YAML path. | `—` |
| `--default-model` | Default model route for the generated profile. | `—` |
| `--verifier-model` | Select the verifier model route. | `—` |
| `--no-tui` | Use terminal prompts instead of the interactive model picker TUI. | `false` |
| `--help` | Show command syntax and supported options. | `—` |

</details>

<!-- commands:end -->
