# Apply or decline suppression proposals

## Outcome

Turn repeated irrelevant/style feedback into an explicit, reviewable policy change.

## Prerequisites

Endpoint/API token and repository. Applying writes `.rio/profiles/default.yaml`; declining changes endpoint proposal state. Inspect the supporting evidence first.

## Steps

```sh
rio suppressions list --format json
rio suppressions apply PROPOSAL_ID
rio suppressions decline PROPOSAL_ID --note "keep reporting this rule"
```

Choose **apply** or **decline** for an actual proposal ID:

- **How proposals are generated:** by default, three matching dismissals within 90 days can generate a rule/directory suppression proposal. A proposal alone suppresses nothing until applied.
- **Listing:** `rio suppressions list` accepts `--status` values `proposed`, `applied`, or `declined`.
- **Applying safely:** `apply` prints the proposed entry and supporting evidence, then asks for confirmation (`y` proceeds; any other answer exits `1` without changes; `--yes` skips the prompt). If `.rio/profiles/default.yaml` does not exist yet, Rio creates one extending `rio/base`. Rio writes and validates a temporary sibling file before replacing the profile, so validation or write failures leave the original file byte-for-byte intact. Commit the updated profile with your code.

## Expected results

- Applied entries are added under `suppress` in `.rio/profiles/default.yaml`, and the endpoint marks the proposal `applied`.
- Declining prevents the same entry from being proposed again for 180 days.
- Press `S` in the TUI to inspect proposals; applying from the TUI also requires confirmation.

## Troubleshooting

- **Proposal ID vs. finding ID:** proposal IDs are separate from finding IDs; get them from `rio suppressions list`.
- **Exit codes:** usage, configuration, or validation failures generally exit `2`; endpoint, repository, or persistence failures exit `3`.
- **Partial remote failure:** if writing `.rio/profiles/default.yaml` succeeds locally but marking the proposal on the endpoint fails, inspect both before retrying—a remote error does not mean the local file is unchanged.
- **Policy vs. repair:** suppression is an explicit policy choice, not evidence that a defect was fixed.

## Next steps

[Validate the resulting profile](profiles.md) and [review finding history](feedback.md).


## Screenshots

![Inspect proposal evidence before changing the profile.](../assets/team-p4-suppression-proposals.png)

Inspect proposal evidence before changing the profile. Demo data · actual Rio renderer · [Text transcript](../assets/team-p4-suppression-proposals.txt).

<!-- commands:start -->

<details>
<summary>All command options</summary>

## Command reference

### `rio suppressions`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--help` | Show command syntax and supported options. | `—` |
### `rio suppressions list`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--status` | Filter lifecycle status using the listed accepted values. | `proposed, applied, declined` |
| `--format` | Choose the output format; supported values are listed. | `terminal, json` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio suppressions apply`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `<id>` | Suppression proposal ID to inspect and apply. | `—` |
| `--yes` | Apply a suppression proposal without the confirmation prompt. | `false` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio suppressions decline`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `<id>` | Suppression proposal ID to decline with an explanation. | `—` |
| `--note` | Explanation for declining this suppression proposal. | `—` |
| `--help` | Show command syntax and supported options. | `—` |

</details>

<!-- commands:end -->
