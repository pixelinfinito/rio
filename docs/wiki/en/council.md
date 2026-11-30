# Use the independent council

## Outcome

Request independent multi-vendor assessments for findings that remain uncertain after verification while keeping strict evidence standards.

## Prerequisites

- A hosted endpoint, explicit vendor opt-in, configured model routes/keys, and budget.
- Council sends the evidence pack to every allowed participating vendor.
- **Status note:** council is implemented, but its live A/B acceptance tasks remain pending; do not treat its presence as a demonstrated quality improvement.

## Steps

### 1. Inspect council-enabled profiles

Inspect `rio profile show rio/security` or `rio profile show rio/critical`. Council is enabled there and disabled in `rio/base`.

### 2. Opt in participating vendors

- Interactive `rio init` offers vendor selection; pass `--no-council` to skip it.
- For noninteractive setup, repeat `--council-vendor VENDOR:FAMILY:ROUTE` for each member—for example, `google:gemini:compat/google-ai-studio/MODEL` with an actual model name.
- **Double allowlist:** both the profile's `council.vendors_allowed` and the deployment's `COUNCIL_VENDORS` must allow a vendor before its evidence pack is built or sent.
- Members still left as placeholders are reported as unconfigured rather than silently used. Self-hosted council members require a runner advertising model capability.

## Expected results

- **Triggers and roles:** default triggers cover plausible high-severity findings, verifier disagreement, high risk, deep runs, and nightly runs. Five roles assess identical evidence independently with up to two rounds and two experiments (default minimum: three members).
- **Evidence rules:** an experiment that passes on base and fails on head can reproduce a finding; a demonstrated protection can refute it; unresolved cases stay `plausible`. Agreement counts and learned weights never promote an unsupported hypothesis.
- **Reports and audit:** reports show decision/tier, member roles, experiments, notes, partial or excluded states, and cost. Audit logs record vendors, model routes, and pack hashes without logging pack contents. Additional controls (`max_findings`, `timeout`, member overrides) are listed in the [module and schema reference](modules.md).

## Troubleshooting

- **Partial council:** unconfigured, excluded, or timed-out members stay visible—a partial council is not a unanimous decision.
- **Members skipped:** check both allowlists (`council.vendors_allowed` and `COUNCIL_VENDORS`), model-family diversity, remaining budget, and (for self-hosted members) runner model capability.
- **Quality claims:** consult the recorded A/B acceptance gate before making quality claims.

## Next steps

[Set resource limits](budgets.md) and [interpret evidence](results.md).
