# Understand data, cache and offline behavior

## Outcome

Know where source code and evidence are stored or sent, and choose cache retention settings that fit your project.

## Prerequisites

Access to your machine configuration (`config.toml`) and clarity on whether you are running locally or against a hosted endpoint. Protect cache files with the same care as source code.

## Steps

### 1. Inspect and tune cache retention

Run `rio doctor --format json` to inspect the effective cache path, free space, and retention settings:

- **Defaults:** `.rio/cache`, `30d` max age, `5GiB` max size, raw tool output retained.
- **Customize:** set `cache.dir`, `max_age`, `max_size`, or `retain_raw_output` in user `config.toml`, or use the matching `RIO_CACHE_*` environment variables.

### 2. Understand what stays local vs. what leaves your machine

- **Local cache contents:** immutable snapshots, extracted trees, profiles, findings, graph slices, and redacted tool outputs. Each tool runs in its own disposable source copy so source-rewriting tools never mutate cached snapshots. Dependencies may be linked from the worktree's installation, and concurrent runs use locks with separate run directories.
- **Dependency auditing:** changed dependency auditing sends package names, versions, and ecosystems to OSV unless `--offline` is set.
- **Hosted AI reviews:** uploads selected base and head snapshots to your endpoint. Configured model routes and allowlisted council vendors receive bounded context and evidence. Source snapshots themselves may contain secrets even though raw tool output is redacted.

## Expected results

- **Permissions and size caps:** Unix cache directories and files use `0700`/`0600`; Windows inherits containing ACLs. Raw output streams retain bounded head and tail slices capped at `16 MiB` each.
- **Retention:** `retain_raw_output = false` stops saving new raw streams without deleting existing snapshots or records. Age, size, and reachability rules prune eligible entries while protecting active references.
- **Offline mode (`--offline`):** disables Rio's own network requests, but does **not** network-isolate project linters, plugins, or tests. To block all network traffic, use external isolation or disable subprocess checks explicitly. Hosted-only flags fail in offline mode instead of silently changing meaning.

## Troubleshooting

- **Full disk:** inspect the effective cache path and active runs in `rio doctor`, then adjust retention or remove unused caches deliberately. Uninstalling Rio does not search repositories for caches.
- **Missing local lineage cache:** missing local lineage copies are refetched from the endpoint rather than resetting review rounds.
- **Agent hypothesis cache:** cached hypotheses skip repeat model generation for identical context, while verification still runs. Setting `cache: false` on `rio/agents` disables only the agent hypothesis cache.

## Next steps

[Change machine settings](configuration.md), [manage QA evidence](qa-evidence.md), or [review locally](review.md).
