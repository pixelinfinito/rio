# terminal-ui Specification

## Purpose

Ensure Rio's interactive terminal UI (`rio-tui`) provides predictable, reversible back-navigation across every flow, responsive non-blocking startup, searchable model selection, visible action feedback, usable `80×24` form layouts, full single-line text editing, and accurate keybindings and affordances.

## Requirements

### Requirement: Universal Esc layer-peel contract
Every interactive screen SHALL honor `Esc` by peeling exactly one layer back: first closing an active overlay (help, palette, quit dialog, doctor modal, model picker, or confirmation modal); next exiting active text-editing focus without discarding text; next returning focus from a detail pane to its list pane; and finally popping the current screen back to the previous screen with prior state preserved.

#### Scenario: Findings detail and list back navigation
- **WHEN** the user opens a finding detail pane on `FindingsScreen` with `Enter`, presses `Esc` once, then presses `Esc` a second time
- **THEN** the first `Esc` returns focus from the detail pane to the findings list, and the second `Esc` returns to `StartScreen`

### Requirement: Reversible navigation stack across init, review, and QA
`StartScreen → LiveScreen` and `LiveScreen → FindingsScreen` SHALL keep `StartScreen` on the navigation stack rather than destroying it. On `LiveScreen`, `Esc` SHALL return to `StartScreen` after failure or cancellation (with `r` to retry) and prompt/guide cancellation while running. Deploy `Failed` (`I4`) SHALL pop back to `Configure` on `Esc`. `PublishScreen` (`P2`) SHALL cleanly restore/back out from browsing, and `MatrixScreen` (`Q2`) SHALL warn before leaving an active QA run.

#### Scenario: Failed review returns to start screen
- **WHEN** a review started from `StartScreen` fails on `LiveScreen` (for example due to a missing token or unreachable endpoint) and the user presses `Esc`
- **THEN** the UI returns to `StartScreen` with the user's previous selection, profile, preset, and options preserved

#### Scenario: Deploy failure returns to configure screen
- **WHEN** a deployment fails on `Failed` (`I4`) and the user presses `Esc`
- **THEN** the UI pops back to `Configure` (`I2`) with all previously entered choices preserved

### Requirement: Breadcrumbs and truthful back hints
When the navigation stack has depth greater than 1, the top header chrome SHALL display a compact breadcrumb trail (e.g. `Setup › Deploy › Configure`, `Review › Findings › Export`) and the bottom key bar SHALL include `esc back`.

#### Scenario: Sub-screen chrome shows breadcrumb and back key
- **WHEN** the user navigates from `StartScreen` to `FindingsScreen` and then opens `ExportScreen`
- **THEN** the header shows the breadcrumb path and the key bar lists `esc back`

### Requirement: Searchable model picker modal
Activating any TUI model field (`Configure` reviewer/verifier, repository profile init, or `rio profile models`) SHALL open a fuzzy-searchable model picker overlay backed by the provider model catalog. Typing SHALL filter models live; `↑`/`↓` SHALL navigate; `Enter` SHALL pick the highlighted model or accept a custom typed ID; `Esc` SHALL cancel unchanged. Selecting a verifier identical to the reviewer SHALL display an inline warning about single-voter presets.

#### Scenario: Filtering and selecting a model in the picker
- **WHEN** the user activates the reviewer model field in `Configure`, types `sonnet`, and presses `Enter`
- **THEN** matching models are filtered live, the selected normalized model ID populates the reviewer field, and the picker closes

#### Scenario: Cancelling the model picker
- **WHEN** the user opens the model picker, types a query, and presses `Esc`
- **THEN** the picker closes and the previous model value remains unchanged

### Requirement: Global action feedback toast bar
`App` SHALL render `session.notice` (success, warning, or error outcomes from actions such as copying a command or ID, saving choices, or toggling state) in a consistent single-line status/toast region visible on every screen, clearing automatically on subsequent navigation or timeout. No screen SHALL silently drop `session.notice`.

#### Scenario: Saving choices or copying command gives visible feedback
- **WHEN** the user presses `s` (save choices) on `Configure` or `c` (copy command) on `StartScreen`
- **THEN** a visible confirmation notice appears immediately on screen

### Requirement: Non-blocking asynchronous TUI startup
`rio init` and `rio review` SHALL enter the TUI alternate screen immediately (within 50ms of command dispatch) without blocking on external subprocesses or network calls (`docker info`, `cf auth`, Cloudflare API account listing, git multi-selection diffs, or `preflight` tool probes). Startup probes SHALL run asynchronously in the background while the UI displays non-blocking loading indicators and accepts safe navigation/quit keys without raw terminal echo corruption.

#### Scenario: Startup renders immediately while probes run
- **WHEN** `rio init` or `rio review` starts in a terminal where `cf` or `preflight` takes 2 seconds
- **THEN** the TUI frame renders immediately with loading indicators for pending checks and updates in place as each probe completes

### Requirement: Single-line text editing and safe form navigation
Every single-line TUI text input SHALL support `←`/`→`, `Home`/`End`/`Ctrl-A`/`Ctrl-E`, `Delete`, `Ctrl-U`/`Ctrl-W`, and paste newline trimming. On forms (`Configure`, `ConnectExisting`), `Enter` on an intermediate field SHALL advance focus (or open its picker) rather than triggering immediate submission; global shortcuts (`?`, `:`, `q`) SHALL work when not actively editing text; and `↑`/`↓` SHALL NOT mutate sibling radio groups while typing in a text field.

#### Scenario: Pressing Enter in Name field does not launch deployment
- **WHEN** the user edits the `NAME` field on `Configure` and presses `Enter`
- **THEN** focus advances to the next section instead of immediately launching Cloudflare deployment

### Requirement: Scrollable 80x24 forms and post-setup transitions
Multi-section forms (`Configure`) SHALL scroll vertically down to `80×24` so every section (`CREDENTIALS`, `WORKERS.DEV`, `ENDPOINT`) and the action bar remain reachable without clipping. `ConnectExisting` (`I6`) SHALL use TUI-accurate token labels (`paste token` vs `RIO_API_TOKEN`) and show a clear connected state with next actions; `Deployed` (`I5`) SHALL transition in-process into repo init or review `StartScreen` instead of exiting.

#### Scenario: Configure form at 80x24 keeps all sections reachable
- **WHEN** `Configure` (`I2`) is rendered at `80×24` and the user tabs through every section to `CREDENTIALS` and `ENDPOINT`
- **THEN** the form viewport scrolls so the focused section and bottom action bar remain visible with no clipped options

### Requirement: Accurate review start, live, and findings UX
`StartScreen` SHALL refresh `from <source>` and preflight warnings when cycling profiles, hide `preset` in `--offline` mode, open a scrollable Doctor modal on `d`, and omit non-interactive `▾` chevrons. `LiveScreen` SHALL deduplicate `secrets` checks and make failed errors expandable with `r retry`, `esc back`, and `q quit`. `FindingsScreen` SHALL show a clean summary for zero findings and skip `QuitDialog` on unmodified zero-finding exits; `QuitDialog` SHALL accept `j`/`k`.

#### Scenario: Clean zero-finding review quits without nagging
- **WHEN** an offline review finishes with 0 findings and the user opens `FindingsScreen` and presses `q`
- **THEN** `FindingsScreen` shows a clean summary stating zero findings were produced (not "nothing matches this filter") and pressing `q` exits cleanly without showing the unsaved-report dialog

### Requirement: Truthful export, palette, help, and Vim keybindings
`ExportScreen` SHALL confirm before overwriting an existing file and keep its `Tab` hint accurate. `Palette` SHALL label clipboard-only CLI entries `⏎ copy`. `Help` SHALL accurately list the 4 `rio qa` views. `HistoryScreen` (`P3`) SHALL preserve `j`/`k` navigation (rebinding copy JSON to `y`/`J`), `MatrixScreen` (`Q2`) SHALL preserve `h`/`j`/`k`/`l` cell navigation (rebinding follow log to `f`/`L`), and `PublishScreen` (`P2`) SHALL label `e` as `inspect items`.

#### Scenario: Export confirms before overwriting an existing file
- **WHEN** the user exports `report.md` from `ExportScreen` and `report.md` already exists on disk
- **THEN** `ExportScreen` asks for overwrite confirmation before writing, and declining leaves the existing file untouched

#### Scenario: History and Matrix preserve Vim navigation
- **WHEN** the user presses `j` on `HistoryScreen` or `l` on `MatrixScreen`
- **THEN** `HistoryScreen` moves selection down one row and `MatrixScreen` moves selection right one cell
