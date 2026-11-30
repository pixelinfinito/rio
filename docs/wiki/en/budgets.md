# Tune depth, time and model usage

## Outcome

Choose review depth and cap time, token, and agent usage without treating an incomplete run as a clean one.

## Prerequisites

Presets require a configured online endpoint. Inspect the resolved profile (`rio profile show`) and current provider pricing before raising limits.

## Steps

### 1. Pick a review preset

| Command | Posture | Budget mode | Best for |
| --- | --- | --- | --- |
| `rio review --preset quick` | `critical-only` | `fast` | Fast sanity checks on small edits |
| `rio review --preset standard` | `balanced` | `fast` | Everyday branch and PR reviews |
| `rio review --preset deep` *(or `--deep`)* | `thorough` | `deep` | High-risk changes needing deeper review |

`--deep` is a shorthand for `--preset deep` and conflicts with `--preset`. Explicit evidence or cap values in your profile take precedence over preset defaults.

### 2. Bound time, tokens, and agents in a profile

```yaml
version: 1
name: bounded
extends: rio/base
budget:
  fast:
    wall_time: 5m
    tokens: 100000
    verify_tokens: 20000
    agents_max: 3
```

Save as a profile, run `rio profile validate PATH`, and inspect it with `rio profile show PATH`. This example changes limits; it does not add provider models.

Key budget fields (see the [module and schema reference](modules.md) for all fields):

- **`tokens`** — review-wide token ceiling across all agents and voters.
- **`verify_tokens`** — each voter's combined allowance across its two verification turns.
- **`wall_time`** — overall wall-clock backstop for the review.
- **`agents_max`** — maximum agents running in the review.
- **`budget.prepare`** — time a hosted pull request review may spend preparing before starting (`1m` to `60m`, default `15m`).
- **`budget.fast.qa` / `budget.deep.qa`** — nested limits for QA wall time, cell wall time, replay time, tokens, and evidence bytes.

## Expected results

- Reports expose token usage, cache reads/writes, price provenance, and incomplete work. Missing cost data does **not** mean zero cost.
- Budgets are upper ceilings, not expected spend. The schema has no `cost_usd` field: bound time, tokens, and agents, then inspect measured cost in reports.
- **`rio/openrouter` defaults:** allows `12,000,000` tokens and `40m` per review in both modes to accommodate large changes reviewed in up to eight parts (most reviews use far less, though the largest can run past half an hour). Because its verifier is a different model from its reviewer, one vote examines each risk (`verify.risk_voters: 1`); restore the full panel with `risk_voters: 3` in a child profile (required when one model does both).
- **`rio/qa` defaults:** `500,000` review tokens and `60,000` per voter in `fast` mode; `1,000,000` and `120,000` in `deep` mode. Screenshots consume vision tokens. Always check `rio profile show` for your installed version.

## Troubleshooting

- **Budget expired:** inspect which steps or cells were cancelled before raising limits.
- **Local QA pause:** pausing the local QA queue does not pause the budget clock.
- **Failed provider calls:** calls with unknown usage may retain token reservations.
- **Agent cache:** replayed agent hypotheses are still verified; disabling agent hypothesis caching does not disable all caches.
- **Council:** council members, rounds, and experiments run under separate council limits.

## Next steps

[Choose providers](providers.md), [adjust profiles](profiles.md), or [inspect council](council.md).
