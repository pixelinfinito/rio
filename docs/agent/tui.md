# Terminal interface

Review, QA and setup open the TUI when stdin/stdout are terminals, no explicit --format is given and CI is unset. Minimum size 80x24. UI strings remain English. --no-tui or RIO_TUI=0 selects streaming output.

## navigation
`?` help/view map; `:` command palette (`⏎ run` for screen actions, `⏎ copy` for CLI commands); Tab next pane; arrows or j/k move (h/j/k/l in matrix); Enter open/advance/search models; Esc peels one layer back (overlay → text edit blur → detail to list → previous screen, including returning from failed reviews, finished findings, and deploy failures); `/` search; q quit (offers to save unsaved reports with findings). Review begins with source/profile/preset selection (with `d` scrollable doctor details and `n` inline `.rio/profiles/default.yaml` creation when missing), then live progress and findings. Open a finding for hunk/evidence; export confirms before overwriting existing files. Model fields open a fuzzy-searchable provider model picker (`rio init`, `rio profile init`, `rio profile models`).
`F` finding history (`y`/`J` copy JSON), `S` suppression proposals, `P` PR publish preview (`e` inspect items). A security finding can open trace/council detail. Publishing and applying profile changes require explicit confirmation in the UI. When a global gateway is already configured, `rio init` inside a Git repository defaults to repository setup (`--repo` / `--global` override scope).

## qa
Journey selection leads to a live viewport/scheme matrix; Enter opens cell details/evidence. Local matrix `p` pauses new cells (budget clock continues); `c` cancels the focused cell. Hosted queues do not support these controls. In completed cell detail `r` reruns that cell, but exported report and exit code retain the original run. Below 120 columns, `v` switches detail/screenshot view.

## recovery
First Ctrl-C cancels tools and preserves partial report; second kills remaining tools and exits 130. SIGTERM closes the UI like quitting, stopping a running review first. `--ascii`/RIO_ASCII=1 addresses double-width box drawing; NO_COLOR removes color without removing state labels. Enlarge the terminal or use --no-tui if too small. Setup failures record a resumable step; retry in the UI or later with `rio deploy`.
