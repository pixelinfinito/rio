# Add AI review: connect or deploy

Host Rio’s backend in your own Cloudflare account, or connect to your team’s endpoint, to add AI reviewers and independent verification to CLI reviews. [Local checks](review.md) work without this setup.

## Outcome

Add model review and independent verification using infrastructure in your own account.

## Prerequisites

- **To connect to an existing endpoint:** the endpoint URL and API token.
- **To deploy your own endpoint:** Rio, Cloudflare's `cf` CLI with authentication (or `CLOUDFLARE_API_TOKEN`), eligible Cloudflare Workers, D1, R2, Queues, and Containers services, and a model provider API key.
- **Runner Docker requirements:** Cloudflare Sandbox deployment needs Docker running on the deploying machine to copy the paired image into your registry. Self-hosted deployment does not need Docker on the deploying machine, but the self-hosted runner host does.
- Provider and Cloudflare resources may incur charges in your accounts.

## Steps

### Connect to an endpoint your team already runs

Pass the API token through stdin from your secret manager—never put it in the URL or shell arguments:

```sh
rio init --endpoint https://YOUR-ENDPOINT --token-stdin
rio doctor
```

### Deploy your own endpoint

```sh
cf auth login
# Supply OPENROUTER_API_KEY (or another provider key) through your private environment.
rio init
rio review --profile rio/openrouter --preset standard
```

- `rio init` lets you pick account, resource prefix, runner, and model provider, then provisions the paired Worker, Workflows, D1, R2, Queue, AI Gateway, and optional Sandbox.
- The Worker bundle is embedded in Rio: no source checkout, `npm`, or Wrangler build is required. Use `--no-tui` for terminal prompts.
- Preview the deployment plan offline without making changes using `rio deploy --dry-run`.
- For a Docker runner you operate yourself, pass `rio init --runner self-hosted --account ACCOUNT_ID`.

### Try a smaller warm sandbox

Cloudflare charges for allocated container memory. To test 6 GiB with the same four CPUs, add `warm_sandbox_percent = 0` to the existing `[deployment]` section of your user `config.toml` and run `rio deploy`. This creates a separate application with no traffic. The account needs Cloudflare's Durable Object scheduling policy and image preparation.

Set `warm_sandbox_percent = 5` and redeploy to sample 5% of eligible new reviews. Each tree must fit within 30,000 paths and 448 MiB. Selected reviews can reuse extracted files while the container stays running. Searches, simple readers and short `python3 -c` inspections of JSON or TOML files can use the smaller container. On the smaller tier, each Python inspection can use up to 1.5 GiB of address space and cannot start child processes or threads. A build, script or other unfamiliar command moves the review to 12 GiB and can require another transfer. Compare memory charges, review duration and completeness before increasing traffic.

To stop new assignments, set the value back to zero and run `rio deploy` with a CLI that supports the v2 migration. Even at zero, deployment needs the digest-pinned runner image in the Cloudflare registry and a working image preparation service. If preparation fails, the previous percentage stays active. Keep both applications available until active reviews finish. See the [warm container guide](../../cloudflare.md#optional-smaller-warm-containers) for limits and monitoring.

### Choose reviewing and verifying models

During setup, Rio asks which models review and verify:

- In the interactive UI, set the `reviews` and `verifies` fields under your provider (`--no-tui` prompts for both). Each defaults to the provider's default route and accepts profile route syntax (`PROVIDER/MODEL`).
- For scripted setup, pass `--default-model` and `--verifier-model`.
- Setup writes these routes into the default profile it creates, and does not overwrite an existing profile without confirmation. Change routes later with `rio profile models` (it updates only `models.default` and `models.verifier`; add `--global` for your personal default profile).
- Inside a Git repository where a global gateway is already configured, `rio init` defaults to repository setup (`.rio/profiles/default.yaml`). Pass `--repo` to initialize only the repository (no `cf` or `docker` probing), or `--global` to open gateway setup directly.
- `rio/base` defines no models, so deploying an endpoint alone does not turn `rio/base` into an AI profile. See [providers](providers.md) for custom routes.

### Start a self-hosted runner

On a trusted Linux Docker host, check out the matching Rio source and supply `RIO_RUNNER_SECRET` (the endpoint's `RUNNER_SECRET`) through a private environment. The `local` tag below names the image you build from that checkout; it is not a release version:

```sh
docker build -f worker/Dockerfile -t rio-runner:local .
RIO_ENDPOINT_URL=https://rio.YOUR-SUBDOMAIN.workers.dev \
  cargo run --locked -p rio-runner -- serve --image rio-runner:local
```

Keep this polling process running under your service manager and keep runner, CLI, and Worker versions paired. See the [self-hosted runner reference](../../cloudflare.md#self-hosted-runner) for the exact launch contract. Do not mount the Docker socket, host workspace, or credentials into analysis containers; dedicate the Docker host to running untrusted project code.

## Expected results

- Deployment choices persist under `[deployment]` in user `config.toml`; account and resource IDs are never written into your project repository.
- Credentials use the OS keychain by default. On headless machines, pass `--credential-store file` to explicitly select private files.
- Use `--from CONFIG` to replay choices, and `rio deploy` to upgrade/reuse resources or resume failed steps.

## Troubleshooting

- **Cloudflare errors:** verify your `cf` profile/account and enabled Workers, D1, R2, Queues, and Containers services.
- **Docker errors during Sandbox setup:** check that Docker is running locally for image transfer; self-hosted runner setups do not require local Docker on the deploying machine.
- **Locked or unavailable keychain:** unlock the OS keychain or explicitly select `--credential-store file`.
- **Rotating provider keys:** update your private environment or `--secrets-file` (private JSON—never commit it), then re-run `rio deploy`.

## Next steps

[Set model limits](budgets.md), [configure providers](providers.md), or [connect GitHub](github.md).


## Screenshots

![Choose deployment or connection to an existing endpoint.](../assets/init-i1-choose-mode.png)

Choose deployment or connection to an existing endpoint. Demo data · actual Rio renderer · [Text transcript](../assets/init-i1-choose-mode.txt).

![Deployment exposes its current step and resource changes.](../assets/init-i3-deploying.png)

Deployment exposes its current step and resource changes. Demo data · actual Rio renderer · [Text transcript](../assets/init-i3-deploying.txt).

<!-- commands:start -->

<details>
<summary>All command options</summary>

## Command reference

### `rio init`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--endpoint` | Connect this endpoint instead of provisioning infrastructure. | `—` |
| `--token-stdin` | Read the endpoint token from standard input; requires --endpoint. | `false` |
| `--repo` | Initialize only this repository's `.rio/profiles/default.yaml` without touching global gateway config or probing `cf`/`docker`. | `false` |
| `--global` | Open global gateway setup directly regardless of repository state. | `false` |
| `--github-app` | Register the GitHub App after deployment. | `false` |
| `--github-org` | Own the registered App under this organization. | `—` |
| `--replace-private-key` | Read a downloaded GitHub App PEM and update its endpoint secret. | `—` |
| `--no-tui` | Use terminal setup prompts instead of the interactive setup screen. | `false` |
| `--from` | Replay deployment choices from a saved user config file. | `—` |
| `--account` | Cloudflare account ID for deployment. | `—` |
| `--name` | Cloudflare resource-name prefix for this deployment. | `—` |
| `--cf-profile` | Select the cf authentication profile. | `—` |
| `--runner` | Choose Cloudflare Sandbox or self-hosted execution. | `sandbox, self-hosted` |
| `--runner-image` | Use this paired runner image. | `—` |
| `--workers-subdomain` | Select the account workers.dev subdomain. | `—` |
| `--credential-store` | Choose OS keychain or explicitly selected private files. | `keychain, file` |
| `--secrets-file` | Read provider credentials from private JSON; do not commit it. | `—` |
| `--custom-provider` | Register SLUG:PROTOCOL:BASE_URL; keys are supplied privately. | `—` |
| `--default-model` | Default model route for the generated profile. | `—` |
| `--verifier-model` | Select the verifier model route. | `—` |
| `--dry-run` | Show deployment plan without credentials or account changes. | `false` |
| `--council-vendor` | Opt in a council vendor as VENDOR:FAMILY:ROUTE; repeatable. | `—` |
| `--no-council` | Skip optional council setup. | `false` |
| `--help` | Show command syntax and supported options. | `—` |
### `rio deploy`

| Argument | Meaning | Default / choices |
| --- | --- | --- |
| `--from` | Replay deployment choices from a saved user config file. | `—` |
| `--account` | Cloudflare account ID for deployment. | `—` |
| `--name` | Cloudflare resource-name prefix for this deployment. | `—` |
| `--cf-profile` | Select the cf authentication profile. | `—` |
| `--runner` | Choose Cloudflare Sandbox or self-hosted execution. | `sandbox, self-hosted` |
| `--runner-image` | Use this paired runner image. | `—` |
| `--workers-subdomain` | Select the account workers.dev subdomain. | `—` |
| `--credential-store` | Choose OS keychain or explicitly selected private files. | `keychain, file` |
| `--secrets-file` | Read provider credentials from private JSON; do not commit it. | `—` |
| `--custom-provider` | Register SLUG:PROTOCOL:BASE_URL; keys are supplied privately. | `—` |
| `--default-model` | Default model route for the generated profile. | `—` |
| `--verifier-model` | Select the verifier model route. | `—` |
| `--dry-run` | Show deployment plan without credentials or account changes. | `false` |
| `--council-vendor` | Opt in a council vendor as VENDOR:FAMILY:ROUTE; repeatable. | `—` |
| `--no-council` | Skip optional council setup. | `false` |
| `--help` | Show command syntax and supported options. | `—` |

</details>

<!-- commands:end -->
