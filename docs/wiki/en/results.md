# Understand findings and reports

## Outcome

Separate proven problems, hypotheses, and incomplete work, and export reports in a format another tool can consume.

## Prerequisites

A completed or partial review result. Treat report and cache files like source code: they can contain code snippets and sensitive project information.

## Steps

### 1. Read a review in order

1. **Selected source and profile:** confirm which diff and policy ran.
2. **Overall status and checks:** verify whether any check failed, was skipped, or was deferred.
3. **Findings and evidence:** read severity and evidence level together before acting.
4. **Policy and exit code:** check why the review passed or failed.

### 2. Separate severity from evidence level

A finding's **severity** describes impact, while its **evidence level** describes how strongly it is backed:

| Evidence level | Meaning |
| --- | --- |
| `reproduced` | Backed by execution evidence |
| `static_proven` | Backed by static or compiler proof |
| `plausible` | Hypothesis requiring human judgment |
| `refuted` | Disproved during verification |

Categories (`defect`, `security`, `risk`, `ux`) and states (`new`, `worsened`, `pre-existing`, `fixed`, `unclassified`) further classify each finding.

### 3. Export or reveal hidden findings

```sh
rio review --format json > report.json
rio review --format md > report.md
rio review --format sarif > rio.sarif
```

- `--show-pre-existing` displays baseline findings already present before your change.
- `--show-remembered` lists remembered dismissals separately without changing failure policy.

## Expected results

### Output formats

- **JSON (`--format json`):** emits one `rio-report-v1` document with status `complete`, `incomplete`, `partial`, `no_changes`, or `error`; progress logs go to `stderr`. Configuration and repository errors after argument parsing also emit JSON (parser errors and a second interrupt are exceptions).
- **Markdown (`--format md`):** emits a human-readable report; emits no report on exit `2` or `3`.
- **SARIF (`--format sarif`):** emits SARIF 2.1.0; includes an invocation error and no results on exit `2` or `3`.

### Exit codes

| Review exit | Meaning |
| --- | --- |
| `0` | No policy failure; optional checks may still be skipped |
| `1` | A finding matches the general or security failure policy |
| `2` | Usage, configuration, or profile error |
| `3` | Repository, internal, or persistence failure |
| `4` | Incomplete or cancelled work, or a required check skipped under policy |
| `5` | PR publication failed after an otherwise passing review |
| `130` | Second interrupt (`Ctrl-C` / `SIGTERM`); no final document |

- A policy-failing finding takes precedence over exit `4`.
- The default general policy fails on `new` or `worsened` defects at `static_proven` or stronger. Security has its own step policy.
- Review IDs identify inputs; unique run IDs identify attempts. Saved runs live under `<cache>/<review-id>/runs/<run-id>/`.

## Troubleshooting

- **Zero findings with skipped or failed checks:** this means incomplete information, not a clean pass. Read each skip reason and run [`rio doctor`](doctor.md).
- **Controlling exit behavior:** `fail_on.incomplete: false` changes exit policy without making an incomplete run complete. Use `fail_on.required_checks` to fail when essential tools cannot run.

## Next steps

[Change policy](profiles.md), [use reports in CI](ci.md), or [respond to findings](feedback.md).
