# Model providers

AI review needs an online configured endpoint, model routes in the chosen profile and provider credentials. Provider calls may send selected source/evidence outside the account and consume money. Secrets must use environment/keychain/private files.

## standard
`rio review --profile rio/openrouter --preset standard` selects the built-in OpenRouter profile after setup. `rio profile show rio/openrouter` reveals actual model aliases/routes: by default Anthropic Opus 5.5 reviews, OpenAI GPT-6.1 Sol verifies, and a change longer than one prompt is reviewed in up to eight parts. Choose direct anthropic/ or openai/ routes with `rio init`, `rio profile init` or `rio profile models`, or override models.default and models.verifier in a child profile. rio/base has no model routes; choosing it does not configure AI by itself. Gateway authentication and provider credentials are separate.

## custom
During init use `--custom-provider SLUG:PROTOCOL:BASE_URL`, where PROTOCOL is openai or anthropic. Supply `AI_GATEWAY_PROVIDER_KEY_<SLUG>` (normalized environment suffix) privately; inspect setup's instructions for the slug. Profiles reference custom-SLUG/MODEL. AI Gateway's unified compat/ routes and dynamic/ROUTE are supported when registered/configured. Never embed credentials in BASE_URL.
Deployment configuration stores custom provider metadata, optional model prices and dynamic routes, not provider keys. Provider/model routing errors must be fixed in deployment/profile configuration, then validated and redeployed as needed. A route marked unavailable must not be treated as successful verification.

## fallback
A failed model call (4xx route/account error, long rate limit, 5xx, timeout) switches the agent or verifier to a fallback once. rio/agents (correctness, contracts): `with.fallback_model` alias, else Worker var AGENTS_FALLBACK_MODEL. rio/security: `with.fallback_model`, else SECURITY_FALLBACK_MODEL. Verifier: `verify.fallback_model`, else VERIFIER_FALLBACK_MODEL. A Worker var may be an alias or a route such as compat/deepseek/deepseek-flash. Each agent and each correctness part restarts on the fallback in its own conversation; an exhausted budget never switches. Reports list switches in agent_audit.agent_fallbacks, agent_audit.security_fallback and agent_audit.verifier_fallback, plus a footer note. A verifier vote whose primary call failed without switching the review retries alone on the fallback; agent_audit.verifier_vote_fallbacks counts those votes (attempted, completed, failed, with reasons and errors). Choose a fallback on another provider or account; one sharing the primary's rate limit fails with it. A fallback that is also the verifier's model makes the verifier check that model's own findings.

## caching
Provider prompt caching differs from gateway response caching. Deployment [deployment.prompt] cache/layout switches control supported prompt-cache hints and stable prompt layout. AI Gateway response caching and prompt logging are disabled by deployment. Read usage provenance in the report: cache read/write tokens can differ from normal input tokens. See budgets for ceilings; cached hypotheses still receive verification.
