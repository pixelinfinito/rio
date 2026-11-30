# Review security with evidence

## Outcome

Assess relevant security controls against a standard catalog and see clearly which catalog items were examined versus unassessed.

## Prerequisites

- Hosted AI setup for the security agent (local secret scanning runs separately without an endpoint).
- `rio/security` also enables council placeholders, which require explicit vendor opt-in to run.
- Selected code and evidence may be sent to the configured model providers.

## Steps

### 1. Inspect and run the security profile

```sh
rio profile show rio/security
rio review --profile rio/security
```

- The `rio/security` step is disabled in `rio/base`.
- The built-in `rio/security` profile uses `thorough` posture and the `asvs-5.0` catalog; the step also supports `owasp-top10-2025` (these are built-in catalog IDs, not arbitrary file paths).
- **Dual-model security review:** `rio/security` declares its agent with `models: [default, second]`. A child profile that defines both `default` and `second` (ideally from two different vendors) runs the security review under both models and verifies the combined findings once; without `second`, a single security review runs under `default`.
- When customizing `steps` in a child profile, keep every step and verification dependency you want (lists replace inherited lists).

### 2. Read the security report carefully

Review the security section's **assessed**, **unassessed**, and **not-applicable** catalog items. A trace explains source, intermediate steps, and sink—missing protection is not automatically a reproduced exploit. Severity and evidence level answer different questions.

## Expected results

- **Dedicated failure policy:** security has its own evidence and presentation pool. `with.fail_on` on the `rio/security` step defaults to `plausible`-or-stronger `new`/`worsened` security findings. Either the security step's policy or the general failure policy can fail a review before presentation caps. Plausible findings remain risks for human judgment; a scan is not certification.
- **Follow-up PR publication (`with.follow_up`, default `true`):** a pull request review does not wait for the security step. What the other steps raised is verified and published first, the summary says the security review is still running, and the `rio/review` check stays in progress. Once the security step ends, Rio verifies its findings, updates the same comments, and completes the check. Set `with.follow_up: false` to make the review wait for security before publishing. Reviews with QA always publish once, at the end.
- **Guidance and fork limits:** owner guidance (`REVIEW.md`, etc.) informs analysis alongside evidence, but cannot enable tools or bypass budgets/policies. Unassessed items record budget, evidence, or tool limits and must not be read as a passed security review. Fork PR security analysis is static-only.

## Troubleshooting

- **Security step did not run or failed:** check step enablement, model route (`default` / `second`), catalog ID (`asvs-5.0` or `owasp-top10-2025`), and `verify` dependencies.
- **Council warnings:** missing council vendors affect the council step separately from the security agent.
- **Pending acceptance gates:** pending evaluation/acceptance gates remain open even when implementation tests pass; never substitute unassessed controls with claims of coverage.

## Next steps

[Understand council](council.md), [adjust policy](profiles.md), or [inspect results](results.md).

## Screenshots

![Read the trace and council evidence together.](../assets/team-p1-security-council.png)

Read the trace and council evidence together. Demo data · actual Rio renderer · [Text transcript](../assets/team-p1-security-council.txt).
