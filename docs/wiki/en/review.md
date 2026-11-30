# Your first local review

## Outcome

Review a small change, understand what Rio checked, and decide what to fix. A Cloudflare account or model key is not required for local checks.

## Prerequisites

[Install Rio](installation.md), open a Git working tree, and install your project's own dependencies and tools. Rio uses the tools installed by your project and does not install them for you:

- **TypeScript:** `tsc`, ESLint, Vitest or Jest
- **Python:** Pyright or mypy, Ruff, pytest, `coverage.py`
- **Rust:** Cargo, plus optional Clippy, `rustfmt`, and `cargo-llvm-cov`

## Steps

1. Make a small, intentional source edit in your project.
2. Run `rio doctor` and resolve any blocking readiness issues.
3. Run `rio review` for the [interactive TUI](tui.md), or `rio review --no-tui` for plain streaming output.
4. Read the check outcomes before interpreting findings. Fix a confirmed issue and rerun.

### Choose what to review

| Command | What it reviews |
| --- | --- |
| `rio review` | Working tree, staged changes, and untracked nonignored files against `HEAD` |
| `rio review --staged` | Staged index against `HEAD`; excludes unstaged edits |
| `rio review --base origin/main` | Committed `HEAD` against the merge base; excludes local edits |
| `rio review --pr 123` | A GitHub pull request through your [endpoint and installed App](github.md) |

### Export formats and profiles

- **JSON / scripts / agents:** `rio review --format json > report.json` (progress goes to `stderr`).
- **Markdown / SARIF:** `--format md` writes Markdown; `--format sarif` writes SARIF 2.1.0 for code scanning.
- **Profiles:** `--profile NAME_OR_PATH` selects a [profile](profiles.md).

![Select working-tree, staged or branch changes and check tool readiness.](../assets/review-00-start.png)

Choose your changes before running. Demo data · [Text transcript](../assets/review-00-start.txt).

## Expected results

- The output shows the selected source, profile, run identity, every check's outcome (passed, findings, failed, or skipped), and findings with evidence.
- Without an endpoint, model steps are explicitly marked **deferred** while local checks still run.
- A clean working tree prints `No changes to review.`
- Zero findings with skipped or failed checks does **not** prove the whole review passed.

## Troubleshooting

- **`dependency_mismatch`:** synchronize installed dependencies with the selected lockfile.
- **Missing tool:** install the project's pinned checker, linter, or coverage tool.
- **Offline mode (`--offline`):** stops Rio's own network requests (including online dependency auditing), but project tools and tests are **not** network-isolated. Use external isolation when needed.
- **Git repository limits:**
  - Conflicted indexes are refused for working-tree and staged selections.
  - Branch comparisons need enough merge-base history; deepen shallow clones first.
  - Hydrate missing partial-clone objects before running: Rio does not fetch them.
  - Bare repositories are refused; submodules remain gitlinks and LFS files remain pointers. Linked worktrees and sparse checkouts are supported with these limits.
- **Interrupts (`Ctrl-C` / `SIGTERM`):** the first interrupt preserves a partial report; the second kills remaining processes and exits `130`. On an endpoint review, the second interrupt waits up to 30 seconds for the endpoint to accept cancellation so no remote review keeps running. See [results and exit codes](results.md) before treating a nonzero exit as a crash.

## Next steps

[Read results](results.md), [adjust checks](profiles.md), or [enable hosted AI review](hosting.md).


## Screenshots

![A real offline review of a synthetic documentation change; model steps are deferred.](../assets/cli-review.png)

A real offline review of a synthetic documentation change; model steps are deferred. Demo data · actual Rio renderer · [Text transcript](../assets/cli-review.txt).

<!-- commands:start -->

<details>
<summary>All command options</summary>

## Command reference

### `rio review`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--staged` | Select only the index against HEAD; conflicts with --base. | `false` |
| `--base` | Compare committed HEAD against the merge base with this ref. | `—` |
| `--profile` | Select a named profile or explicit YAML path. | `—` |
| `--format` | Choose the output format; supported values are listed. | `terminal, json, md, sarif` |
| `--offline` | Disable Rio network calls; subprocesses are not network-isolated. | `false` |
| `--no-color` | Disable ANSI color. | `false` |
| `--ascii` | Use ASCII terminal glyphs (also RIO_ASCII=1). | `false` |
| `--no-tui` | Use streaming output or terminal prompts instead of the TUI. | `false` |
| `--show-pre-existing` | Include baseline/pre-existing findings in output. | `false` |
| `--show-remembered` | List remembered dismissals separately without changing exit policy. | `false` |
| `--pr` | GitHub pull request number; requires an endpoint and installed GitHub App. | `—` |
| `--deep` | Use the deep preset; conflicts with --preset. | `false` |
| `--preset` | Select review depth; requires an online endpoint. | `quick, standard, deep` |
| `--fork` | Mark this local hosted submission as fork-related; endpoint validates PR metadata. | `false` |
| `--nightly` | Mark a nightly evaluation run for council triggers. | `false` |
| `--publish` | Request publication according to hosted policy; remote side effects. | `false` |
| `--since-last` | Continue the current branch lineage at the endpoint. | `false` |
| `--reset-lineage` | Start a new branch lineage generation; requires --since-last. | `false` |
| `--help` | Show command syntax and supported options. | `—` |

</details>

<!-- commands:end -->
