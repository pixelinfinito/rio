# Choose model providers and routes

## Outcome

Configure a supported model provider, your own compatible API, or an AI Gateway route for hosted reviews.

## Prerequisites

- An online configured endpoint and valid provider credentials.
- Selected code snippets and evidence may be sent to the configured providers.
- Gateway authentication and upstream provider API keys are configured separately.

## Steps

### Built-in and standard provider routes

Inspect the built-in OpenRouter profile to see how model aliases are wired:

```sh
rio profile show rio/openrouter
```

- `rio/base` defines **no model routes**—deploying an endpoint alone does not add models to `rio/base`.
- `rio/openrouter` reviews with `openrouter/anthropic/claude-opus-5.5` (Anthropic Opus 5.5), verifies with `openrouter/openai/gpt-6.1-sol` (OpenAI GPT-6.1 Sol), and splits changes larger than one prompt into up to eight parts.
- After supplying `OPENROUTER_API_KEY` during setup, run:

```sh
rio review --profile rio/openrouter --preset standard
```

To use direct **Anthropic** (`anthropic/…`) or **OpenAI** (`openai/…`) routes—or different OpenRouter models—choose them with [`rio init`](hosting.md), `rio profile init`, or `rio profile models` (which pick routes through a searchable model picker), or override `models.default` and `models.verifier` in a child profile:

```yaml
version: 1
name: custom-models
extends: rio/openrouter
models:
  default: anthropic/claude-sonnet-5.5
  verifier: openai/gpt-6.1-sol
```

Validate any custom profile with `rio profile validate` before running a review.

### Custom OpenAI- or Anthropic-compatible endpoints

Register your own endpoint during `rio init`:

```sh
rio init --custom-provider my-api:openai:https://api.example.invalid/v1 --default-model custom-my-api/MODEL
```

Replace the example URL and model with your actual service:

- **Protocol:** `openai` or `anthropic`.
- **API key:** supply privately as `AI_GATEWAY_PROVIDER_KEY_<SLUG>`—uppercase the slug and replace hyphens with underscores (for `my-api`, use `AI_GATEWAY_PROVIDER_KEY_MY_API`).
- **Profile route:** reference models as `custom-my-api/MODEL`.
- **Separate verifier:** pass `--verifier-model` to set a distinct verification route. When a single voter decides a hypothesis (`voters: 1` or `risk_voters: 1`), the verifier must resolve to a different model than the reviewing model.

### AI Gateway `compat/` and `dynamic/` routes

AI Gateway unified `compat/…` routes and configured `dynamic/ROUTE` routes are also supported. Custom-provider metadata, optional model prices, and dynamic routes live under `[deployment]` in user `config.toml`, while API keys stay in secret storage. See the [Cloudflare gateway examples](../../cloudflare.md#custom-endpoints-through-ai-gateway) for protocol-specific fields.

### Fallback models

When a model call fails (a 4xx route or account error, a long rate limit, a 5xx or a timeout), an agent or verifier can switch to a fallback model once instead of losing its work:

| Role | Profile setting (alias from `models`) | Deployment-wide Worker variable |
| --- | --- | --- |
| Correctness and contracts agents | `with.fallback_model` on `rio/agents` | `AGENTS_FALLBACK_MODEL` |
| Security agent | `with.fallback_model` on `rio/security` | `SECURITY_FALLBACK_MODEL` |
| Verifier | `verify.fallback_model` | `VERIFIER_FALLBACK_MODEL` |

The profile setting wins over the Worker variable, which may name an alias or a model route such as `compat/deepseek/deepseek-flash`. Each agent, and each part of a correctness review, starts again on the fallback model in a conversation of its own; an exhausted budget never switches. The report lists switches in `agent_audit.agent_fallbacks`, `agent_audit.security_fallback` and `agent_audit.verifier_fallback`, with a footer note. A verifier vote whose primary call failed without switching the whole review retries alone on the fallback; `agent_audit.verifier_vote_fallbacks` counts those votes (attempted, completed and failed, with up to three distinct reasons and errors), also with a footer note. Pick a fallback on another provider or account than the primary: one that shares its rate limit fails with it. A fallback that is also the verifier's model makes the verifier check that model's own findings.

## Expected results

- `rio profile show` displays the resolved model aliases and routes.
- Reports include usage and price provenance for each provider call.
- Missing routes or failed authentication appear explicitly as failed or deferred work—never as a completed verification.

## Troubleshooting

- **Route or protocol errors:** verify slug normalization, wire protocol (`openai` vs. `anthropic`), base URL, and model name. An OpenAI-compatible URL is not automatically Anthropic-compatible. Never put credentials in a URL.
- **Rotated provider keys:** update the private environment or secret store, then run `rio deploy` to push the updated Worker secrets.
- **Prompt caching vs. gateway caching:** provider prompt caching is separate from gateway response caching. Deployment keeps AI Gateway response caching and prompt logging disabled. `[deployment.prompt]` controls supported provider cache hints and stable prompt layout; reports distinguish cache reads/writes and unavailable pricing. See [limits and accounting](budgets.md) for interpretation.

## Next steps

[Bound model work](budgets.md), then [review a small change](review.md).
