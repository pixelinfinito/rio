# Review pull requests with your team

**Automatic reviews:** once installed, the GitHub App reviews eligible PR opening and push events. **On demand from your terminal:** run `rio review --pr 123` to review a specific PR. Both use your endpoint and the repository's publication policy.

## Outcome

Run hosted PR reviews and publish findings to GitHub according to an explicit repository policy.

## Prerequisites

- A configured endpoint, model routes, and a suitable runner (fork PR execution requires a self-hosted runner).
- The GitHub App installed on the origin repository.
- Publication writes comments and check runs to GitHub.

## Steps

### 1. Register and install the GitHub App

1. Run `rio init --github-app` after or alongside deployment (pass `--github-org ORG` for organization ownership).
2. Complete GitHub's manifest registration and install the App on the intended repositories.
3. Run `rio doctor` to verify endpoint protocol compatibility and App installation.
4. Commit your default profile (`.rio/profiles/default.yaml`) to the default/base branch with model routes and `publish: ask`, `auto`, or `never`.
5. Test an on-demand PR review with `rio review --pr 123` (substituting an actual PR number). Under `ask`, inspect the preview and confirm—or pass `--publish` deliberately for automation.

### 2. Understand triggers, cancellation, and preparation

- **Merge-base policy:** Rio reads policy from the PR's merge base, so a PR under review cannot grant itself publication privileges. `rio/base` defaults to `publish: never` and defines no models.
- **Webhook superseding:** open and push events trigger automatic reviews. If a newer push arrives while an automatic (webhook) review of an older commit is still running, that older review is cancelled, publishes nothing more, and finishes its check run as neutral (`Review superseded by a newer push`). Reviews started manually via `rio review --pr` or `/rio review` are never cancelled this way.
- **PR comment commands:** authorized maintainers can comment `/rio review` to request a new round and reset the lineage, or `/rio dismiss ID REASON [note]` to dismiss a finding.
- **Preparation timeout:** preparing a PR (fetching commits, snapshot, and impact graph) allows `15m` by default before review starts. Larger repositories can raise this in the merge-base profile via `budget: { prepare: 30m }` (`1m` to `60m`).

## Expected results

### Publication modes

| `publish` value | Behavior |
| --- | --- |
| `auto` | Publishes eligible inline findings, a summary comment, and a neutral `rio/review` check run |
| `ask` | Posts the check run and waits for explicit publication confirmation |
| `never` | Posts no comments or check runs |

- Fork publication also requires maintainer escalation.
- Later rounds update existing identity-marked comments and resolve threads for fixed or dismissed findings.

### Permissions and gating

- The App requests contents read, pull request/check write, and metadata read (plus organization membership read where applicable).
- A tightly scoped contents-write token is created solely for each GraphQL thread resolve/unresolve mutation and immediately revoked. Tokens are never handed to the analysis container.
- App check runs are **neutral**—use [CI](ci.md) when you want policy-aware merge gating.

## Troubleshooting

- **Publication failures (exit `5`):** exit `5` means publication failed after an otherwise passing review. Inspect `report.publication` for reasons, counts, and URLs, and check existing comments before retrying.
- **Skipped checks on hosted snapshots:** hosted execution does not install project dependencies; absent dependencies cause skipped checks.
- **Secret and key rotation:** run `rio doctor --rotate` to rotate the webhook secret. Run `rio init --replace-private-key FILE.pem` to install a new App private key, and verify it works before removing the old key in GitHub.
- **Missing install or protocol mismatch:** installation warnings include an install URL; protocol mismatches require upgrading CLI and Worker together.

## Next steps

[Respond to findings](feedback.md), [manage suppressions](suppressions.md), or [integrate CI](ci.md).

## Screenshots


![Review what will be published before confirming.](../assets/team-p2-publish-preview.png)

Review what will be published before confirming. Demo data · actual Rio renderer · [Text transcript](../assets/team-p2-publish-preview.txt).
