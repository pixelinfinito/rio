# Respond to findings and follow history

## Outcome

Explain what happened to a finding and avoid repeatedly reviewing the same issue without losing evidence of regressions.

## Prerequisites

Online endpoint, API token and a repository. Branch lineages require a checked-out branch, not detached HEAD. Feedback changes endpoint state; it does not change profile rules or automatically suppress code.

## Steps

```sh
rio review --since-last
rio findings --status dismissed --format json
rio feedback 8c1e4a9b --dismiss intentional --note "documented behavior"
```

Replace `8c1e4a9b` with a real displayed finding ID (at least eight characters uniquely identifying one finding). The actor comes from `git config user.email` when set.

### Choose a dismissal reason

| Reason | When to use | Remembered on unchanged code? |
| --- | --- | --- |
| `fixed` | After repairing the problem | No — if it returns, it is flagged as a regression |
| `wrong` | When the diagnosis is incorrect | No — a recurrence references your earlier answer |
| `intentional` | Documented/expected behavior (explain in `--note`) | Yes, while the enclosing symbol is unchanged |
| `irrelevant` | Finding does not apply here | Yes, while the enclosing symbol is unchanged |
| `style` | Stylistic preference | Yes, while the enclosing symbol is unchanged |

### Follow branch lineages

- `--since-last` continues the branch's endpoint-owned review lineage.
- `--reset-lineage` (requires `--since-last`) deliberately starts a new lineage generation.
- Losing the local lineage cache does not reset rounds; the normalized origin URL and branch name identify the lineage, so rebases preserve it.
- After the round cap, unresolved issues are summarized for reconsideration while the report and failure policy still include them.

## Expected results

- Remembered dismissals (`intentional`, `irrelevant`, `style`) stay quiet while the enclosing symbol is unchanged; pass `--show-remembered` to list them without changing exit policy.
- `rio findings` filters by status (`open`, `fixed`, `dismissed`), `--rule`, or `--since` (RFC3339 timestamp). Press `F` in the TUI to open finding history.
- `rio feedback` exits `0` when recorded, `2` for invalid inputs or missing endpoint/token, and `3` for rejected, missing, or ambiguous IDs (ambiguity lists candidate identities).

## Troubleshooting

- **Short or ambiguous finding ID:** provide a longer prefix (at least 8 characters) until it uniquely matches one finding.
- **Endpoint errors:** resolve connectivity or credentials rather than altering local review policy.
- **GitHub PR comments:** `/rio dismiss ID REASON [note]` requires authorized collaborator/maintainer permissions and a finding belonging to that PR's lineage.

## Next steps

[Inspect suppression proposals](suppressions.md) when repeated irrelevant/style findings indicate a policy adjustment.


## Screenshots

![Inspect prior responses and finding lifecycle.](../assets/team-p3-finding-history.png)

Inspect prior responses and finding lifecycle. Demo data · actual Rio renderer · [Text transcript](../assets/team-p3-finding-history.txt).

<!-- commands:start -->

<details>
<summary>All command options</summary>

## Command reference

### `rio feedback`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `<id>` | Unambiguous finding ID prefix, at least 8 characters. | `—` |
| `--dismiss` | Record fixed, wrong, intentional, irrelevant or style feedback. | `—` |
| `--note` | Explanation to attach to finding feedback. | `—` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio findings`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--status` | Filter lifecycle status using the listed accepted values. | `open, fixed, dismissed` |
| `--rule` | Filter findings by rule ID. | `—` |
| `--since` | Filter updates at or after this RFC3339 timestamp. | `—` |
| `--format` | Choose the output format; supported values are listed. | `terminal, json` |
| `--help` | Show command syntax and supported options. | `—` |

</details>

<!-- commands:end -->
