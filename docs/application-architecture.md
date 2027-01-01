# Application module boundaries

The application is being migrated incrementally from a single owner of tool
state into independently owned tools. The remaining `app.rs` is still a
migration target; its size alone is not the completion criterion.

## Boundaries implemented

- `app/workspace_panels.rs` owns the dock tree, responsive layout mode and
  current single-panel selection. In split mode the viewer borrows the tree for
  a frame. Panel callbacks enqueue reveal and close requests, which are applied
  in order when the viewer returns the tree. This keeps navigation initiated
  inside a panel on the same tree as menu and keyboard commands. Changing the
  window width leaves the serialized splits and tab groups intact.
- `ui/workspace_bar.rs` renders a borrowed view of the open documents, source
  summary and active panels. It returns typed actions to the shell. The
  `egui_dock` viewer lives in `app/shell_ui/dock_area.rs`. The shell checks
  editor visibility before dispatching byte entry or editing shortcuts.
- `app/tool_commands/source_kind.rs` shares format detection between the
  document row and static analysis. Its one-entry cache tracks job owner,
  document instance and path so edits, reloads and Save As invalidate it.
  The cache holds no source handle or document bytes.

- `ui/hex_editor.rs` owns Hex rendering, bounded visible reads, row-width gears,
  scrollbar/pointer selection and the context menu. It borrows `DocumentTab`
  explicitly and emits shell commands, rather than depending on the whole app.
  Its surface ID includes the stable session ID. Structure analysis scheduling
  and command execution remain in the shell; document/view separation is still
  a later step. `ui/empty_workspace.rs` owns the centered welcome screen and
  emits open-file/process/device/recent requests. Button rows are measured and
  centered individually, including three-row narrow layouts. `ui/status_bar.rs`
  renders from an immutable tab and explicit preferences. It returns actions for
  address focus, byte order, conversion and insert mode. The shell checks resize
  capability before changing the edit mode.
- `ui/theme.rs` registers Inter for interface text, JetBrains Mono for
  technical values and Noto Sans SC as their shared per-glyph fallback.
  Measure text with the same family and weight used for painting. Switching
  a whole cell to another family can misalign the ASCII part of a path.
  See [font sources and licenses](../apps/freeorbit/assets/fonts/README.md).
- `ui/brand.rs` owns the menu and full-size SVG marks. It caches an alpha
  texture for each logical size at the active pixel density, then applies
  the theme color when painting. The shell updates the native window icon
  on theme changes. Windows Explorer uses a multi-size ICO generated from
  the same SVGs. Run `cargo run -p freeorbit --example windows_icon` after
  editing the artwork. The resource compiler embeds the checked-in ICO and
  Cargo package version. The icon test checks for drift between the files.
- `ui/controls/buttons.rs` provides stable icon targets for the three workbench
  rows. Use each workbench icon once per frame. Repeated controls in tools use
  scoped widget IDs. The menus, toolbar and palette share the shortcuts from
  `command_registry.rs`.
- Tool windows use `ui/controls/surfaces.rs::tool_heading` for title, icon
  and close handling. The owner retains visibility and cancellation policy.
  `ui/controls/text.rs::search_input` reserves space for a painted magnifier
  inside the native text edit. Width, input state and filtering stay local.

- `tools/write_back/model.rs` owns process/device plans, outcomes, write limits
  and submit-time authorization checks (originating owner, exact confirmation,
  acknowledgement, administrator requirement for disks, bounded/non-overlapping
  ranges and sector alignment). `review.rs` owns both modal plans and emits a
  commit request, without importing the shell or tabs. `execution.rs` owns the
  verified range loops and preserves the completed prefix on cancellation or
  failure. `audit.rs` owns append-only audit output with independently testable
  writers. Native pre-read/verification APIs are unchanged. Both write jobs use
  `PreserveSuccessfulResult`: cancelling after a real write must not discard
  the outcome required for audit and reconciliation. Plan preparation, job IDs
  and post-write document reconciliation remain shell responsibilities for now.

- `tools/process_picker.rs`, `tools/memory_map.rs` and `tools/raw_device.rs`
  own their window state, rendering and input requests. The picker emits refresh
  and attach intent; validated attach requests own PID/name/address values.
  The device dialog validates bounded, non-overflowing byte ranges without
  acquiring handles. The memory-map view consumes borrowed regions and emits
  refresh, snapshot and navigation requests. Its selection/module cache binds
  to session and source generation; filtering removes hidden selections.
  Document creation and controlled write-back remain in the shell. Native source
  opening and task lifecycles now live in `source_jobs.rs`. No write permissions
  are acquired by these view modules. This batch removes 1,062 lines from
  `app.rs` (9,532 to 8,470), including relocated layout regression tests.
- `tools/source_jobs.rs` owns four typed task slots: process enumeration,
  read-only process attachment, device opening and memory capture. Acquisition
  is independent of whichever editor tab happened to initiate it; captures must
  still match the original LIVE owner. Closing an acquisition dialog retires
  its request and consumes late events without opening a document or reporting
  an obsolete failure. Attachment and module enumeration run off the UI thread.
  `source_requests.rs` shares plain request values without UI dependencies and
  revalidates device ranges before queueing work. This prepares an internal
  service boundary; it does not implement an MCP server or expand permissions.
- `tools/byte_search.rs` owns ordinary byte/text search execution and task
  replacement. It scans immutable snapshots with the existing 10,000-result cap,
  discards cancelled or stale results and preserves active work if submission
  of its replacement fails. Search results still belong to document tabs; the
  shell installs results only after validating their original owner.

- `document_tab.rs` owns document construction, byte editing, selection and
  cursor navigation, bookmarks and source identity. Its editing/navigation
  tests live with the module. It does not import the application shell.
- `ui/hex_layout.rs` owns Hex geometry, row-width gears, adaptive row sizing and
  pointer-to-byte hit testing. The workbench theme can change paint colors.
  The byte and ASCII glyph centers, cursor, and column header use the same
  layout. Render tests exercise fixed row widths, fractional DPI and overflow.
- `tools/static_analysis.rs` separates editable view preferences from an
  encapsulated analysis cache. Report acceptance updates strings, metrics,
  revision and status together; scan cancellation retains the previous report.
  Consumers can read cached data but cannot mutate individual cache fields.
  Its `job.rs` owns submission, cancellation, active/retired job identity and
  typed report consumption. Queue failures retain existing work; superseded
  progress and terminal events cannot overwrite or stop replacement scans.
  Its `view.rs` renders all five pages from `StaticAnalysisView` and returns
  analysis/cancel/navigation actions without importing the application shell
  or document tabs. Scroll identities use stable session IDs.
- `ui/property_table.rs` owns property headers and rows for inspector values,
  digest results and static analysis. Short values align to the trailing edge.
  Long values such as a SHA-512 digest wrap inside the assigned column.
- `ui/controls/tree_grid.rs` resolves the column widths, offsets and alignment
  of a fixed-height table once per frame. The header and virtualized rows use
  the same layout and reserve the scrollbar gutter before measuring text.
  `AddressColumn` measures the monospace digit advance once per column and
  preserves low digits when space is tight. Keep full values for tooltips,
  copying and navigation. For wide tables, pair `fixed_table_header_scroll`
  with `virtual_table_body` using the same parent and ID.
- `tools/orf.rs` owns scan configuration, visibility, stable session binding,
  result identity, active/retired jobs and progress. Its `view.rs` renders from
  `OrfView` and emits scan/cancel/close/navigation actions without importing
  the shell or document tabs. Result navigation validates the bound session's
  revision and source generation, not the currently selected tab.
  Scans use `DocumentSnapshot` through the shared `JobManager`, with 64 KiB
  reads and a fixed result bound; the old UI-thread range copy and 64 MiB copy
  limit have been removed. `PreserveSuccessfulResult` is explicitly selected
  for ORF so marked partial scan results remain available after cancellation.
  The default cancellation policy still discards results for other tasks.
  The title stays outside the window scroll area. The results retain their
  own virtual list and the chart stacks below the results under 720 points.
- `tools/script.rs` owns script source, output, visibility, job identity and
  progress. It renders with a context and language, returns a `ScriptAction`,
  submits snapshot work through `JobManager`, and consumes typed job results.
  It does not import `app`, `DocumentTab` or `AppJobResult`.
- `tools/compare.rs` owns comparison reports, snapshot pairs, job identity,
  navigation and progress. File open/read, byte comparison, matrix sampling
  and matching-byte export execute through `JobManager`. Its `view.rs` emits
  export/cancel actions; no comparison module imports the application shell.
  File comparisons are independent of editor tabs. LIVE comparisons validate
  both the original snapshot and LIVE session's identity, revision and source
  generation before installing a report. Cancelled, stale or failed jobs keep
  the last complete report. The first Next action selects the first difference.
  Comparison navigation stores a byte offset. Both sides use the same
  `CompareColumns` layout, which takes the larger source length and the
  current monospace advance into account. Each side resolves the same first
  row from that offset after a resize, including for unequal source lengths.
  `export.rs` writes bounded chunks to a same-directory temporary file and
  replaces the destination only on success. Successful committed exports opt
  into preserving their completion event, even if cancellation arrives after
  the atomic replacement. Cancelled writes leave the destination intact.
  `sampling.rs` maps each matrix coordinate to a source offset both when
  sampling and on hover. Row-major ordering lets the painter merge adjacent
  matches and the tooltip look up a point without reading either file again.
  The Compare preset places comparison and document tabs in one leaf. Saved
  dock trees retain their existing split positions.
- `tools/numeric_search.rs` owns scan configuration, session binding, result
  ownership and lifecycle; `view.rs` renders controls and emits requests.
  Numeric scans use snapshots and bounded 64 KiB reads via `JobManager`, not a
  private thread/channel and a UI-thread copy of the complete range. The former
  64 MiB copy limit is removed; the 10,000-result limit remains. Navigation checks
  session, revision and source generation. Cancellation can retain explicitly
  marked partial results; stale and superseded work cannot replace the report.
- `tools/disassembly.rs` owns decode requests, debounce signatures, report
  identity and export. PE parsing and decoding run on workers. Refresh signatures
  use `JobOwner` rather than tab indices and also track source generation.
  Navigation resolves the report's original session. Export captures the report
  and its actual decoded architecture, writes through a temporary file on a
  worker, and does not depend on the currently selected architecture or tab.
  `view.rs` owns instruction table rendering and emits refresh/navigation/export.
- `tools/task.rs` supplies a typed, replaceable task slot shared by numeric and
  byte search, source acquisition, disassembly and hashing. It centralizes
  active/retired task IDs, progress, cancellation,
  stale-result rejection and queue-failure preservation. Tool-specific result
  installation and cancellation policy remain the responsibility of each tool.
- `tools/conversion.rs` owns bounded selection previews, conversion selection,
  dialog visibility and cached output; `codec.rs` owns conversions and their
  tests. Conversion text is recomputed only when input or interpretation changes.
- `tools/bookmarks.rs` owns filtering, offset-based selection, edit/import intents
  and validation. The view receives only a stable session ID, document length,
  cursor and mutable bookmarks, not `DocumentTab` or the shell. Switching sessions
  cancels pending edit/import intents. Editing resolves the original bookmark's
  identity rather than a stored vector index; import confirmation rechecks bounds.
  Its `model.rs` owns bookmark serialization and legacy JSON compatibility.
  File dialogs remain shell actions; bookmark exports replace files atomically.
  Bookmark file I/O is still synchronous, unlike the background binary scanners.
- `tools/hash.rs` owns algorithm selection, progress, cancellation and reports.
  Reports retain their actual algorithm, range and `JobOwner`; changing the
  selector cannot relabel an earlier result. Its view emits Calculate/Cancel
  actions and marks reports belonging to another or changed document. Core
  `digest_with_progress` streams all six algorithms and never publishes partial
  digests after cancellation through the task manager.
- `tools/byte_operations.rs` owns operand/manual-range inputs, validation and
  byte-operation controls. Both panel transforms and menu fills call the core's
  one-undo byte-operation API. These edits remain synchronous; moving preparation
  off the UI thread requires a separate validated edit-plan boundary, not sending
  a mutable editor document to a worker.
- `tools/inspector.rs` receives document metadata and review availability rather
  than owning the shell or native write capabilities. It emits raw-byte search
  or write-review intents; the shell still enforces the existing write workflows.
  `values.rs` owns UTF-8, scalar/time display helpers and selection statistics.
  Selection statistics use half-open lengths and a 4 MiB sample, cached against
  session/revision/source generation and selection range. The UI labels sampling
  when the full selection is larger than the sample.
- `ui/panels/search_results.rs` renders a borrowed result slice, preserves
  keyboard navigation and returns a selected result. Scroll IDs use sessions
  rather than vector indices; it no longer copies every result on every frame.
- `app.rs` resolves the event's session ID and validates its document revision
  and source generation before handing a document to the script tool. A missing
  or changed session yields no document and cannot receive edits. Successful
  application returns a cursor so the shell can update selection and structure.
  Static analysis uses the same validation boundary before receiving a cache;
  the shell does not downcast its report or mutate its individual result fields.
  Integration tests cover tab reordering and stale results after document edits.
  Cache freshness also includes source generation, not just edit revision.
  File reload starts a new session epoch and clears cached analysis so work on
  the previous Document cannot match a fresh Document's reset version counters.
- `command_registry.rs` owns command identity, labels, categories, shortcuts and
  search matching. `app/input_router.rs` maps keyboard events onto the same
  command identities (plus the few editor-local copy/cut/select actions), so
  menus, the toolbar, the command palette and future structured clients no
  longer need separate shortcut implementations. Execution remains in
  `app/commands.rs` during migration.
- `ui/navigation.rs` owns go-to/search/replace input state and both responsive
  toolbar layouts. It renders from explicit document capabilities and emits
  commands instead of calling the application shell. The narrow toolbar now
  consumes the same pending go-to focus request as the wide toolbar.
  `ui/replace_dialog.rs` edits that shared state and emits find/replace intent.
- `ui/command_palette.rs` owns palette visibility, query, keyboard selection,
  scrolling, command-row painting and viewport sizing. It receives a command
  availability snapshot and returns a selected command; it does not import the
  application shell.
- The core `JobManager` tracks the job kind and last valid fraction alongside
  each cancellation flag. Polling a terminal event removes that entry. A single
  job can expose numeric progress. Concurrent tasks may count different units,
  so the shell reports counts for them. `app/shell_ui/chrome.rs` maps the kind
  to a localized label. `ui/notifications.rs` receives a presentation snapshot,
  renders a floating card above the status bar when at least 860 × 385 logical
  points remain, and uses one bounded bottom row in smaller workspaces. Both
  support scrollable message details, copy, dismissal and cancellation.
  The screenshot scenario can show a sample percentage only during capture
  and only when no real job is active.
- `ui/app_menu.rs` renders all six application menus from an immutable
  capability snapshot and copyable preference values. It emits file/tool/admin,
  layout and preference actions; it cannot open native dialogs, mutate a
  document or acquire write privileges. `app/commands.rs` remains the single
  application-side executor for those actions and shared `AppCommand` values.
- `ui/document_tabs.rs` renders the overview, horizontally scrolling tab strip
  and context menu from borrowed tab summaries. Widget identity uses stable
  `SessionId` values rather than vector indices, so reorder/close operations do
  not transfer egui state to another document. It emits activate/close/path
  actions and does not mutate the tab collection.
- `app/editor_input.rs` translates egui events into paste, nibble, navigation
  and edit intents. The shell executor applies them to the active document.
  Text widgets now retain standard copy/cut/select-all/undo and paste behavior;
  those events no longer leak into the Hex document while a text field owns
  keyboard input.
- `tools/windows_integration.rs` owns Explorer registration state, association
  rows/column widths, the association view and debug-privilege confirmation
  visibility. Per-user association mutations and shell refresh are encapsulated
  there; enabling the process token privilege remains an explicit shell action
  after the view returns confirmation. Preview rows can be injected without
  touching live registry state.
- `ui/about_dialog.rs` owns the About window and its visibility. It uses the
  shared bounded dialog body/fixed footer primitives and has no shell access.
- `app/session_persistence.rs` owns settings/workspace dirty state, autosave
  enablement and the ten-second workspace throttle. Workspace serialization is
  built from borrowed tabs and dock state; process, device and snapshot sessions
  remain excluded. Workspace restoration now produces a validated result
  containing tabs, active index, optional dock tree and warnings; changed files,
  rejected recovery patches and dock trees without Documents are filtered before
  the shell applies the result. The shell supplies settings values and reports
  save errors.
- `app/document_lifecycle.rs` is the egui-free file-session boundary. It loads,
  reloads, refreshes and saves documents, maintains the bounded recent-file
  policy and resolves stable `SessionId` values after tab reordering. These
  operations are suitable for later script/MCP callers without simulating UI.
- `ui/explorer.rs` renders open/recent documents from borrowed summaries and
  emits session/path actions. `ui/session_dialogs.rs` owns close/reload prompt
  state and bounded modal views. Both use stable session identity rather than
  retaining vector indices while a prompt is open.
- `app/integrations.rs` owns the Android/ADB/Frida workbench as one cohesive
  state boundary. Its 34 fields are private; the shell opens a page, injects
  deterministic preview data, reads persisted Frida configuration and routes
  typed task completion through a small method surface. Integration job result
  types no longer share the controlled-write result enum in `app.rs`, and the
  owner rejects stale job IDs before changing workbench state.
- `tools/write_back/coordinator.rs` owns both controlled-write lifecycles:
  process/device plan construction, fresh-byte capture, authorization, audit
  gating, task submission, busy identity, review dialogs and completion
  reconciliation. Its typed job result is distinct from integration results;
  stale job IDs cannot clear a newer write, and the shell only displays the
  returned status.
- `app/background_jobs.rs` is the application-level result adapter. It polls the
  shared manager, delegates owned events to each tool and applies only explicit
  source/integration/write effects. One `resolve_owner` function validates
  session ID, revision and source generation for every document-bound result;
  tab order is irrelevant and edited/reloaded sessions reject stale work.
- `app/document_commands.rs` coordinates new/open/recent/reload/save/close and
  tab activation. It composes the egui-free lifecycle service with session
  dialogs and stable IDs, keeping native picker decisions and shell error
  presentation out of storage code. This is a controller boundary, not a second
  file-I/O implementation.
- `app/editor_commands.rs` owns address parsing/resolution, search navigation,
  clipboard rendering, import/export, paste/cut, context actions and replacement
  execution. The root no longer carries parsing helpers used only by editor
  commands.
- `app/shell_ui.rs` is the egui composition boundary. It renders the toolbar,
  dock adapters, panels, status/notifications and the `eframe::App` frame loop;
  it invokes controllers and owned tools but does not implement storage or task
  policies.
- `ui/i18n.rs` owns shared localization; the dock and script tool consume it
  directly rather than importing a localization helper from the application.

## Next migration boundaries

1. Move remaining search-result navigation and controlled-write plan preparation/job ownership to owned modules,
   keeping result validation at the session boundary. Extend the shared task
   slot to older tools where their result policies match; keep distinct policies
   explicit rather than forcing every task through one generic action enum.
2. Continue separating document sessions from transient editor interactions
   and use stable session/view IDs for tool requests. `DocumentTab` now holds a
   distinct `DocumentViewState` for cursor, selection, scroll, row width and
   insert mode, but the tab still combines document and view ownership and its
   remaining fields are crate-visible during migration.
3. Extract the remaining application lifecycle, structure/template coordination
   and older tool adapters from `app.rs`. Menu, tab, input, editor/document
   commands, shell UI, prompts, persistence/recovery, controlled writes, Android
   integration and background routing are now separate modules.
4. Reuse application operations for future structured clients; MCP transport
   must not depend on egui or simulate toolbar interactions.

When extracting a tool, move its state and tests with its behavior. UI modules
should emit operations and receive only the data needed to render. Merely
moving another `impl FreeOrBitApp` to a file does not establish that boundary.

## Comparison migration validation

The release `performance_baseline` example accepts
`FREEORBIT_BENCH_COMPARE_ONLY=1` and `FREEORBIT_BENCH_MIB=64` to measure the
copied-snapshot path against snapshot streaming. On this Windows development
machine, three consecutive runs on 2026-09-19 measured 72.2–78.0 ms for the
copied path and 57.0–60.8 ms for streaming. These use identical 64 MiB
in-memory inputs to force a complete scan; throughput counts paired offsets,
not the sum of both inputs. They do not measure disk or LIVE memory capture
throughput, end-to-end UI latency, or peak memory.

Regression coverage includes stale owners on either LIVE dependency, cancelled
and superseded jobs, export snapshot isolation and destination preservation,
non-divisible matrix sampling, first-difference navigation, and long unbroken
filenames inside narrow panels. Both release executables pass blank-start and
file-argument GUI smoke checks; these smoke checks are not a visual acceptance
review of every tool.

## Multi-tool migration validation (2026-09-20)

The numeric-search, disassembly, conversion and bookmark migration removes
705 lines from `app.rs` (11,222 to 10,517), moving state, behavior, views and
tests rather than adding more `impl FreeOrBitApp` files. The shell still owns
document resolution, native file dialogs and action routing. It is not yet fully
decomposed.

Validation: 169 application tests, 14 core numeric-search tests, full workspace
tests including the separately authorized Windows registry round-trip, strict
Clippy, formatting, release/dist builds, and both blank/argv GUI smoke paths.
Six Chinese release screenshots were inspected under
`artifacts/architecture-batch/`: numeric search, disassembly, conversion,
bookmark list, bookmark editing and bookmark import. This checks their rendered
layout, not every interactive workflow.

With `FREEORBIT_BENCH_NUMERIC_ONLY=1` and `FREEORBIT_BENCH_MIB=32`, three release
runs measured 386.4–389.1 ms for copied-range numeric search and 346.3–353.0 ms
for snapshot streaming on this development machine. Both paths scan the complete
deterministic in-memory input as u32 values without matches; this is not a disk,
process-memory or peak-memory benchmark. A separate synthetic 65 MiB source test
rejects reads larger than 64 KiB to verify that removing the old UI copy limit
does not introduce whole-source reads.

## Inspector/hash batch validation (2026-09-20)

Hashing, byte-operation controls, the inspector and the search-results view now
have independent owners, reducing `app.rs` by another 985 lines (10,517 to 9,532).
Tests cover digest algorithm/range ownership, stale reports, bounded narrow-panel
hash wrapping, one-step undo and invalid-range rejection for byte transforms,
half-open selection lengths and revision/source-generation cache invalidation.

The application suite now passes 176 tests (one explicit microbenchmark is
ignored by default). Workspace tests and strict all-target Clippy pass; the
Windows registry round-trip is validated separately with its required permission.

The manually invoked `selection_cache_baseline` test measures 20 evaluations of
a 4 MiB selection using a synthetic source. In a debug build on this machine,
repeated reads/statistics took 1.374 s and cached lookups took 25.6 microseconds.
This is a local cache microbenchmark, not a release throughput or whole-window
frame-rate measurement. It is ignored in the routine suite and run explicitly.

Chinese checksum, manual-range checksum, search-results and static-analysis
screenshots are stored in `artifacts/architecture-inspector/`; the latter two
also exercise the extracted inspector. Visual checks supplement, not replace,
the workspace tests and release startup checks.

## Source-window batch validation (2026-09-20)

The process picker, memory map and raw-device dialog are independently owned
views, not additional `impl FreeOrBitApp` files. Four existing keyboard/table
regression tests moved with their views. Five new tests cover immutable attach
requests, invalid byte ranges and address overflow, source-generation/session
invalidation, hidden region selection and shared offset parsing. The application
suite passes 181 tests with one optional benchmark ignored. Workspace tests,
the separately authorized registry round-trip and strict all-target Clippy pass.
Native write-back capability checks and confirmation flows are unchanged; this
batch does not claim that real device or target-process writes were exercised.

Both release executables pass blank-start and file-argument smoke checks.
Chinese release captures of all three extracted windows were inspected under
`artifacts/architecture-sources/`, including the narrow 1024x640 process-picker
scenario with long process names and paths. These captures verify rendering,
not every interactive workflow or write-back behavior.

## Source/search task lifecycle batch (2026-09-20)

Four source operations and byte/text search now use typed task slots instead of
four independent IDs and the shell's untyped `AppJobResult` variants. Together
with moving read-only attachment off-thread, this reduces `app.rs` from 8,470
to 8,377 lines. Eleven added tests cover stale LIVE capture rejection, originating
identity, independent process enumeration, late cancelled-dialog failures,
capture bounds, pre-queue device validation, immutable search inputs and result
limits. The application suite passes 192 tests with one optional benchmark
ignored; workspace tests, registry round-trip and strict Clippy also pass.
Lifecycle tests use synthetic job results. An additional Windows test performs
an actual read-only attachment to its own test process through the worker queue.
It does not claim real device reads or writes, nor a complete interactive
attachment test. The shell binds the worker's module list directly to the new
session so initial rendering does not immediately enumerate modules again.
Both release builds pass blank/argv startup smoke checks. Chinese process,
device and search-results captures were inspected in
`artifacts/architecture-source-jobs/`; no layout changes were intended in this
task-lifecycle batch.

## Controlled-write module batch (2026-09-20)

Models/authorization, both confirmation views, execution loops and audit output
are extracted together, reducing `app.rs` from 8,377 to 7,821 lines (556 lines).
The shell revalidates owner and typed confirmation immediately before submission,
not only when enabling a button. It refuses duplicate running writes and invalid
range/sector/lock combinations before opening the audit log or queueing work.

Eleven new tests bring the application suite to 203 passing tests (one optional
benchmark ignored). They cover denied confirmations and stale owners, bounds,
alignment, verified-prefix retention on a later failure/cancellation, preservation
through the real job manager, exact audit fields and audit-writer failure. Write
tests use injected fake backends and in-memory logs; no real process-memory or
disk writes are performed. Workspace tests, authorized registry round-trip,
formatting and strict all-target Clippy pass.
Both release binaries pass blank/argv GUI smoke checks. The Chinese process
and disk review captures in `artifacts/architecture-write-back/` were inspected:
the bounded scrolling body and fixed confirmation footer remain intact, with
write actions disabled until confirmation. These are preview-only captures.

## Hex/home/status batch (2026-09-20)

The Hex surface/canvas, blank workspace and bottom status bar are extracted
together, reducing `app.rs` by 985 lines (7,821 to 6,836). Existing structure
highlight and short-homepage tests moved with the views. New tests cover pointer
selection semantics, last-row bounds, individually centered action rows and
viewport-bounded reads from a synthetic 1 TiB source (maximum allowed test read:
4 KiB). The large-source test validates read scope, not throughput or peak memory.
The application suite passes 207 tests with one optional benchmark ignored;
workspace tests and strict all-target Clippy also pass. These modules still
consume the existing document/view state instead of claiming full session/view
separation.
The separately authorized registry test and both release builds/startup smoke
paths pass. Four Chinese release captures in `artifacts/architecture-hex-home/`
were inspected: regular and compact empty states, minimum-size Hex editor and
structure highlighting. Both home captures show centered action groups; the
three-row case is additionally covered by the layout test. Screenshot review
does not substitute for end-to-end keyboard or pointer interaction testing.

## Navigation/command shell batch (2026-09-21)

Navigation/search state, both toolbar layouts, find/replace, notifications,
command-palette state and application shortcut routing are extracted together,
reducing `app.rs` by 759 lines (6,836 to 6,077). These modules receive explicit
capabilities or availability snapshots and emit `AppCommand` or narrowly typed
UI actions; native dialogs and document mutation remain in the shell executor.
This is an operation boundary intended for later scripting and MCP adapters, not
an MCP transport implementation.

Three new tests cover shortcut-to-command routing, command availability lookup
and palette/editor shortcut separation. Together with tests moved beside their
owners, the application suite runs 211 tests: 210 pass and one optional
microbenchmark remains ignored. Full workspace tests, the separately authorized
registry round-trip, strict all-target Clippy, both release builds and blank/file
startup smoke checks pass.

Four Chinese release captures were inspected under
`artifacts/architecture-navigation/`: wide and narrow toolbars, find/replace,
the command palette and a long wrapping notification. They verify bounded
rendering and the responsive toolbar variants, not every keyboard interaction.

## Menu/tab/editor-input shell batch (2026-09-21)

All application menus, the document tab strip and remaining Hex-editor event
translation are extracted together, reducing `app.rs` by another 787 lines
(6,077 to 5,290). Menu rendering consumes explicit capabilities/preferences
and emits actions handled by the existing command executor. Tab widgets now use
stable session identity. Editor-local clipboard, selection and undo shortcuts
defer to focused text widgets instead of mutating the document behind a dialog.

Four added module tests bring the application suite to 215 tests: 214 pass and
one optional microbenchmark remains ignored. Full workspace tests and strict
all-target Clippy pass, as does the separately authorized registry round-trip.
Both release targets pass blank/file startup smoke checks. Five Chinese release
captures under `artifacts/architecture-shell/` were inspected: the regular
shell, overflowing long-name tabs, find/replace, the command palette and the
narrow long-message notification layout. Menu action matching is exhaustive at
compile time; these checks still do not claim every native dialog interaction.

## Persistence/Windows/about ownership batch (2026-09-21)

Settings/workspace lifecycle state, workspace serialization, Windows file
association state/view, debug-privilege confirmation and the About dialog are
extracted together. `app.rs` drops another 472 lines (5,290 to 4,818); across
the three shell batches it falls from 6,836 to 4,818 lines.

Four new tests cover autosave throttling/disablement and association layout/text
without mutating the registry. The application suite runs 219 tests: 218 pass
and one optional microbenchmark remains ignored. Full workspace tests and strict
all-target Clippy pass. Native association behavior is validated separately by
the authorized two-test registry round-trip rather than by the pure view tests.
Both release targets pass blank/file startup smoke checks. Chinese release
captures of file associations, debug-privilege confirmation and the scrollable
About dialog were inspected under `artifacts/architecture-persistence-windows/`;
preview association rows do not perform registry writes.

## Document lifecycle/explorer/session-dialog batch (2026-09-21)

The Explorer panel, close/reload modal rendering and state, file-backed
load/reload/save operations, live-source refresh and recent-file policy are
extracted together. Tab-strip and Explorer actions now carry `SessionId`; a
pending confirmation therefore cannot drift to a different document after a
reorder. `app.rs` drops another 289 lines (4,818 to 4,529).

Four additional tests cover stable session lookup, prompt identity, the bounded
unique recent-file policy and real file load/save/reload behavior. The
application suite runs 222 tests: 221
pass and one optional microbenchmark remains ignored. Full workspace tests and
strict all-target Clippy pass, as does the native registry round-trip. Both
release targets pass blank/file startup smoke checks. Chinese Explorer and
localized close/reload captures were inspected under
`artifacts/architecture-document-lifecycle/`; long names remain elided inside
the fixed panel width and do not resize the shell.

## Android integration owner/task-routing batch (2026-09-21)

ADB and Frida state is consolidated from 34 `FreeOrBitApp` fields into one
`IntegrationWorkbench`. The fields are private and exposed through seven
scenario/configuration/job-routing methods. Integration task results, stale-ID
validation, failure/cancellation cleanup, ABI mapping and Frida server constants
now belong to the workbench module; the shell only applies explicit effects for
opening a pulled file or a read-only Frida dump. This reduces `app.rs` from
4,529 to 4,340 lines without transferring the same field-level coupling to a
new public struct.

Two owner tests cover Android ABI mapping and acceptance of only the current
background job. The application suite runs 223 tests: 222 pass and one optional
microbenchmark remains ignored. Full workspace tests, strict all-target Clippy
and the native registry round-trip pass. Both release targets pass blank/file
startup smoke checks. Device, 128-row ADB and Frida captures under
`artifacts/architecture-integration-owner/` were inspected; the bounded outer
scroll and independent list scrollbars remain intact after state consolidation.

## Controlled-write/workspace-recovery batch (2026-09-21)

Process and raw-device write-back are migrated as one subsystem rather than as
individual callbacks. `WriteBackCoordinator` owns plan generation, sector
expansion, fresh target capture, typed confirmation, audit availability, job
submission, review visibility, stale result rejection and successful document
reconciliation. The shell no longer imports native device-write options or
write audit functions. Workspace restoration is simultaneously converted to a
validated input/output operation in `session_persistence.rs`. Together these
changes reduce `app.rs` by 474 lines (4,340 to 3,866).

Three new tests cover incompatible write sources, stale write-result isolation,
and clamped workspace view state with invalid dock rejection. The application
suite runs 226 tests: 225 pass and one optional microbenchmark remains ignored.
Full workspace tests, strict all-target Clippy and native registry checks pass.
Both release targets pass blank/file startup smoke checks. Chinese process and
device review captures under `artifacts/architecture-write-recovery/` were
inspected; bounded scroll bodies and fixed action footers remain intact.

## Background-routing/document-controller batch (2026-09-21)

The monolithic background polling loop and the remaining document-session
controller are migrated together. `background_jobs.rs` centralizes owner
resolution and tool result delegation; `document_commands.rs` coordinates the
already separated lifecycle service, stable-session dialogs and native file
pickers. This removes another 556 lines from `app.rs` (3,866 to 3,310) without
duplicating file I/O or returning to index-based pending actions.

The added routing test proves that `JobOwner` follows a reordered session and
is rejected after its revision changes. The application suite runs 227 tests:
226 pass and one optional microbenchmark remains ignored. Full workspace tests,
strict all-target Clippy and the native registry round-trip pass. Both release
targets pass blank/file startup smoke checks. Explorer, localized close prompt
and completed static-analysis captures under
`artifacts/architecture-routing-controller/` were inspected after the adapter
migration.

## Editor-controller/shell-composition batch (2026-09-21)

Editor behavior and top-level egui composition are migrated together.
`editor_commands.rs` owns address modes/parsers, find/replace, clipboard and
selection mutation, import/export and analysis launch commands. `shell_ui.rs`
owns the toolbar, dock panel adapters, status/notification surfaces, input
routing and `eframe::App` loop. This removes 1,110 more lines from `app.rs`
(3,310 to 2,200), leaving root production code focused on state construction,
source/tool adapters and shared domain helpers.

The existing parser, clipboard, UI-width and session-routing tests continue to
exercise the migrated code. The application suite remains 227 tests: 226 pass
and one optional microbenchmark is ignored. Full workspace tests, strict
all-target Clippy and the native registry round-trip pass. Both release targets
pass blank/file startup smoke checks. Light/dark empty shells, minimum editor
and find/replace captures under `artifacts/architecture-editor-shell/` were
inspected after moving the frame loop.

## Source/structure/tool-controller batch (2026-09-21)

Three remaining controller families are migrated together. `source_windows.rs`
owns process attachment, memory-map capture, raw-device opening, controlled
write review windows and Windows privilege/integration actions.
`structure_commands.rs` owns template-library selection, structure navigation
and fixed-size scalar/byte edits. `tool_commands.rs` owns bookmark exchange,
file/live comparison, disassembly, ORF and numeric-search orchestration, plus
source-kind classification used by the static-analysis surface. Native file
open now sits with the rest of the document controller. The new controllers use
explicit imports instead of inheriting the root module's entire namespace.

The controller extraction removes 795 lines from `app.rs` (2,200 to 1,405).
Its 496-line application regression suite is then moved unchanged to
`app/app_tests.rs`, leaving `app.rs` at 904 lines without deleting coverage.
The remaining root is primarily the application state/composition root,
construction and settings/layout coordination. Existing structure undo,
stale-result, source-kind, comparison layout and ORF session-binding tests
continue to cover the migrated behavior.

The application suite remains 227 tests: 226 pass and one optional benchmark
is ignored. Full workspace tests, strict all-target Clippy and the native
registry round-trip pass. Both release targets pass blank/file startup smoke
checks. Chinese empty-state, minimum editor, process picker, structure edit and
compact comparison captures under `artifacts/architecture-controller-split/`
were inspected; long process data remains bounded and dock scroll behavior is
unchanged.

## Composition-root/state/bootstrap batch (2026-09-21)

The remaining application composition concerns are migrated together.
`app_state.rs` owns `FreeOrBitApp` and its defaults with fields visible only
inside the `app` subsystem. `app_bootstrap.rs` owns settings-based construction,
file startup and workspace restoration. `ui_scenarios.rs` isolates smoke and
screenshot fixtures from production coordination. `workspace_commands.rs`
owns settings persistence, current-session access, workspace presets, dock-tab
visibility and static-analysis placement.

This reduces `app.rs` from 904 to fewer than 100 lines. It is now a module facade and
platform-helper boundary rather than an implementation container. The moved
modules use explicit imports; legacy child modules that still consume the root
prelude remain candidates for gradual import tightening, without expanding the
public API of `FreeOrBitApp`.

The application suite remains 227 tests: 226 pass and one optional benchmark
is ignored. Full workspace tests, strict all-target Clippy and the native
registry round-trip pass. Both release targets pass blank/file startup smoke
checks. Chinese empty-state, minimum editor, tab-overflow and static-analysis
captures under `artifacts/architecture-composition-root/` were inspected after
the state/default and scenario migration; startup state, dock sizing and
analysis placement remain stable.

## Android integration decomposition (2026-09-24)

The former 1,775-line `app/integrations.rs` is now a small facade over three
ownership layers. `integrations/workbench.rs` owns the selected device, ADB and
Frida state, job identity checks and result effects. `integrations/commands.rs`
coordinates bounded ADB and Frida jobs, validation, server lifecycle and audit
writing. `integrations/window.rs` owns page selection and action dispatch;
device, ADB, Frida server and Frida tool rendering live in four page modules
under `integrations/window/`. The integration modules use explicit imports and
only expose the workbench result API needed by application job routing.

The application suite remains 227 tests: 226 pass and one optional benchmark
is ignored. Full workspace tests, strict all-target Clippy and the Windows
registry round-trip pass. Both release targets pass blank/file startup smoke
checks. Chinese device, ADB long-list and Frida captures under
`artifacts/architecture-integration-split/` were inspected for bounded dialog
width and nested scrolling. These preview captures do not exercise a connected
Android device or a live Frida process. The remaining integration action
dispatcher still reads UI state for stateful/script/server commands; a typed
operation boundary is needed before those commands can be offered to an MCP
adapter.

## Script host context boundary (2026-09-24)

The desktop now captures a `ScriptEnvironment` alongside each immutable
document snapshot. The context records session metadata and a bounded,
relative region map, and it binds them to the snapshot's source identity,
generation, revision and length. `ScriptRequest` contains only source, cursor
and bounded execution limits; it cannot serialize permissions into a request.
The host grants separate byte-read, session-inspection, region-inspection and
overlay-edit capabilities. Core checks those capabilities during execution and returns a
plan; the application still owns the final revision-checked undo transaction.
No process, device or file handle enters the script context. This prepares a
transport-neutral boundary but does not add an MCP server or native extension
execution.

## Script core decomposition (2026-09-24)

The former 2,164-line `freeorbit-core/src/script.rs` is now an 18-line public
facade. `script/model.rs` owns transport-safe requests, bounded limits, plans,
executions and errors; `environment.rs` owns the host-granted, snapshot-bound
capabilities and region map; `runtime.rs` owns conditional execution and atomic
plan application; `parsing.rs` owns argument/expression decoding; and
`operations.rs` owns typed values, byte access accounting, overlay coalescing
and escaped output. The existing script behavior tests moved intact to
`script/tests.rs`. Runtime imports its sibling operations explicitly, so new
commands have a clear place to live without expanding the public facade.
`program.rs` now validates nested conditional/repeat structure and resolves
bounded loop jumps before execution; runtime retains the per-execution
statement, byte-access, output and cancellation budgets while iterating.

Full workspace tests (including the Windows registry round-trip) and strict
all-target Clippy pass after the split. This refactoring does not add a new
script command or MCP transport.

## Structure panel ownership split (2026-09-24)

The formerly monolithic structure panel now has a small facade and five owners:
`library.rs` scans and validates bounded JSON template directories;
`model.rs` owns the selected template, revision-bound analysis cache, field
selection and editing state; `tree.rs` owns filtering, sibling sorting,
visible-row construction and row interactions; `edit.rs` owns the fixed-width,
scrollable field-edit dialog; and `view.rs` composes the panel and translates
row events into shell actions. Existing behavior tests live in `tests.rs`.
The shell still owns file picking and commits writes; none of the view modules
acquires a source handle or mutates document bytes directly.

Full workspace tests and strict all-target Clippy pass. Chinese structure,
edit-dialog and short-window scroll captures under
`artifacts/architecture-structure-split/` were inspected after migration.

## Static analysis view decomposition (2026-09-24)

The static-analysis renderer is now a thin page dispatcher rather than a
1,300-line view. Its overview, format, imports, exports and strings pages live
in separate modules under `tools/static_analysis/view/`. The shared table
column specifications and painting helpers live in `tables.rs`, while page
regressions live in `tests.rs`. The analysis cache, extraction jobs and report
ownership remain outside the view, so page modules only render state and
return UI actions. A narrow-panel regression renders every page in English
and Chinese with an unusually long source name and string result; it guards
against content expanding the parent panel.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass after this split.
Chinese static-analysis overview, narrow-panel and strings captures under
`artifacts/architecture-static-view-split/` were inspected.

## Shell and editor-command ownership split (2026-09-24)

The application shell no longer keeps its menu/toolbar, dock-panel routing,
input dispatch, and frame lifecycle in one view file. Those responsibilities
now live in `app/shell_ui/{chrome,panels,interaction,frame}.rs`; the
`shell_ui.rs` entry point only declares the four modules. Likewise,
`app/editor_commands/{address,text,search,analysis}.rs` separately own address
resolution, clipboard/hex-text editing, search-and-replace, and analysis job
submission. `editor_commands.rs` is a narrow module entry point with only the
test-facing parser re-exports. All eight modules name their dependencies
explicitly rather than importing the entire application parent scope. The
top-level `app.rs` no longer carries imports needed solely by these views and
commands. This is an ownership move; job execution, document mutation, and
the frame's command order remain unchanged.

Formatting, full workspace tests, strict all-target Clippy, both release
builds and blank/file-argument GUI smoke checks pass after this batch.
Chinese compact empty-state, minimum editor, static-analysis strings,
search-results and compact script captures under
`artifacts/architecture-shell-editor-split/` were inspected.

## Android command and request boundary (2026-09-24)

The Android command file is now a four-owner facade:
`commands/jobs.rs` constructs clients and submits owned cancellable jobs;
`adb.rs` owns ADB commands and safe file pull; `frida.rs` owns one-shot Frida
operations; and `server.rs` owns explicit server authorization, validation,
audit and lifecycle operations. `commands/requests.rs` defines handle-free,
bounded request values for read-only ADB/Frida inspection. UI actions for
these operations enter the same job path through those values, instead of
passing ad-hoc closures from each button handler. This is preparation for
non-GUI callers, not an MCP server or a broad remote-execution permission.

The workbench now records at most one typed operation per frame and has
separate ADB and Frida cancellation targets. Frida displays its own cancel
control while a Frida job is running. ADB pulls stage into a unique temporary
file beside the destination and replace the chosen path only after success;
failed pulls leave an existing destination untouched. Unit tests cover request
bounds, action selection and successful/failed staged replacement. Live-device
ADB/Frida behavior remains unverified without a connected device.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese device, ADB
tools and Frida workbench captures under
`artifacts/architecture-android-request-boundary/` were inspected for dialog
width and scroll containment.

## Tool commands and background result routing (2026-09-24)

The application tool-command file now delegates to five owners under
`app/tool_commands/`: bookmark import/export, compare, disassembly, numeric
search/ORF scans, and document source-kind classification. Byte fill belongs
to `app/editor_commands/text.rs` alongside the other editing commands.
`tool_commands.rs` contains only module declarations and the small helpers
needed by sibling application modules.

`app/background_jobs.rs` now classifies each incoming event once, preserving
the prior ownership precedence, then routes it to source, analysis, or
platform/write-back handlers. Those handlers retain the existing session,
revision and source-generation checks; the frame only calls `poll_jobs`.
This separates result effects from event selection and keeps unknown finished
payloads visible as errors. It does not change job execution or add a new
remote transport.

Formatting, full workspace tests, strict all-target Clippy, standard and
distribution release builds, and blank/file-argument GUI smoke checks pass.
Chinese compare, numeric-search, ORF, disassembly and static-analysis captures
under `artifacts/architecture-tool-job-routing/` were inspected after the
routing split.

## Document and command dispatch boundaries (2026-09-24)

Document lifecycle commands now have five owners under
`app/document_commands/`: opening, reload, save/export, tab selection/removal,
and close/reload confirmations. `document_commands.rs` is a five-line module
entry point. Closing a tab before the active tab now preserves the active
session identity; out-of-range close/removal requests are ignored safely.
Focused tests cover both earlier-tab removal and removal of the active/last
tab.

Application input routing is split under `app/commands/` into editor input,
menu actions, command dispatch, and command-palette orchestration. A small
`CommandAvailability` snapshot in `command_registry/availability.rs` now owns
the precondition rules used by both command execution and the palette. The
snapshot has no GUI context or document handle, so a later structured client
can inspect command availability without duplicating UI-specific checks.
Tests cover the pure rules and their reflection of live document/tab changes.
No external command transport or new permission is introduced here.

The close and reload confirmations use a compact bounded body: ordinary
messages fit without a scrollbar, while long names remain wrapped inside the
fixed-width viewport. Formatting, full workspace tests, strict all-target
Clippy, both release builds, and blank/file-argument GUI smoke checks pass.
Chinese confirmation, command-palette, overflow-tab, and compact empty-state
captures under `artifacts/architecture-document-command-split-final/` were
inspected from the distribution release executable.

## Source windows and workspace persistence boundaries (2026-09-25)

`app/source_windows.rs` is now a module facade for four focused owners:
process selection and memory-map actions, raw-device opening, controlled
process/device write-back dialogs, and Windows integration/elevation. The
read-only source jobs and write-back coordinator remain the mutation and
authorization boundaries; window modules only route their typed requests and
results. Elevation guard tests verify that dirty and already-elevated sessions
stop before any OS launch.

`app/session_persistence.rs` now separates autosave timing and persistence
status from workspace snapshot construction and recovery. The snapshot and
restore modules depend on document tabs and persistence DTOs, not the whole
application state. Snapshot tests preserve active-tab identity, and the
existing recovery tests still cover edits, view state and changed-file
rejection. This keeps later non-GUI workspace clients independent of shell
window state without changing the on-disk workspace format.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese process,
device, memory-map, write-back, integration and compact empty-state captures
under `artifacts/architecture-source-persistence-split/` were generated from
the distribution executable; the process, device and write-back layouts were
visually inspected.

## Menu and hex-editor view ownership (2026-09-25)

`ui/app_menu.rs` now owns only menu state/action values and the horizontal
composition. File, Edit, Search, Tools, View and Help live in separate menu
sections; the shared button helpers are a small sibling module. The actions
and capability inputs are unchanged, so application command routing remains
behind the existing registry and dispatcher.

`ui/hex_editor.rs` now owns the work-surface layout and viewport read. Its
canvas module paints the visible bytes and context menu, while a separate
interaction module owns bounded pointer selection, row selection and
structure-field tooltip logic. Existing sparse-source read and pointer
semantics tests moved with their owners. No full-document read or new source
permission was added during this view extraction.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese light-shell,
compact editor, structure-highlight, overflowing tabs, command-palette and
compact empty-state captures under `artifacts/architecture-menu-hex-split/`
were generated from the distribution executable; the shell and both editor
views were visually inspected.

## Preferences and template catalog ownership (2026-09-25)

`FreeOrBitApp` now composes two domain states instead of exposing nine
independent presentation fields and two manually synchronized template fields.
`AppPreferences` owns startup bounds, all persisted UI choices and their
mapping back to `Settings`; menu, shell and dialog callers read those choices
through the same state. `TemplateCatalog` owns configured directories and the
library scan derived from them. Adding a directory canonicalizes, deduplicates,
sorts and rescans in one operation, so the settings snapshot, file opening and
structure panel cannot observe separately updated path/list values. The
workspace format and template parser are unchanged.

Tests cover preferences round-tripping, scale bounds and duplicate directory
handling. This is an ownership step toward replacing the remaining broad
application-field access with narrower document, tool and platform contexts.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese shell,
structure-template panel, process-picker, narrow static-analysis and compact
empty-state captures under `artifacts/architecture-preferences-template-catalog/`
were generated from the distribution executable; the template panel and
process-picker layouts were visually inspected.

## Document-session and recent-history ownership (2026-09-25)

`FreeOrBitApp` now composes `DocumentSessions` and `RecentHistory` instead of
maintaining tab order, active index, untitled numbering and recent-file history
as unrelated fields. Production tab insertion, blank reuse, selection,
removal and workspace restore go through `DocumentSessions`; per-tab document
edits still use the stable `SessionId` and existing job ownership checks.
Closing an earlier tab preserves the same active session, closing the final
tab opens a fresh untitled document, and restore clamps its active index.
Restored untitled numbering now follows the highest saved number, preventing
a duplicate name after recovery.

`RecentHistory` owns canonicalization on touch, newest-first deduplication,
the 12-entry limit and removal. Settings-loaded history is also deduplicated
and bounded while preserving its existing order. Explorer, menu and settings
consumers receive a read-only slice; file lifecycle no longer mutates their
shared history vector directly. Tests cover these invariants and the existing
workspace/editing flows continue to exercise the application facade.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese overflowing
tabs, Explorer/recent-files, compact editor and empty-state captures under
`artifacts/architecture-document-sessions-recent-history/` were generated
from the distribution executable; the tabs and Explorer views were visually
inspected.

## Source and analysis tool-state ownership (2026-09-25)

`FreeOrBitApp` now composes `SourceToolState` and `AnalysisToolState` instead of
holding eighteen independent tool-state fields. Source windows, capture jobs
and write-back state are grouped separately from analysis, search, conversion,
inspector and script tools. This keeps source-side authorization and job
handling distinct from document analysis, while leaving document sessions and
the global `JobManager` at their existing ownership boundaries.

The migration updates background-job routing, commands, panels, source
windows and UI scenarios together. Tool behavior, job-owner checks and the
workspace format are unchanged. The grouped fields remain internal to the
application module; future slices can narrow those accesses behind focused
methods without growing the composition root again.

Formatting, all-target strict Clippy, full workspace tests, both release
builds, and blank/file-argument GUI smoke checks pass. Chinese source and
analysis captures under `artifacts/architecture-tool-state-groups/` were
generated from the distribution executable; process, device, search, script,
static-analysis and compact empty-state layouts were visually inspected.

## Source event and search navigation ownership (2026-09-25)

`SourceToolState` now consumes accepted acquisition results and updates the
picker, device dialog and memory-map visibility itself. It emits a typed
`SourceEffect` only for session creation and shell notification; binding the
new LIVE session's modules is an explicit follow-up after the session receives
its stable ID. This preserves the source task's existing owner validation and
read-only acquisition policy while removing window-field mutation from the
background dispatcher.

`AnalysisToolState` classifies its own job slots and consumes byte-search task
results. `DocumentTab` now owns search-result installation, clearing and
selection/navigation, so the toolbar and results panel cannot update the
active index without synchronizing the cursor and viewport. A tab-level test
covers next/previous wraparound and invalid result selection. The application
dispatcher retains only routing, stale-owner resolution and cross-domain
effects; no MCP transport or additional source permission is introduced.

Formatting, full workspace tests (254 passed, one ignored), and strict
all-target Clippy pass. The search-results screenshot scenario now selects
its preview result through the same tab operation, so the highlighted row,
cursor and Hex viewport agree.

Both release builds and blank/file-argument GUI smoke checks pass. Chinese
source and search screenshots under
`artifacts/architecture-source-search-ownership-final/` were generated from
the distribution executable; the selected search result visibly agrees with
the cursor and Hex viewport, and process/memory-map layouts were inspected.

## Document view-state ownership (2026-09-25)

`DocumentTab` now embeds the core `DocumentViewState` instead of keeping
cursor, selection anchor, first row, row width and insert mode as parallel tab
fields. The view owns selection formation, cursor clamping, scroll-to-offset
and rebinding to a replacement document. Reload generates a new `ViewId` and
updates the associated `SessionId` in one operation while preserving a
clamped cursor and clearing selection. The Hex work-surface widget is keyed by
`ViewId`, so an old document's UI scroll state cannot be reused after reload.

Editor input, Hex painting/interaction, commands, workspace snapshot/restore,
status bar and tests now read or update the explicit view. Workspace storage
keeps its existing DTO format; live handles remain outside persistence. Core
and application tests cover view identity, cursor/selection bounds, reload
identity and search-result synchronization. Transient nibble/drag/reveal state
and some broad tab borrowing remain for a later extraction.

Formatting, full workspace tests, strict all-target Clippy, both release
builds and blank/file-argument GUI smoke checks pass. Chinese editor,
structure, search-result, overflow-tab and compact empty-state captures under
`artifacts/architecture-document-view-state/` were generated from the
distribution executable; editor and search-result viewports were visually
inspected.

## Android workbench view ownership (2026-09-26)

The Device, ADB, Frida server, and Frida tools pages now render as methods of
`IntegrationWorkbench` rather than `FreeOrBitApp`. Their window composition
and typed UI actions live alongside workbench state under
`app/integrations/workbench/`. The application-side `window.rs` only dispatches
the returned operation, cancellation, and settings-dirty signals; page code no
longer reaches into document sessions, jobs, preferences, or persistence.
This moves the four interdependent pages as one boundary instead of splitting
an isolated widget. A render test exercises all three workbench tabs in both
languages without constructing the application shell, and action tests retain
the one-operation-per-frame dispatch invariant.

Formatting, full workspace tests, strict all-target Clippy, both release
builds, and blank/file-argument smoke checks pass. Chinese Device, ADB tools,
and Frida captures under `artifacts/architecture-android-workbench-view/`
were generated from the distribution executable and visually inspected.

## Batch session and controller migration (2026-09-26)

Three related boundaries moved in one pass. Structure-field writes, stale-field
validation, byte/bit encoding, cursor range navigation, and field lookup now
belong to `document_tab/structure.rs`; the application only dispatches UI
actions and reports errors. This keeps an edit's validation and undoable
document mutation on the same session, independent of the selected shell tab.

Android workbench result/effect types and current-job completion, failure, and
cancellation handling now live in `app/integrations/workbench/jobs.rs`, beside
the workbench state they update. Stale ADB/Frida results cannot cross job slots.
The dock controller has been split by responsibility: Explorer/recent-file
actions live in `app/shell_ui/panels/explorer.rs`, while Inspector, static
analysis, checksum, and byte-operation actions live in
`app/shell_ui/panels/analysis.rs`; bookmarks, search results, and structure
remain in the thin `panels.rs` dispatcher. The view modules themselves and
their emitted actions are unchanged.

The direct document-session structure test and workbench cross-job test were
added alongside existing app-level structure and workbench tests. Full
workspace tests, strict all-target Clippy, release build, and blank/file-path
GUI smoke checks pass.

## Shared bounded conditions for templates and scripts (2026-09-26)

`freeorbit-core::ComparisonOp` now defines unsigned equality and ordering once
for both declarative template predicates and bounded script branches. Template
`when.op` is a serialized, optional `eq/ne/lt/le/gt/ge` field; omitted `op`
retains the v1 equality behavior. Script `if_lt/le/gt/ge` uses the same
comparison semantics and existing statement, nesting, cancellation, and
capability limits. This is a transport-neutral semantic boundary useful to a
future structured client, but does not itself add an MCP server or grant new
permissions. The shipped `versioned-header.json` demonstrates two bounded
version-specific layouts without executing template code.

## Read-only structured analysis boundary (2026-09-29)

`freeorbit-core::structured_analysis` now offers a versioned, bounded JSON
envelope over the existing template parser and script runtime. The host chooses
the document snapshot and session; the untrusted request can select a template
parse or read-only script, but carries no permissions, handles, or commit token.
The facade revalidates even directly constructed typed requests, and script
execution always uses `ScriptPermissions::READ_ONLY`, so write commands fail
before a plan can be returned. This gives a future MCP adapter one analysis
entry point while keeping authentication, document selection and all writes in
the application host. No server or native-source access is introduced, and
example format templates remain outside the built-in feature registry.

## Numeric template assertions (2026-09-29)

Template `assert_scalar` now validates an unsigned field in place with the
shared `ComparisonOp` ordering semantics and an optional bit mask. It consumes
the scalar width and read budget, reports a mismatch at the exact field
offset, and stops a containing `sequence` before interpreting later bytes as
the wrong version or record variant. Validation rejects signed/float dtypes,
out-of-range expected values and masks. The schema, reference, standalone
example and parser tests cover success, mismatch, truncation and limits. This
is a generic declarative template primitive; no example format is built in.

## Range-bound script text results (2026-09-30)

Script `publish_ascii`, `publish_utf8`, and `publish_utf16le` now read selected
bytes into ordered, named text results with their source ranges. Fixed-width,
cursor-relative and bounded NUL-terminated forms share the existing snapshot,
overlay, read-permission, byte-access, result-size and cancellation controls.
Unlike display-oriented `read_*`, these commands reject malformed encodings
instead of returning escape previews or replacement characters. The desktop
result list and future structured clients receive decoded text without parsing
the script output log; range navigation remains tied to the source revision.

All publication commands now live in `script/results.rs`, which owns command
classification, strict decoding, retained-result accounting and the ordered
result list. Runtime supplies an explicit snapshot/overlay/cursor context and
uses the same module for byte-read permission classification. Shared scalar
reads moved to `script/operations.rs`, so normal reads and published scalar
reads use the same complete-read and overlay logic. This reduces
`script/runtime.rs` from 1,150 to 862 lines while preserving its control-flow,
cancellation and atomic-commit responsibilities.

## Script preview/apply workspace (2026-09-30)

The desktop script workspace can now retain a preview execution without
committing it. Its pending plan is bound to the submitted source and exact
document instance, source identity/generation, revision and length. Applying
uses the retained trusted `ScriptExecution`, rechecks freshness and commits one
Undo transaction. Source edits, stale owners, closed sessions, replacement
documents and failed/cancelled jobs invalidate the pending preview. Preview
results and overwrite ranges can navigate the original document; the main
Structure panel receives overlay-derived script results only after commit.

`tools/script.rs` is now a small state facade over `script/controller.rs`,
`script/view.rs`, the command reference and the moved behavior tests. The
controller owns job lifetimes and preview transitions; the bounded scrolling
view displays ranges, final variables and actions. `app/script_commands.rs`
owns document selection, submission, application and navigation, keeping these
operations out of frame composition. Existing direct Run behavior remains
covered alongside preview non-mutation, one-Undo application and stale-plan
rejection tests. This preview workflow is a foundation for further debugging;
interactive stepping and breakpoints remain open.

## Script debugger boundary (2026-09-30)

The subsequent debugger increment closes the DSL's basic interactive stepping,
line-breakpoint, pause/continue/stop and read-only-watch gaps. JSON-template
debugging and `.bt` compatibility remain separate, incomplete requirements.

`script/debugging.rs` owns transport-neutral options, command/reason/state DTOs,
breakpoint validation, pause policy and pure observed-variable watch evaluation.
The existing interpreter remains the only owner of control flow, overlay reads,
permissions and budgets. It invokes the debugger before active instructions and
observable conditional boundaries, rechecks cancellation/source freshness after
suspension, and returns the same trusted `ScriptExecution` on success. A pause
state contains no native handles and grants no mutation authority.

Desktop `tools/script/debugger.rs` adapts this boundary to two capacity-one
channels and one job worker. It polls cancellation every 50 ms while suspended.
The controller checks the submitted source and exact document binding on each
UI poll. Closing the session/window, changing the document/source or shutting
down cannot strand a worker or apply a partial plan. Debug completion follows
the Preview path and requires separate Apply. `debugger_view.rs` owns controls,
source context and watch presentation; the shared script view owns bounded body
scrolling and its fixed action footer. Host document matching and polling now
live in `app/script_commands.rs`, rather than shell frame composition.
The notification renderer consumes a tool-neutral `TaskActivity` snapshot,
distinguishing paused workers from running work without importing script state.

Core integration tests compare stepped and normal execution, loop/branch
breakpoints, pause requests, cancellation, stale source generations, permissions,
cumulative budgets, serialized states and pure/bounded watch expressions. Desktop
tests exercise real worker/channel handshakes, preview-only completion, stale
source/document/session rejection, error discard and suspended-worker shutdown.
Repeatable screenshots cover normal and compact debugger windows. The existing
live file-association registry round-trip test is explicitly skipped during this
increment's workspace run; it mutates OS associations unrelated to script changes.

## Generic template debugger and asynchronous drafts (2026-09-30)

The next increment adds JSON field-level debugging without a format-specific
application branch. `structure/debugging.rs` owns transport-neutral commands,
states, breakpoint/depth policy and bounded observation/watch evaluation. The
existing parser owns traversal, source reads and all resource budgets. Hooks run
after active conditions and pointer resolution, before the field payload; Stop,
cancellation and source changes discard the entire analysis. Repeat paths are
canonical before traversal, so paused paths, diagnostics and final tree paths
agree. Normal and stepped parsing are compared by integration tests.

`analysis_binding.rs` provides the shared document/source/version fingerprint;
the public script-specific name remains an alias. Desktop `tools/debug_transport.rs`
owns the capacity-one command/state bridge for both script and template tools.
It exposes no native handles, mutation authority or application tabs. A paused
debugger consumes one worker and polls cancellation every 50 ms; this increment
does not claim resumable continuations or arbitrary concurrent debug sessions.

`tools/template_workspace/{controller,view}.rs` owns replaceable typed draft jobs,
runtime state and bounded scrolling/fixed-footer presentation. It uses a distinct
`DraftResult` wrapper so results cannot enter the sidebar's ordinary structure
job route. Retired jobs remain routed until their terminal event is reclaimed.
The JSON editor emits Preview/Debug actions and retains source-bound results,
not a worker or debugger. Preview JSON compilation and parsing leave the UI
thread; explicit Validate/Apply/Save compilation remains bounded synchronous work.

`app/template_workspace_commands.rs` resolves ownership and source freshness,
cancels stale drafts, returns successful analyses to the original editor and
routes byte navigation. Frame composition calls this boundary once; `app.rs`
does not gain execution or presentation logic. TaskActivity counts both paused
script and template jobs. Tests cover channel stepping, task replacement,
cancel/shutdown reclamation, changed/closed drafts, document replacement, errors,
canonical/named paths, pointer offsets, watches and normal/debug budget parity.
Release captures cover both normal and compact draft/debugger windows.

See `docs/template-debugger.md` for semantics and limitations. `.bt` compatibility,
richer programmable control flow, unrestricted functions and MCP transport remain
open; the Scheme ledger is still explicitly partial.

## Function scopes and reusable script control flow (2026-09-30)

The DSL now supports top-level reusable functions, unsigned-value parameters and
returns, isolated local scopes and bounded recursion. It is still not a `.bt`
interpreter. Functions, like declarative layouts, remain user-supplied definitions;
no game-specific parser or file-format branch is added to the application.

`script/program.rs` validates function/block structure and resolves call signatures
before execution. Definitions are metadata skipped at main scope. The new
document-independent `script/control_flow.rs` owns conditionals, loops, call frames
and scope restoration, removing flow dispatch from `script/runtime.rs`. It cannot
read bytes, authorize access or commit edits. The runtime still owns shared cursor,
overlay, permission checks, cumulative resource limits, cancellation and freshness.
There are at most 64 functions, 8 parameters and 32 calls deep. Early returns unwind
only the callee's blocks; no call resets the global budgets.

`script/debugging.rs` uses call depth for Into/Over/Out and exposes bounded
main-to-active frame snapshots. Explicit breakpoints and Pause override stepping
policy. Frame watches are pure unsigned expressions over selected observed locals;
the existing active-variable field remains available, and old serialized states
without `frames` still deserialize. Debug state DTOs grant no edit authority.

Desktop action routing remains in `app/script_commands.rs`, worker lifecycle in
the existing controller/transport, and frame selection/locals presentation in
`tools/script/stack_view.rs`. New pause events select the active frame; selecting
a caller only changes observation and source context. Script workspace identity
is stable across language changes and its fixed body/footer keeps long content
inside the viewport. No execution code was added to `app.rs`.

The transport-neutral structured-analysis endpoint now forwards cancellation to
templates as well as scripts. It keeps its read-only grant even inside functions;
there is still no MCP server or serialized-plan commit endpoint. Tests cover
scope restoration, recursion limits, caller-loop preservation, cumulative budgets,
permission denial, cancellation at entry/final boundaries, debugger stack/stepping,
real worker/channel handshakes and narrow bilingual layout growth. The counted
record parser in `examples/scripts/` is opt-in and tested against synthetic bytes.

## Programmable structure observations

The DSL now emits nested read-only fields through `struct` / `endstruct` and
typed `field*` declarations. This is an initial programmable-template foundation,
not a second JSON parser or a claim of 010 Editor type/syntax compatibility.
All scalar/text/byte declarations feed the typed local expression environment;
functions, branches and loops can generate trees without any format-specific
host callbacks. General composite values, aliases, enums and modules remain open.

`script/structure.rs` owns observed ranges, unique indexed paths, grouping and
bounded open-group snapshots. It cannot read a source. `script/results.rs` owns
the single cumulative result/node count and retained-data budget and routes
field reads through existing typed/text publication operations. `control_flow.rs`
only reports the group depth to unwind on return/break/continue; the runtime
performs the unwind. Calls and loops never reset budgets or close caller groups.

`ScriptExecution`, transport plans and debug states expose structure observations.
Legacy JSON without `structure` continues to deserialize. Open debug groups carry
the value `open`; only successful terminal executions may be applied/installed.
Permissions, stale-source rejection, cancellation and one-Undo edits still use
the shared interpreter and trusted retained-execution boundary. The read-only
structured-analysis service returns these fields but adds no commit endpoint.

Desktop generated-tree presentation is separate in `tools/script/structure_view.rs`;
its nested vertical viewport and wrapped previews stay within the common bounded
dialog shell. `ui/panels/structure/script_results.rs` now isolates result conversion
from the main panel model. Completed script observations use the existing structure
tree without replacing the active JSON template and invalidate on document changes.
They retain no editable-field metadata. The optional example and synthetic capture
fixtures live outside production format detection; `app.rs` remains a small facade.

## Typed expression and local-scope boundary

`expression.rs` owns bounded syntax only. JSON template integer expressions
retain their checked unsigned semantics through `integer_expr.rs`; script values
use `script/value_expr.rs` over the same parser. Pure built-ins cannot read a
document, call host operations or mutate state. `ScriptValue` is tagged and
serializable; canonical float text preserves non-finite binary observations
without turning them into JSON null. Numeric operations reject non-finite values
and lossy integer/f64 conversion.

`script/variables.rs` owns one retained-value/name budget shared by current and
suspended callers. Scope creation shares the tracker, replacement refunds old
values and dropping returned scopes releases storage. `assignment.rs` owns
typed variable reads, independent of interpreter orchestration. `writes.rs` owns
all overlay write families, range/access checks and scalar/text encoding; it
never commits a document. Permission checks stay at the execution boundary.

Functions pass and return signed/unsigned integers, floats, text and bytes by
value. Generated fields also assign typed locals. Execution, plans and debug
frames expose `values`; legacy unsigned-only `variables` remain compatible and
JSON without `values` still loads. The existing structured-analysis operation
returns typed observations under its original read-only grant, not a new MCP
transport or a serialized-plan commit route.

Desktop `tools/script/value_view.rs` shares bounded, escaped, wrapping value rows
between final variables and selected frame locals. Debug watches use the pure
typed evaluator. Source changes, stale results and cancelled jobs clear observed
values just as they clear generated structures and pending edits.

Validation for this batch adds 30 `script_values` integration tests, one
structured-analysis transport test and four desktop value/preview/debug/layout
tests. They cover numeric precision and overflow, strict text decoding, Unicode
index units, by-value calls/returns, shared scope storage, cancellation, stale
bindings, read-only grants, one-Undo writes and legacy JSON without typed values.

## Shared named scalar types and bounded disclosure layout (2026-10-01)

`freeorbit-core::named_types` owns scalar alias resolution, integer enum member
validation, canonical labels and qualified constants without document access or
script dependencies. Forward references are supported; all definitions are
checked, including unused ones. Type count, member count, metadata size and
reference depth are bounded. Enum storage is always a plain integer scalar.
Aliases share one enum identity/member map rather than duplicating constants.

JSON source documents have an optional `types` map. `DefinitionExpander`
resolves `named_scalar` nodes while preserving declared names and source JSON;
the resolved dtype is a serde-skipped compiler cache, never input authority.
Static estimation, parser/debugger and fixed-length field editing all use the
resolved storage. Enum labels support signed values, and copied labels are
charged incrementally against the shared retained-layout expansion budget.

`script/types.rs` owns top-level declaration collection, automatic member
increments and metadata ranges. Program compilation resolves the same registry
before execution; declaration lines are skipped without statement visits and
cannot hold breakpoints. `Variables` shares its immutable registry across
isolated function scopes. Pure value evaluation resolves qualified constants
on demand, while assignments remain ordinary numeric locals. Existing field
and scalar publication commands now preserve declared type/member identity;
`read_typed[_at]` and `write_typed` reuse existing scalar reads/encoders and
permission/range/access budgets. Plan/root debug DTOs expose optional type
definitions with legacy defaults. Read-only structured analysis remains unable
to plan writes, and no server or serialized-plan commit endpoint was added.

The desktop `script/type_view.rs` owns a small scrolling catalog, separate from
runtime orchestration. Source changes, cancelled/stale work and new runs clear
its observations together with locals/results. Shared `wrapped_disclosure`
replaces native no-wrap headers for dynamic names. Dialog and side-panel bodies
now both use `bounded_scroll_body`: child height determines vertical scrolling,
but child intrinsic width never determines the parent's footprint. This fixes
the case where even an explicitly fixed window widened by a fraction of a
pixel as long content appeared during scrolling.

The generic named-record JSON/script examples are external and opt-in. Tests
cover storage extremes, forward references/cycles, enum aliases, increment
overflow, unused invalid definitions, metadata/expansion limits, JSON cache
forgery, repeated/truncated reads, signed labels, functions, debugger watches,
atomic writes, grants and compact bilingual UI growth/scrolling. This is scalar
type reuse, not general composite aliases, enum flags, modules or `.bt`
compatibility; those remain open under the broader goal.
Workspace tests pass with the environment-restricted real registry roundtrip
excluded; strict all-target Clippy, formatting, both release builds and blank/
file-argument GUI smoke checks pass. Bilingual normal/compact record, debugger
and write-preview captures are in `artifacts/script-values-release/`.

## Static library linking and source provenance (2026-10-01)

`script/modules.rs` owns dependency discovery, portable relative-path validation,
declaration-only library policy, acyclic linking, global source/edge/count/depth
budgets and source provenance. It has no filesystem or document access. Link order
is deterministic and deduplicated; cached graph heights enforce depth limits even
when a main script imports leaves before their parents. Exports currently share
one namespace, with duplicate declarations rejected by the existing compiler.

`ScriptRequest.modules` carries host-provided immutable UTF-8 sources. Old requests
default to an empty map. Normal/debug/structured-analysis requests share one linker
and interpreter, so imported calls keep cumulative grants, budgets and one-Undo
planning. Plans expose linked names only. No native file capability, MCP server
or serialized-plan commit endpoint is introduced. Read-only analysis still denies
library writes. Source-only legacy APIs cannot hide imports in inactive branches.

Compiler counters stay internal to the interpreter. The debug adapter translates
root/library breakpoints once and remaps errors, pauses and caller/definition
locations to original file/line pairs. Optional source fields preserve legacy DTOs;
bounded linked-source snapshots support read-only library context display. Root
breakpoints outside the main source cannot accidentally target appended libraries.

Desktop file IO is isolated in `tools/script/source_files.rs`, run inside the
existing bounded job system after explicit file selection. Dependencies remain
inside the canonical selected directory; traversal, device names and library
reparse points are rejected. `source_view.rs` owns library controls, bounded
wrapping source previews and active-frame context. Reload retains edited main
source and refreshes dependency snapshots. Preview and worker freshness checks
compare both main source and module maps; even direct Run cannot apply a result
after its source bundle changed. App routing only dispatches typed load/run actions;
`app.rs` remains 81 lines.

Validation adds 23 core module integration tests and seven desktop loader/worker/
debugger/compact-layout tests. They cover nesting/diamonds/cycles, declaration-only
exports, duplicate names, metadata/graph/depth limits, BOM/UTF-8, file/line errors,
cross-module Into/Out/breakpoints/watches, read-only grants, atomic Undo, stale
sources and bilingual compact width/scrolling. Namespaced packages, composite
values and `.bt` execution remain open; static linking does not claim them.

The 2026-10-12 presentation follow-up reveals the source controls and expands the
library catalog after a successful file load/reload, rather than preserving the
previous result pane's scroll target. Source reveal is transient tool/view state,
not persisted or exported core state. Compact width tests exercise the expanded
catalog, and the screenshot harness includes a real background file-loading
scenario in addition to preview and library-debugger fixtures.

Final validation on 2026-10-12 passed workspace tests (the environment-restricted
real registry roundtrip remains excluded), strict all-target Clippy, formatting,
both release builds and blank/file-argument GUI smoke checks for both binaries.
All 12 English/Chinese normal/compact source-loader, preview and library-debugger
captures were inspected in `artifacts/script-modules-release/`; scrolling stays
inside the dialog and the fixed action footer remains visible. The delivered
`dist/release/freeorbit.exe` SHA-256 is
`D0D616ED3808040F1B3A0AC2DD7D4A4D6D2AC2F02A4DE2F48A66B00D0601C31F`.

## Owned composite values and paged observations (2026-10-12)

`script/composite.rs` owns iterative storage/depth/descendant validation, strict
record-key decoding, immutable collection operations, structural equality and
character-bounded previews. No document or host callbacks cross this module.
`ScriptValue` adds owned arrays and ordered records while retaining all existing
scalar tags. `load_script_value_json` caps the envelope before decoding; record
keys cannot silently overwrite duplicates. Numeric/float text and bytes remain
typed rather than passing through a lossy untyped JSON representation.

The shared expression parser gains consumer-controlled collection literals and
postfix access. Its unsigned template adapter rejects these additions explicitly;
existing JSON expression semantics are unchanged. The typed adapter charges
intermediate clones/updates to cumulative expression work. Argument grouping now
tracks matched parentheses/brackets/braces without changing function arity.
Qualified enum constants retain their old lookup behavior. The existing scope
budget includes container/map/key storage across active and suspended callers.
Watch inputs are validated before cloned maps are created.

Arrays/records work through existing calls, libraries, publications and debugger
frames; they do not authorize host writes or invent editable field ranges.
Read-only structured analysis returns the full tagged observations under the
same versioned request and grants. Named composite schemas/aliases, unions,
namespaced packages and `.bt` compatibility remain separate open work.

Desktop `script/composite_view.rs` presents complete collections in expandable
32-item pages shared by locals, selected frames and published results. Pagination
clamps stale offsets and requests repaint after page changes. Long headers use
the common wrapped disclosure and bounded dialog body, rather than native Extend
headers. Composite previews reveal the published-data pane; binary structure
observations remain separately available. App composition stays at 81 lines.

The external composite-record example is synthetic and opt-in. Validation adds
30 core integration tests and five desktop/pagination tests covering full tagged
roundtrips, owned function scope isolation, native/grouped syntax, enum coexistence,
recursive/metadata/work/storage limits, frame watches, imports, strict read-only
grants, one-Undo writes, stale plans, pagination clicks and compact bilingual width.

Final gates passed: workspace tests with the environment-restricted real registry
roundtrip excluded, strict all-target Clippy, formatting, both release builds and
blank/file-argument GUI smoke checks for both binaries. All 12 English/Chinese
normal/compact preview, debugger and paged-collection captures were inspected in
`artifacts/script-composites-release/`. Their content scrolls inside the bounded
dialog; fixed action buttons remain visible. The delivered release SHA-256 is
`692774CCC8A0CE5530E825C2115C0087D0214463FB9F23BAA529AF5C3ADC784E`.

## Shared packed type layouts (2026-10-12)

`NamedTypeRegistry` generalizes the scalar registry with ordered packed records,
fixed arrays and general aliases. Compatibility type names remain available;
existing serialized alias/enum DTOs retain their shape. Graph validation,
metadata accounting, checked byte/node sizes and cached dependency heights live
in `named_types/resolution.rs`, separate from lookup/numeric helpers. All
definitions are validated, even unused or zero-count array elements. Arrays are
not expanded into registry nodes. Enums still require plain integer storage.

`script/types.rs` collects top-level `record_type`/`member`/`endrecord` and
`array_type` metadata, including forward references and imported declarations.
`script/type_codec.rs` converts the shared packed layout to/from owned script
values without IO, grants or document access. Assignment/write orchestration
owns range/access/cursor/overlay checks. Records encode in declaration order,
not map order; writes require exact keys and array lengths, checked scalar ranges
and finite floats before any overlay mutation. Zero-byte containers still charge
value metadata. `sizeof` is a pure registry query. Host apply remains one Undo.

JSON `named` fields compile the same registry into existing struct/repeat
layouts. Compiler-only caches are neither accepted from JSON nor serialized,
and programmatically supplied caches are recompiled rather than trusted/cloned.
Parsing, span estimates, validation and debugger hooks use the compiled layout
while retaining nominal type names, indexed paths, enum labels and exact editable
scalar ranges. Existing dynamic sequence/repeat constructs remain unchanged.
Script `field`/`publish_scalar` stay scalar-only; composite publications remain
owned observations rather than invented editable binary ranges.

The desktop type catalog shows records/arrays through the common bounded wrapping
controls. Its bilingual compact scrolling test now includes growing long-named
record fields and array types. The paired JSON/script example remains external,
synthetic and opt-in. `app.rs` stays at 81 physical lines. Unions, enum flags,
namespaced packages, richer programmable layouts and `.bt` compatibility remain
open; this batch does not implement MCP transport or widen host permissions.

Validation adds 22 core integration tests covering graph/metadata/layout limits,
shared examples, field order/endian, exact shape, finite float policy, zero-byte
storage budgets, truncation, read-only structured analysis, atomic Undo, imports,
cache forgery, spans/strides, frame watches and template stepping. Workspace
tests (excluding the environment-restricted real registry roundtrip), strict
all-target Clippy and formatting pass. All 12 English/Chinese normal/compact
script preview, debugger and template captures were inspected in
`artifacts/packed-types-release/`; dialog content scrolls within the body and
fixed action buttons remain visible. The dist release passes blank/file-argument
GUI smoke checks. Both dist and regular release builds completed successfully;
the regular release also passed blank/file-argument GUI smoke checks. The dist
SHA-256 is
`36B9349AC969494247C75A3E225B02CB8062156F08FB3C1E3E0143183CF8211D`.

## Shared enum flags and expression-write ergonomics (2026-10-12)

`named_types/flags.rs` owns deterministic unsigned-mask interpretation and the
transport-safe `NamedFlagValue` observation. `NamedTypeDefinition::Flags` uses
the existing graph/member/metadata limits and requires plain unsigned storage.
Aliases retain canonical member identities. Exact masks take precedence;
otherwise atomic members precede stable larger-composite coverage. The raw value,
unknown bits and known-but-unlabeled bits are all retained, including bit 63 and
full u64 values. Ordinary enum matching is unchanged. Catalog interpretation
does not clone every qualified label: only selected members are materialized.

Script `flags`/`member`/`endflags` are compile-time declarations, including in
static libraries; implicit masks use the bit above the preceding mask's highest
set bit. Pure `flag_info` returns owned value/member/remainder observations for
expressions and frame watches without byte access or new grants. Catalog scans
are charged to cumulative expression work even when the returned value is small.
`parsing::expression_arguments` gives typed and ordinary scalar writes fixed
leading operands plus a complete trailing expression, so ordinary spaces in
arithmetic/bitwise expressions no longer require extra grouping. Shape/range/
access checks and overlay-only one-Undo apply remain in their existing owners.

JSON named scalars receive a compiler-only flag-presentation cache recalculated
from the shared registry. It is neither accepted from JSON nor serialized.
Structure annotations and script scalar publications use the same interpreter,
preserving editable storage widths and original numeric values. The catalog,
help text and external paired examples are updated; no format-specific host
branch or MCP transport is introduced. `app.rs` remains 81 physical lines.

Validation adds 18 core integration tests plus one desktop test using actual
64-member long flag annotations inside a 340-point structure dock. The existing
bilingual growing catalog test now includes long-named flag members. Coverage
includes masks/aliases/composites, all byte values, high-bit/full-u64 transport,
zero/unknown/unlabeled bits, cache forgery, truncation, metadata/end markers,
library imports, frame watches, read-only grants, retained work budgets, natural
expression whitespace and atomic Undo. Final workspace tests pass (the real
registry roundtrip remains excluded by environment constraints); the desktop
suite reports 329 passed and one optional benchmark ignored. Strict all-target
Clippy and formatting pass. A Rust test-library metadata-stub error occurred
during the initial combined gate; independent reruns passed without toolchain
or source workarounds, and the root cause is not established.

Both release builds and their blank/file-argument GUI smoke checks pass. All 12
English/Chinese normal/compact script, debugger and template captures were
inspected in `artifacts/named-flags-release/`; content remains inside bounded
scrolling regions and action footers stay visible. The delivered dist SHA-256 is
`99EC8393045675A33FF806540B214E5234D8E7FE3FB2FE5AD9553582F8B16B06`.
Unions, namespaced packages, richer programmable layouts, `.bt` compatibility
and MCP transport remain open work; the overall goal is not complete.

## Shared overlapping unions and pure member layouts

The named registry now compiles packed unions with ordered overlapping views.
All direct members start at zero; byte extent is the largest member, while
observation node estimates include all members. Metadata/cycle/depth/arithmetic
checks still cover unused definitions, aliases and zero-sized layouts.
`named_types/layout.rs` owns pure member lookup and a serializable
`NamedTypeMember` observation (name, type reference, offset and size), independent
of document IO, UI state and permissions. It also supports packed record offsets.

Script `union_type`/`member`/`endunion` declarations work in static libraries.
The shared codec reads every overlapping view into owned records and advances
nested records/arrays by the complete union width, not the final view's width.
The existing value depth/node/metadata limits include every observed view.
Pure `offsetof` queries direct record/union members and charges catalog scans to
expression work; it is not a native pointer or a source-access capability.

`write_union TYPE MEMBER OFFSET EXPR` selects one direct member explicitly.
Complete union storage must fit the source, but only selected bytes are encoded,
charged and overwritten; tail bytes are preserved without implicit padding.
It needs no read grant and retains ordinary write grants, exact-shape/scalar
validation, immutable source binding and one-Undo host apply. Ordinary
`write_typed` rejects unions, including nested unions, rather than silently
encoding contradictory overlapping observations. No active-member tag or C ABI
alignment is inferred. Nested selected union writes require another explicit
selection, using pure layout offsets where necessary.

JSON named unions compile to the existing overlapping struct layout while
preserving nominal labels, distinct paths, truncation status, precise editable
leaf ranges and array stride. Debug stepping visits each view once. The catalog
shares bounded record/union disclosure controls; the bilingual long-content test
now alternates both kinds. The paired synthetic examples remain external and
opt-in; no format-specific application branch was added. `app.rs` stays 81 lines.

Validation adds 22 core integration tests spanning graph/cache/depth limits,
max extent and zero-sized storage, all-view reads, arrays and following fields,
selected scalar/composite writes, preserved tails, invalid/ambiguous writes,
read-only and write-without-read grants, byte/value/work limits, imports and
source provenance, frame watches, exact template stepping, stale plans and
paired examples. Workspace tests pass with the explicitly excluded live registry
roundtrip; the desktop suite reports 329 passed and one optional benchmark
ignored. Strict all-target Clippy and formatting pass. Initial parallel gates
reported Windows commit/page-file exhaustion (OS error 1455) and MSVC LNK1102;
the same checks passed with Cargo `--jobs 1`. No page-file, toolchain or cache
cleanup workaround was applied.

Both release builds and their blank/file-argument GUI smoke checks pass. All 12
English/Chinese normal/compact script, debugger and template screenshots were
inspected in `artifacts/named-union-release/`. Overlapping field highlighting is
correct and script action footers remain visible inside bounded windows. The
compact structure pane's metadata header still crowds the field list; header
compaction remains a concrete UX follow-up rather than a completed claim.
The dist release SHA-256 is
`359035BA23978FA058B992A3F6A1B4E58704F347C9BAC048C8E8DBFAB1423EDF`.

The live registry test is excluded for a stronger reason than filesystem sandbox
access: source inspection shows that registering `.fobtest` also rewrites the
production `FreeOrBit.BinaryFile` ProgID and `Applications/freeorbit.exe` command.
A read-only check found an existing shared registration on this profile. No
association was mutated in this batch. This test needs a truly isolated registry
backend before safe local execution; its extension-only cleanup is insufficient.
Namespaces, richer programmable layouts, `.bt` compatibility, remaining UI/
architecture refinements and MCP transport are still open; the goal stays active.

## Bounded structure headers and isolated association policy

The structure pane's `header.rs` owns primary actions, the wrapped source summary,
filtering, the compact sort selector and the secondary options popup.
`diagnostics.rs` owns concise status and full diagnostic presentation; `view.rs`
now composes those parts and owns the field-tree/edit event loop. Zero counts
no longer produce error-colored multi-row banners. Source names wrap inside a
bounded summary rather than widening or indefinitely lengthening the dock.
Template library, Add folder, Clear, source identity/path, matcher warnings and
diagnostics remain available in a bounded scrolling More popup. Its open state
is independent of egui's memory popup slot, so opening the nested library combo
does not close its containing panel. The filter always reserves its clear
control, including the frame where the first character is entered. Field-list
height uses the actual visible clip as well as available space, because an outer
dock ScrollArea can otherwise report infinite content height.

Windows integration is split into `imp/registry.rs` (RAII and bounded native
value IO), `imp/associations.rs` (root-scoped policy and production adapters), and
`imp.rs` (elevation/token privileges). Existing public integration functions are
unchanged. Registry reads cap values at 64 KiB, preserve native type/raw bytes
for backup, and reject malformed UTF-16 strings before changing registration.
Extensions reject control/NUL characters; executable paths reject empty/NUL
inputs before IO. Case-insensitive ProgID ownership matches Windows key names.
Repeated registration retains the original backup, while explicit registration
after a detected external takeover captures the new owner. Removal restores a
backup only while the observed current default is still ours. It removes only
our backup/default and uses empty-key deletion, preserving unrelated values and
children rather than recursively erasing the extension. This is not a registry
transaction or an atomic compare-and-swap against concurrent external writers.

Native roundtrip tests now borrow two handles rooted inside unique volatile
`HKCU\Software\FreeOrBit\Tests\Registry\<pid>-<time>-<counter>` scopes. Creating a
scope must report a newly created key before ownership is claimed. All extension,
shared ProgID, Applications and Open With writes resolve relative to that scope;
shell notification is disabled. No global predefined-key override is used.
RAII closes handles and deletes only the exact owned scope, including during
unwinding. The former external production-root roundtrip has moved beside the
private policy; only fail-before-IO public-input checks remain in the integration
test file. Real existing associations are neither repaired nor removed by tests.

New interaction tests cover English/Chinese 164/240/340-point docks with valid
long names and diagnostics, preserved field space, primary/secondary actions,
nested library selection, all five sort orders, filter clearing and first-frame
typing without width growth. Native coverage includes ownership restoration,
idempotence, absent/default/empty-key distinctions, added metadata, raw value
types, invalid/oversized data, independent extensions, concurrent scopes, unwind
cleanup, and read-only before/after checks of existing production registrations.
The first real 800x600 release capture exposed a gap in the initial headless
tests: application-theme padding made the text toolbar consume three rows and
the filter-clear button exceed its reserved width. The tests now configure the
actual application fonts/theme, including published script fields, and cover
164/240/340-point docks. Narrow toolbars use four existing-style vector icon
buttons with accessible labels/tooltips, and a dedicated click test checks all
four hit targets. The clear button's local padding is bounded. Template/Script
tabs stay short, while the source summary retains the full read-only label.
The script-panel screenshot scenario no longer covers its subject with the
script editor window. `app.rs` remains 81 physical lines. Full validation results
follow below.

Final-source `cargo test --workspace --all-targets --jobs 1 --quiet` passes
875 tests across 37 suites, with zero failures or filtered tests and one existing
optional desktop benchmark ignored. Desktop results are 336 passed/one ignored;
Windows unit results are 30 passed, including 18 isolated association tests.
Seven new header/interaction tests pass with the real application fonts/theme.
`cargo clippy --workspace --all-targets --all-features --jobs 1 --quiet -- -D warnings`
also passes. Registry roundtrips are no longer excluded. Production registration
values remain unchanged and the isolated test parent has zero remaining scopes.

Both final release/dist builds pass, as do their blank-start and file-argument
GUI smoke checks. All 20 final English/Chinese normal/800x600 captures were
inspected in `artifacts/structure-header-isolated-registry-final/`, covering
built-in PE structures, published script structures, packed records, flags and
overlapping unions. The narrow toolbar occupies one row and the field viewport
remains usable with its own scrollbar. The first-pass captures are retained in
`artifacts/structure-header-isolated-registry/` as evidence of the theme mismatch
that was caught and corrected. Formatting and `git diff --check` pass.

The delivered `dist/release/freeorbit.exe` is 19,293,184 bytes; SHA-256:
`3BC365A06F89C833C62B438E2CE62D03343CE877BEFD98E00BDC380603F5FB14`.
This closes the compact-header and unsafe-registry-test follow-ups, not the full
goal. Richer programmable layouts, namespaced packages, `.bt` compatibility,
remaining architecture/UX refinement and MCP transport remain separate open work.

## Lexically scoped library aliases

Static imports now support `import "path.fobscript" as Namespace` and qualified
references through `Namespace::Symbol`. Plain imports retain their containing
scope and preserve the old global behavior at the root. Short library symbols
resolve only in their lexical scope; an explicit leading `::` selects a root
reference. This avoids accidental capture of unrelated root functions/types.
No source-text substitution changes locals, record keys or literal strings.

`name_scope.rs` owns bounded qualification, reused by the named-type registry,
compiler, runtime and debugger observations. Shared JSON type catalogs accept
canonical qualified names; members remain simple identifiers. Type declarations
bind references once, including forward and nested aliases; typed reads, scalar
publications, selected union writes and pure sizeof/offsetof/flag_info queries
resolve with the current scope. Instructions borrow namespace strings from the
linked source map instead of allocating a long prefix per source line. `app.rs`
remains 81 physical lines.

`script/modules.rs` is now a small facade over import discovery/library policy,
instance graph linking, and source/provenance mapping. The linker deduplicates
(physical path, namespace) instances while result module lists deduplicate paths.
Aliasing one file twice produces distinct symbols; rebinding one scope to another
file fails. Physical cycles, cached-depth paths, 32 provided files, 16 import/
namespace levels, 128 expanded edges and ordinary function/type budgets remain
enforced. Original and expanded source text respect the requested source cap;
mapping metadata has an independent 64 KiB ceiling, preserving valid small
source limits without permitting namespace expansion to become unbounded.

Pause/frame DTOs add an optional namespace string, empty/omitted for the root.
Pure watches use the selected frame's namespace rather than a global fallback.
File/line breakpoints map to every alias instance under a bounded internal
expansion; the public 64-location input limit is unchanged. Source files and
original one-based lines remain intact, while call-frame names are qualified.
The desktop displays the watch namespace using wrapped text. No imported source
grants IO, editing rights, native handles, dynamic loading or an MCP transport.

The external namespaced record example includes two same-named Header/read_record
libraries and a shared declaration file. Synthetic bytes 01 02 03 yield 513 and
258; the paired JSON template has the identical compiled type catalog. Core tests
cover declaration collisions, alias reuse, nested/plain imports, explicit root
references, literal preservation, metadata graph/depth/cycle limits, expansion
budgets, no-read writes/read-only denial, stale plans, real frame watches, JSON
roundtrips and physical breakpoint expansion. Desktop tests use the actual loader
and worker and stress long namespace labels under both language themes.

Verification for this batch: formatting, strict all-target/all-feature Clippy and
all workspace targets pass (896 passed, one existing optional manual benchmark
ignored). Both release output directories build and pass blank/file-argument GUI
smoke checks. All twelve English/Chinese normal/800x600 captures in
`artifacts/namespaced-libraries-release/` were inspected, covering script preview,
library debugging and the paired JSON type views. Wrapped scope/type labels,
scrolling content and fixed action footers remain within their windows.
The dist executable is 19,333,632 bytes; SHA-256:
`1D6DEB08D6B766D7EE9E8B2A5244910902D2DC9081CE43CDAC82EBDDC36D8713`.
This closes lexical library namespaces, not richer programmable layouts or the
full goal; `.bt` compatibility and MCP transport are still not implemented.

## Runtime-sized composite field observations

`script/fields.rs` now coordinates script field declarations, keeping command
dispatch out of the interpreter's orchestration. Scalar/text reads retain the
established publication engine and budgets. A composite `field NAME TYPE` or
`field_array NAME ELEMENT COUNT_EXPR` resolves the current lexical type, checks
value/layout and remaining expanded-node limits, then reads one complete packed
storage range against the overlay. Runtime array counts accept complete checked
expressions; they do not mutate the compiled type registry.

`type_codec` shares its decoder and retained-value meter between static layouts
and runtime arrays. `fields/observation.rs` is an IO-free projection from those
owned values and shared layouts to exact nested range observations. It preserves
declared record order, full union extent and overlapping members, fixed-array
alias names, flag labels and qualified types. Containers/paths and publications
charge the same cumulative result meter; runtime containers also include their
surrounding script groups in the depth limit. Scalar leaves remain read-only,
without JSON edit dtype/display metadata. A field array is one debugger statement,
not a new per-child stepping protocol.

Preview/apply, cancellation, stale binding checks, frame watches and structured
read-only analysis consume these ordinary results without a second execution
path or extra capability. Imported declarations and the main app composition root
are unchanged; `app.rs` remains 81 physical lines. The paired external synthetic
`dynamic-record-array` script/JSON example reads a count byte and two packed
records, including flags and overlapping union/byte-array views. JSON's counted
wrapper includes its prefix; item ranges/type catalogs match the script.

This increment follows expression-sized array functionality described in the
[010 Editor manual](https://www.sweetscape.com/010editor/manual/ArraysDuplicates.htm),
without claiming its syntax, duplicate declarations or lazy large-array engine.
Variable-length records can still be generated by functions/groups/repeats; named
types here remain fixed layouts. No format-specific application branch, native
IO grant, MCP transport or unrestricted `.bt` execution is added.

Release GUI acceptance covers all twelve English/Chinese normal/800x600 captures
in `artifacts/dynamic-record-arrays-release/`: script preview, a real pause after
the array declaration, and the paired JSON range tree. The generated array keeps
its own byte extent, overlapping views remain navigable, narrow type/flag labels
wrap, vertical content scrolls and action footers stay inside their windows.
Both dist blank-start and file-argument smoke checks pass. The dist executable
is 19,357,184 bytes; SHA-256:
`E92507FFCA5A3AF57FC6459B3CB3179525BB030EC5DDE6FA9F3254A8857BC10A`.

The final source passes formatting, strict workspace all-target/all-feature
Clippy and all workspace targets: 913 passed across 39 suites, one existing
optional manual benchmark ignored, no failures or filtered targets. Fifteen
core layout tests and two desktop loader/worker/debug/UI tests cover this
increment. Coverage includes pre-IO shared node rejection, retained metadata,
zero backend calls for empty layouts, checked counts, record order, union/array
stride, aliases/namespaces, read denial, read limits, stale apply, atomic Undo,
inactive branches, pause cancellation, pure watches, nonfinite float observations
and structured read-only JSON roundtrips. No native association tests are skipped.

The matching ordinary `target/release` build and its blank/file-argument GUI
smoke checks also pass. This closes the composite-field/runtime-array batch, not
the overall goal: parameterized variable-size named layouts, larger lazy views,
further architecture/UX refinement and `.bt` compatibility remain open.

## Parameterized executable layouts and captured field values

`layout NAME [PARAMETERS...]` / `endlayout` declares a callable binary layout;
`field_layout NAME LAYOUT [ARGUMENTS...]` instantiates an implicit named range
group and returns an owned record made only of observed fields. Dynamic lengths,
conditions, loops, normal functions, nested layout calls and bare early return
all use the ordinary interpreter. Parameters, computed locals and publications
do not become members. `array` / `endarray` groups retain ordered, independently
sized entries and keep an array value even for zero/one items. Ordinary captured
record duplicate names become arrays without flattening existing arrays.

`program/callables.rs` owns callable declaration/arity/kind checks and shares the
64-definition/eight-parameter limits between functions and layouts. The compiler
keeps executable layouts separate from fixed packed `types`; field/layout calls
cannot accidentally resolve the wrong callable kind. Matching end markers and
bare-layout-return rules are checked even in inactive code. Imported layout
bodies remain declaration-only until explicitly instantiated.

`control_flow/calls.rs` owns local-scope entry, return continuations and frame
observations. The outer flow engine now handles conditions/loops and delegates
call stack work, including layout enter/finish transitions. Into/Over/Out and
physical library breakpoints use the same stack depth and lexical namespace
machinery as value functions. Layout return first closes only callee-open groups,
then transfers the captured record into the restored caller scope.

`layout_values.rs` owns field-only record/array capture. Each open captured group
uses a `Variables::scope()` sharing the caller/callee retained-value meter; this
is not an independent per-instance value cache. Closing a group validates its
bounded record/array before its scope's charge is released and the parent/caller
retains it. Bounded transient copies are not serialized execution authority.
The result tree and typed captured values intentionally have separate meters;
implicit layout roots and groups still share all result count/metadata limits.
`PublishedResults` coordinates capture with range-group unwind, while the flow
engine remains document-independent and the field decoder keeps IO ownership.

Outside executable layouts, array groups remain read-only range grouping like
ordinary structs, without adding implicit locals. A layout always needs the
host's byte-read grant, including empty bodies; body edits still need the normal
overlay-edit grant. Preview/apply, atomic one-Undo commit, freshness fences,
cancellation and structured read-only results need no new protocol or authority.
The external `examples/scripts/layouts/` fixture parses entries of seven and
five bytes using versioned/conditional fields, with no application format branch.
The existing desktop range-tree/watches UI consumes the same DTOs. `app.rs`
remains 81 physical lines.

This adds a programmable counterpart to fixed packed records, following the
parameter/control-flow capabilities in the [010 Editor struct manual](https://www.sweetscape.com/010editor/manual/Structs.htm).
It does not add `.bt` syntax, parameterized unions, lazy/on-demand instances,
fixed-size introspection for dynamic layouts or an MCP transport.

The final source passes formatting, strict workspace all-target/all-feature
Clippy and the complete unfiltered workspace/all-target test run: 934 passed
across 40 suites, one existing optional manual benchmark ignored, no failures.
Nineteen new core tests cover variable-size/versioned entries, stable empty/single
array shape, duplicate array-valued members, function-emitted fields, early-return
and loop-group unwind, namespace hygiene, malformed declarations/arity/kind,
declaration-only imports, shared call/statement/definition/node/metadata/value
budgets, permission/access limits, stale apply, atomic Undo, cancellation,
Into/Over/Out with inner breakpoints, selected-frame watches and structured JSON
roundtrips. Two new desktop tests cover real file loading, worker preview/apply,
library pauses and bilingual real-theme compact-window width bounds.

The final dist build passes both blank-start and file-argument GUI smoke tests.
All twelve English/Chinese normal/800x600 screenshots in
`artifacts/parameterized-layouts-release/` were inspected: preview values are
One/Two/100, the real library pause shows Wire::Entry at physical line 9 and three
frames, and the main script-results tree retains the independently sized entries.
The script window content scrolls and its action footer remains in bounds.
The dist executable is 19,388,416 bytes; SHA-256:
`381B55CAC4A2163AC626E9256AA8DABACC04F81BE3C26887B6BED04E8748213F`.
The existing narrow Inspector property-key clipping remains a generic UX
follow-up, rather than evidence that every presentation issue is closed.

The matching ordinary release build also passes blank-start and file-argument
GUI smoke checks, closing the parameterized-layout increment's build gates.

## Shared property geometry and on-demand packed-array boundary

`ui/property_table.rs` now measures both cells with native bounded text galleys.
Word-aware wrapping preserves original text, handles unbroken digests and actual
CJK fallback glyph metrics, and derives row height from the taller cell. Both
cells are top-aligned with the same padding, rather than clipping labels or
manually injecting newlines based on a guessed monospace character width.
The Inspector, hash and static-analysis property tables share this implementation;
there are no per-window width exceptions. Copy still uses the unmodified value.
Geometry tests use real fonts because egui's lightweight test helper deliberately
installs empty fonts. Regression coverage includes both measured cells in narrow
English/Chinese panels, newlines, digests, single/empty columns and real pointer
right-click clipboard output.

`script/packed_array.rs` owns a compiled, non-deserializable `PackedArrayView` and
transport-safe layout/descriptor/page DTOs. Metadata-only open compiles the shared
packed type graph and checks the complete source extent without element
allocation or IO. u64 array counts and indexes are independent of owned-value
array limits. Reading a page computes the exact fixed stride, checks page limits
before IO, rejects unavailable/short data, uses the existing array decoder and
rechecks cancellation/source freshness. Host-compiled views can serve repeated
pages without recompiling metadata. Stateless requests use the same path after
checking their process-local binding against the host-selected view.

The structured-analysis version-1 tagged operation set gains
`read_packed_array_page`, with a `packed_array_page` response. The host still
chooses the source; the operation requires READ and never grants writes, source
discovery, native handles, deserialized-plan commits or MCP transport. Each page
has 1..128 requested items, at most 256 value nodes/64 KiB source bytes, plus
the decoder's shared 64 KiB retained-value and 32-level limits. A page that
exceeds a budget fails rather than silently truncating. The final page may be
shorter; an empty terminal/zero-stride page does no backend read.

The external `examples/packed-array/` fixture and `packed_array_page` core example
exercise this API against a real host-selected streaming file. This boundary is
not yet connected to desktop lazy-tree expansion or owned `field_array` locals.
Variable-size layouts require real indexing/checkpoints; no first-item stride is
inferred. Full `.bt` compatibility, parameterized unions, desktop lazy views and
the wider architecture/UX goal remain open.

The final source passes formatting, strict workspace all-target/all-feature
Clippy and the full unfiltered workspace/all-target test run: 953 passed across
42 suites, one existing optional manual benchmark ignored, no failures. Fourteen
packed-array tests cover metadata-only open for trillion-item views, exact tail
and page-boundary IO, u64 overflow/endpoints, zero-byte layouts, packed
aliases/unions/enums/flags/nonfinite floats, unused malformed types, per-page
node and retained-value budgets, document identity/revisions, source generation,
snapshot freshness, cancellation, short/unreadable reads and structured read-only
JSON roundtrips. Six shared-property tests cover actual font geometry and pointer
clipboard behavior; the existing application row test now also uses real fonts.
The executable example against the new dist file returns sixteen values with
32 bytes read and `next_start: 4016`, without editing its source.

On 2026-11-03 the final dist build passes blank-start and file-argument GUI smoke
checks. All eleven images in `artifacts/packed-array-property-release/` were
inspected: English/Chinese normal and 800x600 structure/Inspector views,
checksum panels, normal/compact real-file static-analysis overviews and the
Chinese narrow case. Long labels remain complete by wrapping; words wrap at
boundaries when possible, with character breaks only when a word cannot fit.
Paths/digests stay within their columns and vertical overflow uses panel scroll.
This is not a claim that every narrow-layout presentation issue is finished.
The capture script's formerly empty narrow static-analysis fixture now actually
opens the selected file, and a language-neutral compact case covers both languages.
The dist executable is 19,384,832 bytes; SHA-256:
`39B747F2E8D6915A95A8F7C6BE682BD3D9D54E9000D8B52F1E8FB0BA9FD07C86`.

The ordinary `target/release` build and its blank/file-argument GUI smoke checks
also pass. This closes the shared-property/packed-page increment's verification,
not the overall goal. Desktop on-demand tree integration and variable-layout
indexing/checkpoints remain substantive follow-up work; `app.rs` is unchanged.

## Installed JSON on-demand arrays and desktop page ownership

JSON `paged_array` declarations now connect the fixed-layout core page API to
the installed-template Structure tree. Declaration compilation resolves stride
through the existing named type catalog, ignoring caller-supplied Rust caches;
count is u64 with an optional parent-relative unsigned/expression source. Static
span arithmetic remains checked, but estimates charge one node and only actual
metadata-source reads, not all deferred items or their byte extents. The new
`parser/paging.rs` owns these metadata-only declarations outside the large parser
dispatch. An initial parse fingerprint prevents a refresh during count IO from
blessing old metadata with a newer source generation.

`StructureAnalysis.paged_arrays` is a default/skip-empty map of field paths to
descriptors; legacy serialized analyses remain unchanged. It does not duplicate
the type catalog for every array. Result estimates include descriptor storage,
and rejected parents cannot leave orphan descriptors. Published path collisions
(for example a dotted ID versus nested fields) remove ambiguous descriptors and
emit diagnostics instead of routing a page to the wrong field. No-array parses
skip this extra traversal. Complete array declaration status validates the range,
not every still-unread element.

`script/packed_array/fields.rs` reuses the existing page decoder and IO-free
field observer to project original indexes and absolute ranges. It enables
scalar dtype metadata for the ordinary template editing flow without adding an
edit endpoint or making returned DTOs commit authority. Type references follow
the shared catalog's 2304-byte bound; field paths have a bounded 8192-byte input
and still share the observation metadata budget.

`tools/structure_pages.rs` owns a replaceable typed background task and pending
target. The small application action adapter chooses an immutable snapshot and
stable owner, while the job router consumes results independently of active tab
indexes. Queue failure preserves existing work; supersession retires old tasks
and clears the old document's pending UI. Targets carry owner, document binding,
template generation, request ticket, array descriptor and requested page. Closing
or replacing a tab cannot install its result elsewhere. No native handles or
source-write permission are acquired.

`ui/panels/structure/paging.rs` owns the per-document page state and eight-page
cache; each array retains only one loaded page. Accepting a replacement swaps its
children rather than appending indefinitely; eviction drops old children but
retains all declarations. View controls live separately in `paging/view.rs` and
return commands. Decimal/hex indexes use u64 text parsing, never a floating-point
drag range. Desktop page size is visibly adjusted to the 256-node cap for complex
elements; other exhausted budgets are explicit errors. A single element must
still fit bounded owned-value/tree budgets.

Structure cache identity now includes the full document/source binding, not only
a revision number. Scalar edits invalidate byte analysis without changing the
template generation or losing page anchors; reanalysis can reload the same page
under a fresh binding. Indexed ancestor reveal handles `[index]` paths, without
expanding similarly prefixed unrelated fields. Scalar/bit-slice editor drafts
strip display labels only when the numeric prefix passes the storage encoder;
copied/observed display text remains unchanged.

The pager uses the common `bounded_panel_scroll` primitive, which adds a height
limit to the existing hard-width panel body. Ordinary `panel_scroll` delegates
to the same implementation with its prior unbounded-height preference. This
avoids a separate width exception and keeps long diagnostic/paging controls
inside the pane while reserving tree space. Filtering explicitly searches only
loaded pages. Synthetic screenshot scenarios use the external
`templates/paged-word-array.json` and the real worker/controller flow, not seeded
page results or built-in format parsers. `app.rs` remains unchanged.

Compact screenshot acceptance found that an always-visible scrollable form still
displaced too many tree rows. The main pager now contains only its exact loaded
range, accessible previous/next arrow buttons and Pages…. First/Last, index,
page size, detailed errors and the filter notice live in a bounded floating
popup. Finite-height sections shrink to their contents while legacy infinite
panels retain their previous fill behavior. Last-page geometry uses the fitted
node-budget page size before calculating the tail index, including for an
unloaded complex element. Starting a request expands its array; completing one
does not override a subsequent collapse or move focus to another selected array.
An existing selected leaf is revealed when it belongs to the newly loaded page.

This installed-template milestone did not yet cover draft-preview lazy trees
(added below), variable-size layout indexing/checkpoints, lazy script-local
values, parameterized unions, full `.bt` compatibility or an MCP transport.
The overall goal remains active.

## Draft preview tree paging and read-only destinations

Draft analysis now returns its compiled template alongside the bounded analysis,
so subsequent pages reuse the worker's type catalog instead of recompiling JSON
on the UI thread or borrowing the installed template's types. The JSON editor
keeps a separate boxed `StructurePanelState` for this read-only tree. This reuses
page sizing, worker requests, cache eviction, array selection and stale-result
validation; it does not duplicate the installed controller or add edit authority.
The contained view never opens another template editor.

`PageDestination` distinguishes the installed tree from a unique draft lifetime.
It accompanies actions, pending targets and completions, but is not a core/wire
schema change. The application adapter resolves the live destination before
dispatch, supersession and publication. A closed/applied/reopened draft never
falls back to the installed tree, even for identical JSON and field paths.
Document instance/revision/source binding and exact source-text fences remain
required. Cross-tab results still use the originating stable session owner.

The draft tree has a separate read-only renderer under
`template_editor/preview_tree.rs`: expansion, filtering of loaded fields, exact
page navigation, version-checked byte location and full path/value copying.
There are no inline/dialog edits or writes in its menus. All bounded parsed
fields and diagnostics are scrollable instead of truncating the presentation
to 20 fields/8 diagnostics. Preview success prioritizes results and folds source
JSON; editing it clears the entire preview/page state. Completed debug results
use the same tree; paused watches/stepping do not gain a new deferred-item protocol.

Compact screenshot inspection exposed a clipped selected field and excessive
preview chrome. Compact reveals use the target row's measured position and its
own scroll viewport/offset, not a shared relative scroll target. They retry
through three layout passes while scrollbars/wrapping settle, not as permanent
cursor following. Pager captions share a wrapped row
with their buttons when space permits. Preview rows use the existing painted
disclosure primitive rather than relying on a font-specific triangle glyph.
`app.rs` remains 81 lines; no new dependencies or native permissions are added.

Source verification for the draft-tree increment passes formatting, strict
workspace/all-target/all-feature Clippy and all-target workspace tests:
986 passed, zero failed, one pre-existing ignored benchmark across 43 suites.
Eight added desktop regressions cover real worker/router draft tail pages,
cross-tab publication without installed-template mutation, apply/edit/document
replacement fences, identical-source reopening, installed/draft supersession,
source edits before the next frame, bilingual narrow views, selected field
visibility and real wheel/pointer navigation to a field beyond the former
20-field presentation cap. These are desktop tests of the shared core, not a
claim of variable-layout indexing or `.bt` compatibility.

The final dist build passes both blank and file-argument GUI smoke checks.
All 16 release captures under `artifacts/draft-array-release/{en,zh}/` were
inspected: installed first/tail pages, read-only draft pages and the existing
sequential-template preview at normal/compact sizes. Compact installed pages
keep the selected name/value visible; draft pages expose the first scalar and
keep footer actions inside the viewport. The executable is 19,604,480 bytes;
SHA-256: `A2C4F0FB0431B252700331BBBA1EF8A7C972A3734F3E232FD4F6449A04049B25`.

The ordinary `target/release` build also passes both GUI smoke checks. A real-file
CLI page against the final dist executable reads exactly 32 bytes for 16 Word
records at index 4000 and returns next index 4016. This closes this increment,
not the overall goal: variable-size layout indexing/checkpoints, lazy script
values, parameterized unions and `.bt` compatibility remain substantive work;
MCP transport is still not implemented.

## Variable-layout array index foundation

`script/layout_array` adds a host-owned index for independent programmable
`layout` instances. It reuses the existing linker, callable/type validation,
locals/captured-value budgets and interpreter; it is not another binary-format
parser. Definition/source/module inputs are immutable after open. Each index
gets a distinct process-local ID and retains its original document/source
binding. Requests echo those freshness fences, but cannot select a source,
import checkpoint offsets, edit bytes or restore a fake serialized index.

`runtime::execute_prepared_program` accepts an explicit execution seed containing
the entry binding, cursor and bounded initial typed values. Ordinary scripts
still use the existing entry points; array batches compile their linked program
once and reuse it for every record. The seed prevents compilation/setup from
blessing a newer document revision. Record instances have isolated locals and
fixed parameters plus an optional original u64 index. No mutable cross-record
state or unbounded lazy script-owned value is implied.

The record ByteView wrapper preserves absolute addresses and source identity,
rejects reads before the record boundary, checks availability before copying
bytes, counts actual returned bytes and records the highest read end. Final
cursor/field extents must cover those reads and cannot extend outside the view.
This allows local overlaps and alignment/padding, not external pointer payloads
as if they were sequential record lengths. Zero-byte records work without IO.
Result values and `items[INDEX]` field trees are read-only observations.

Private checkpoints store verified `(index, offset)` boundaries every 64 records
and at requested/resume boundaries. The 256-entry cap retains the origin, known
end and current boundary while evicting old intermediate entries. Seeking uses
the closest retained boundary, with at most 256 record attempts, 1,000 cumulative
statements and 1 MiB source reads per operation. A `seeking` response is resumed
with the same request; a partial page explicitly reports `budget_exhausted` and
`next_start`. Page output is capped at 128 requested items, 256 field nodes and
64 KiB for the entire serialized response. Interrupted records restart at their
start, and a single record that cannot fit a fresh budget fails rather than
yielding forever. All cache changes are committed only after successful final
binding/cancellation/result-size checks; failed operations publish no partial
items or new checkpoint state.

`execute_layout_array_read` adds the host READ-capability gate without changing
the existing stateless structured-analysis wire enum or creating an MCP server.
A future transport must own the index registry, source selection, lifetime/count
limits and scheduling. A stateless endpoint accepting caller checkpoint offsets
would defeat these invariants and is deliberately not introduced.

`examples/layout-array` and the `layout_array_page` executable are an external,
synthetic host workflow. This definition JSON is not a schema-v1 template kind,
and the desktop does not yet provide a variable-index browser. Installed/draft
fixed `paged_array` UI and ordinary owned script limits remain unchanged.

Source acceptance passes formatting, strict all-target/all-feature workspace
Clippy and 1,007 workspace tests, with zero failures and one pre-existing ignored
benchmark across 45 suites. Twenty integration tests plus one internal seed test
cover variable extents/paths/typed values, bounded seeking and partial retry,
cached tail reads, cumulative statement/byte limits, JSON/node limits, private
checkpoint eviction, metadata-only/empty layouts, sparse/short reads, refresh and
cancellation, same-source document replacement, frozen arguments/definitions,
index-lifetime fences, denied writes/session/region inspection, exact large u64
offsets/alignment and original module diagnostics. Existing desktop script,
layout/module/call-stack debugger and template/page tests also remain green.

## Desktop variable-layout paging

Top-level schema-v1 `layout_array` fields now carry a reusable
`LayoutArrayProgram` plus a bounded count source. Compilation checks the linked
declaration-only program and typed arguments without executing records. Parsing
publishes version-bound `LayoutArrayDeclaration` metadata, not a fabricated
stride/extent or an eagerly materialized array. These fields currently require
absolute top-level placement: nested unknown extents cannot be used to advance
sequence cursors or reserve parent ranges. Existing fixed `paged_array` semantics
and editable scalar pages are unchanged. The external opt-in example is
`templates/layout-record-array.json`, paired with `examples/layout-array/data.txt`.

`tools/structure_pages` owns typed packed/layout requests, one replaceable task
and a worker adapter; its DTOs and IO are separated into `model` and `worker`.
`structure/paging` owns publication/version/ticket fences, while `state`,
`request` and `view` own bounded view state, validation and presentation. A view
allocates at most eight private index handles, independently of its eight-page
field cache. Each handle stores an optional core index behind a worker-only
mutex. The UI never acquires it or parses records; cancellation/supersession
cannot expose checkpoints to JSON. Index handles disappear with invalidated
document/template/draft state. No application-wide source/index registry is
introduced, and `app.rs` remains 81 physical lines.

A cold seek schedules one bounded core batch at a time. The visible pager
continues `seeking` requests on later frames, shows exact integer progress and
offers Pause/Resume. A hidden tree does not schedule further batches. Pausing
cancels the owned task and clears its publication ticket; even an already
finished result cannot repopulate the page afterward. Partial pages advance by
the actual returned index, including after rebased field-path output budgets.
The root remains explicitly unknown-extent until the core verifies the end.
Variable pages retain at most 64 actual previous-page anchors per cached array;
Previous unwinds that history instead of subtracting a requested size from a
budget-shortened page. A direct index jump resets that history; First/index
navigation remains available without inventing an earlier page boundary.
Record observations are read-only in installed and draft trees. Installed/draft
requests retain separate identities and reuse the existing originating-session
router; draft browsing never installs its template or changes document Undo.

This is desktop integration of independent executable records, not nested
unknown-extent parsing, cross-record mutable state, lazy script-local values,
parameterized unions, `.bt` compatibility or an MCP server. Those remain work
toward the full active goal.

Source acceptance for desktop variable-layout paging passes formatting, strict
workspace/all-target/all-feature Clippy and 1,021 workspace tests: zero failures,
one pre-existing ignored benchmark across 46 suites. Six core tests cover
metadata-only u64-max declarations, the external example's exact variable ranges,
count/pointer sources, unknown-extent placement, invalid programs/authority and
orphan metadata rejection. Eight desktop regressions cover real worker pages,
private checkpoint reuse, bounded cold-tail seeking, partial-page next indexes,
real pointer Pause/Resume, cancellation publication fences, document/template
index replacement, bilingual narrow panels and cross-tab draft routing without
installed-template mutation.

The final dist executable passes blank and file-argument startup smokes. All 12
English/Simplified-Chinese captures under
`artifacts/desktop-layout-release/{en,zh}/` were inspected: executable-array
pages, compact exact-tail selection, compact read-only draft pages, existing
packed tail pages and function/layout debugger regressions. Selected compact
names/values and preview/debug footer actions remain inside their viewports.
The executable is 19,921,408 bytes; SHA-256:
`325C06A92BBD569470440C42D1A852688B8C957FC11604F96551E66BC5148809`.
The release `layout_array_page` CLI also passes the external fixture in four
bounded batches, with exact tail offsets 16/19, end offset 24 and eight final
source bytes read. Its 1,301,504-byte executable has SHA-256:
`CA8771566CA50CFEFF1FA31BF57D2FE6AFA612D4866F49F1DAE031CD331C489F`.

The ordinary `target/release/freeorbit.exe` build also passes blank and
file-argument startup smokes. Its size is 19,921,408 bytes and SHA-256 is
`11ACB45EE1FD1614AD33E7719E1D5B778032A56BF92553BF5F03590C0E0B764D`.
This closes the desktop top-level layout paging increment; it does not close
the programmable-template and scripting parity goal.

## Parameterized overlapping layouts

`union_layout` is a callable layout kind, not a second interpreter or a
packed-type declaration. It compiles direct, uniquely named `view` calls
with ordinary argument/namespace validation. Those calls use existing
layout scopes and captured-field values. Ordinary `field_layout` resolves
both kinds, so the same union can be nested in another callable or be the
entry of a JSON `layout_array`; no wire or template schema change is needed.

The generated-structure builder tracks each view's opening offset and
furthest cursor. Closing a view publishes its exact range and restores the
origin for its sibling. Closing the outer union moves the cursor to the
maximum member end. A group may be both a nested union and a member, in
which case it publishes the full range and restores its enclosing origin.
Previously reached positions survive rewinds and early returns; moving
before the view origin is rejected. Captures remain read-only, and each
actual read still consumes the shared byte budget. No new host authority,
dependency, or logic in `app.rs` is needed.

The external `examples/scripts/unions` fixture and
`templates/layout-union-array.json` expose overlapping raw/text/leading
views of variable-size records, with no format-specific application logic.
This closes executable parameterized unions, not nested on-demand
extent dependencies, cross-record mutable state, lazy script-local values,
`.bt` compatibility or an MCP server.

Source acceptance passed formatting, strict workspace/all-target/all-feature
Clippy, and 1,031 tests (zero failures, one pre-existing ignored benchmark)
across 47 suites. Nine core regressions cover namespaced views, isolated
scopes, zero-length members, nested high-water geometry and early return,
ordinary group rewind preservation, malformed declarations, access charging,
indexed record boundaries, debugger views and structured read-only transport.
One desktop regression runs the real page worker/router against the external
union JSON template and checks exact read-only field ranges.

The updated dist build passes blank and file-argument startup checks. The four
English/Simplified-Chinese captures under `artifacts/script-union-release`
were inspected: selected text and leading-byte fields resolve to the same
offset, the trailer remains at the following byte, and compact draft preview
shows the verified eight-byte indexed extent with bounded scrolling and visible
footer actions. The 19,934,208-byte release executable has SHA-256
`039D83B88A5031884D6D76CB9B578A9AF4596EC2F253FB3D0C0F30303AA5A092`.

## Explicit state across executable array records

The optional `carry` declaration supplies a tagged seed and qualified
three-argument reducer. The layout sees its incoming value as an ordinary
parameter; caller/callee locals still do not escape their scopes. The host
generates a terminal reducer call after the layout, resolves its root source
location in the linked program, and enters a transitive value-only phase.
An explicit assignment implementation has no ByteView, cursor or environment.
Only ordinary calls, value expressions and bounded flow are allowed in that
phase, so even imported helpers cannot perform read/write or publication.
Both phases consume the same statement and retained-value budgets.

The private checkpoint cache stores immutable offset/state pairs. A staged
batch clones shared state handles rather than deep-copying every checkpoint.
Per-state charge is at most 8 KiB and retained checkpoint state charge is
at most 128 KiB, in addition to the existing 256-boundary limit. Eviction
preserves the origin, known end and current resumable boundary. Decoder or
reducer errors, stale/cancelled work and rejected page candidates cannot publish
unaccepted state or advance its paired offset. Existing request DTOs and
capability gates remain unchanged; only the declarative seed is serializable.

Desktop paging, draft previews and the host CLI share this execution path.
The bounded Pages popup explains replay for stateful arrays. The executable
array capture fixtures now live in `app/ui_scenarios/layout_pages.rs` rather
than adding branches to the main scenario table. `app.rs` remains unchanged.
The opt-in example uses `templates/layout-carry-array.json` and
`examples/layout-array/carry`; no format-specific parsing is built in.

Source acceptance passed formatting, strict workspace/all-target/all-feature
Clippy and 1,041 tests across 48 suites, with zero failures and one pre-existing
ignored benchmark. Nine core tests cover exact cold-seek/backward replay,
interrupted and rejected candidate rollback, checkpoint memory eviction,
metadata/authority validation, composite state, namespaced reducers and denial
of effects in both root and imported helpers. The desktop router test seeks
to the final state-dependent record and back to the preceding record without
editing bytes. Existing stateless, union and draft tests also pass.

The updated dist build passes blank and file-argument startup checks. Four
English/Simplified-Chinese captures under `artifacts/layout-carry-release`
were inspected: the installed tail shows `G` at `0x9` and the compact draft
shows the verified 11-byte extent, bounded scrolling and visible footer.
The CLI reproduces four batches at boundaries 2, 6, 9 and 11 bytes, with
only two source bytes read in the final batch. It also passes the earlier
stateless fixture with tail offsets 16/19 and end offset 24.

The desktop executable is 19,952,640 bytes, SHA-256
`B6B06BACCE4E156674B00E14C393B5218C2811EAFC22AC9F927B9DF7E3F23238`.
The CLI executable is 1,326,592 bytes, SHA-256
`B9EA48FCC89873F59212EF2AD7B7AAE65E225DDCA32B2AF90769E771C35392B2`.
Nested deferred extents, lazy script-owned instances and `.bt` compatibility
remain open; no MCP transport has been introduced.

## Nested executable arrays with reserved spans

An optional `span` reserves a storage length for a `layout_array`. When
`span_from` is present, `span` is a checked maximum and the scalar source
resolves its actual length. This is a metadata read charged against the
ordinary parser budget. It allows a sequence, sized struct, switch or repeat
to retain an array's storage extent and locate surrounding fields without
parsing any records. The reserved-span implementation did not infer a stride
or an end from the count; the following section covers unreserved arrays.

The parser intersects explicitly sized struct/switch ancestor windows for
deferred arrays without changing ordinary pointer-field semantics. The
resolved declaration carries `byte_len` into the bound index, which caps
record view length, absolute reads and cursor movement while preserving the
full document binding. An invalid/overflowing range publishes no index
declaration. A successfully decoded array may use less than its reserved
span; padding is not decoded. Desktop publication keeps the reserved field
size and displays indexed bytes separately, so adjacent fields never move
when a page arrives.

Repeated declarations charge serialized program/path metadata against a
16 MiB aggregate limit before cloning, even for local parsing. Transport
results retain their separate existing output limit. No client-provided
checkpoint or byte-window override is accepted in a page request.

The external `layout-nested-array.json` fixture composes a dynamic span with
the existing carried state in a nested sequence. It reserves seven bytes
from offset 1, decodes six, leaves the padding unread and locates the trailer
at offset 8. The same fixture is used by the host CLI and desktop router/
draft tests. This adds no MCP transport or format-specific parsing.

## Deferred nested layout extents

An unreserved nested array has `FieldStatus::Deferred` while its end is unknown.
The declaration's `deferred` flag identifies this placement mode, not progress.
Sequences and packed repeats stop at the dependency instead of advancing with
zero bytes. Fixed-size ancestors can still provide their explicit extent;
absolute siblings can still be read. An explicitly strided repeat fences
each unknown-size item to its slot, while computing its final extent from
the resolved children. The declared `read_end` is a fence, not a reserve.

`LayoutArrayView::open_declaration` opens the bounded record view. Its checked
end can populate a private `TemplateExtents` table keyed by the complete
declaration fingerprint and document binding. Partial indexes and standalone
page definitions cannot populate it. The table contains no record bytes or
public resume authority. `continue_document_template` replays bounded metadata
under the original parse limits and cancellation/version checks. Record bodies
are not rerun; each replay may reread already parsed metadata. A canceled or
stale operation cannot publish the continuation.

The desktop worker uses the same API for installed and draft trees. It shares
the compiled template via `Arc`, publishes a fresh tree only after the usual
page ticket/generation/binding fences and retains cached records only for
identical declarations. **Resolve layout** seeks the array end in the existing
Pause/Resume pipeline without requesting a record page; an existing page is
preserved. This introduces no game-specific parsing, lazy script-owned values,
`.bt` compatibility or MCP transport.

Acceptance: workspace formatting, strict all-target/all-feature Clippy and
49 test suites passed (1,057 tests passed, one ignored). Core read probes
cover incomplete, canceled, stale, chained packed-repeat and strided indexes,
containing-storage fences and record-free metadata replay. The desktop worker
test covers installed/draft isolation and preserves a loaded page on end seek.
The optimized `dist/release/freeorbit.exe` passed both hidden GUI startup
smokes. Six captures in `artifacts/layout-deferred-release` verify pending
compact drafts and resolved installed trees in English/Simplified Chinese,
plus the reserved-span regression (6/7 indexed bytes, trailer at `0x8`).
The unreserved fixture reveals its trailer at `0x6` and keeps the independent
marker at `0x7`. The executable is 20,009,472 bytes, SHA-256
`AC570C00B39055D294D8AAF9A93D9F5C1F8A1D4A6D7B66A8D7BE8A0125258BD7`.

## Script-local on-demand arrays

`Variables` owns a separate bounded table of view names. It does not add
handles to `ScriptValue` or the transport result. Each scope drops its views
on return; eight live views share the retained-value budget across scopes.
`packed_view` uses the compiled type catalog and checked `offset + stride ×
index` arithmetic. `layout_view` uses the same `RecordIndex` as desktop JSON
pages, invoking an already compiled callable without relinking source. The
index retains verified boundaries, not a growing materialized result array.

Indexed layout invocations fence IO to the record origin and view end,
disallow nested views and host/edit capabilities, and charge nested statements
and reads to the calling runtime. An erased overlay view avoids generic
recursive instantiation and preserves sparse availability. A successful
overlay write invalidates all potentially affected executable checkpoints
on their next use. `field_item` projects only the selected record into the
ordinary result budget and does not move the calling cursor.

The desktop provides bilingual command help and ordinary preview/watch
support for returned values. Compact JSON previews show pending extents
explicitly and keep their resolve action on the paging row when it fits.
The structured request boundary requires host READ for all byte-analysis
operations; no checkpoint, view handle or edit authority is exported by
the lazy script path. No MCP server or `.bt` compatibility is introduced.

Acceptance: formatting, strict all-target/all-feature Clippy and 50 workspace
test suites passed (1,066 passed, one ignored). The on-demand probes cover
u64 tail access, zero-IO opens and empty records, multi-batch scans, checkpoint
invalidation after edits, sparse/stale/canceled reads, capability denial, and
desktop read-only preview/watch publication. The optimized executable passed
both GUI startup smokes. Six reviewed captures in
`artifacts/script-lazy-arrays-release` show the exact record at `0x5 + 4`,
trailer at `0x9`, paused debugger counters and compact deferred-template controls
in both languages. `dist/release/freeorbit.exe` is 20,220,416 bytes, SHA-256
`E9CBBBEBA5FDDAD5B52B0421B51D8C2EF7D6EC5747CA004119D6A9E58EA96086`.

## Stateful read-only integration boundary

`AnalysisHost<V>` owns a selected `ByteView` and host-supplied READ grant.
One bounded active template holds the compiled catalog, current tree,
`TemplateExtents` and up to eight executable indices. Page requests identify
an active analysis and declaration path; the host reconstructs the exact
packed or executable request from retained metadata. Clients cannot pass a
source path, offsets to resume from, permission flags, or checkpoint state.
New parses replace the active template only after a binding/cancellation
fence. A completed index can release dependent fields under the same parse
limits. A failed replay does not publish its candidate tree or extent.

The versioned wire model has stable fault codes and bounded messages. Script
requests reuse the existing read-only structured executor. The `analysis_host`
example is a sequential JSON Lines adapter over an operator-selected, bounded
regular-file capture. It does not accept in-band source selection, cancellation,
write authority or MCP requests. An eventual MCP adapter can bind authorization
and scheduling externally and call the same typed host API.

Acceptance: formatting and strict workspace Clippy passed; 52 test suites
reported 1,074 passed, zero failed and one ignored. The optimized reference
executable passed `scripts/smoke-analysis-host.ps1` as a child process: the
same index sought to `0x2`, reached `0x6`, exposed the trailer, allowed a
read-only script, rejected a write and retired the closed analysis ID. The
source hash was unchanged. The local executable is 3,363,328 bytes, SHA-256
`34A62A4C2559D5E08477E05440FE4C7D24FCAC2A19AB48558050FCA85AD28CE9`.
The Windows CI workflow now builds, smoke-tests and uploads this reference
program separately from the desktop executable.

## Non-executing Binary Template import

A bounded lexer and declaration parser build an AST without opening files
or reading a document. The lowerer specializes packed named types at each
instance's byte order and generates an ordinary schema-v1 sequence. A root
array uses `paged_array`, so its extent positions following fields without
decoding its elements. Supported count references point to fixed-offset
earlier integer fields. The generic `TemplateValueSource.base` option can
read the raw count at a document offset without rebasing other named inputs
or adding the absolute source address to the containing field's span.

The desktop reads a user-selected `.bt` file through a bounded UTF-8 input
path, then submits the generated JSON to the existing draft preview worker.
Only Apply installs it; loading a bad file preserves the previous draft
and installed template. The offline converter emits the same JSON and
uses no desktop state. Neither adapter runs `.bt` code or registers a
format-specific parser.

Acceptance: formatting and strict workspace Clippy passed. The 54 workspace
suites reported 1,081 passed, zero failed and one ignored. The screenshot-only
scenario activation fix was also checked with strict desktop Clippy and all
desktop tests (384 passed, one ignored). Both optimized GUI launch smokes and
both CLI integration smokes passed. The CLI round trip found 32 unmaterialized
records and the trailer at `0x64`; read probes confirmed that the last page
reads only three bytes at `0x61`. Three reviewed captures in
`artifacts/bt-import-release-verified` show the imported read-only draft in
standard and compact windows, including Simplified Chinese. The desktop
executable is 20,294,144 bytes, SHA-256
`3E5A908E8203F32A03822B52C46ACC495A5F76F2827A9DD81B2D58E09186AF74`.
The offline converter is 912,896 bytes, SHA-256
`850FF033AD25DBD15F385B71285394E35EA901C4641C97705D2F96E3390FA739`.

### Conditional `.bt` declarations

The importer now accepts nested declaration-only `if`/`else` and literal
`switch` arms without fall-through. The parser snapshots endianness per arm
and rejects an ambiguous join. The lowerer keeps fixed-offset anchors across
equal-extent joins, isolates branch-local names, and emits one ordinary JSON
`switch` with a sequence per arm. At runtime the parser reads one selector;
only the selected sequence contributes offsets or paging metadata. Signed
ordering is represented by biasing the unsigned bit pattern with the sign
bit before comparing. Equality and relational operators share the existing
bounded expression parser and typed comparison in scripts and watches.

At that point this did not support arbitrary control flow, variable-offset selector
references, fall-through, or conditional types inside packed records.

Acceptance: strict all-feature Clippy and all 54 workspace suites passed
(1,088 passed, one ignored). Read probes verified three alternative suffix
offsets (`0x4`, `0x6`, `0x7`), no unselected array publication/IO, signed
selectors and byte-order joins. The release importer/analysis-host smoke
validated the old and conditional fixtures; both GUI launch modes passed.
Three reviewed captures under `artifacts/bt-branch-release` show the selected
array and `case 50`, the trailer at `0x6` in the standard window, and fixed
footers in compact English/Chinese previews. The 20,332,544-byte desktop
artifact has SHA-256
`7A24089C041769B393A4675188C3B008EBCDEE8D41307953BDD1582ACF5DE810`.

### Runtime scalar sources in templates

JSON value sources for lengths, counts, spans and selectors can reference
the raw integer bits of a completed lexical declaration. The parser records
the value from its original typed read, scopes it to sibling declarations
and descendant containers, and rejects missing or incompatible bindings
without falling back to positional IO. Binding values are private to one
parse; continuation replay obtains them again under the same source fence.
Static offset-based sources remain supported and retain their existing
read and extent accounting.

The `.bt` lowerer tracks declaration types, not byte offsets. Arrays and
switches can use a field following a variable array or an unequal-size branch
without speculative reads or materializing array items. Branch-local values
do not escape, and byte-order joins must still agree. See the external
`examples/bt-import/dynamic-selector.bt` fixture. This is not general
`.bt` execution and does not add any built-in format parser.

Acceptance: strict workspace Clippy and all-feature workspace tests passed
(1,089 passed, zero failed, one ignored). Read traces cover lexical
shadowing, missing and incompatible values, exact byte budgets, and binding
reconstruction after verified extent replay. All three CLI import fixtures
passed schema validation and read-only analysis; the dynamic fixture found
its selector at `0x21` and trailer at `0x45`. The separate analysis-host
smoke passed. This increment did not overwrite the previous release package.

### Real Binary Template probe and integer enums

The parser accepts top-level tagged and typedef integer enums. It validates
explicit storage, signed literals, previous constants, implicit increments
and ambiguous names at import time. The lowerer specializes enum storage
alongside packed types and emits ordinary named enum definitions. Scalar
fields and read-only pages reuse the shared decoder and labels; branches
resolve a literal or enum constant without evaluating arbitrary expressions.
Previously defined struct, union and enum tags can be used as type names,
while explicitly prefixed tags must match their definition kind.

On 2026-11-05, the converter was probed against twelve unmodified sources
from the [010 Editor template repository](https://www.sweetscape.com/010editor/repository/templates/):
BMP, FLAC, GIF, GLB, GZip, PCX, PNG, QOI, SHP, STL, TGA and WAV. Zero
converted before this increment; one converted afterwards. The eleven
remaining inputs report unsupported syntax. Their first lexer diagnostics
point at tokens in attributes, callback bodies or compound expressions,
but these are not exhaustive compatibility findings for those files.

[PCX.bt v0.2](https://www.sweetscape.com/010editor/repository/templates/file_info.php?file=PCX.bt&sort=&type=0)
(SHA-256 `B86C3E26E7BF79A88E47F0DC44673C13857A2EB187B0A38207648349D1CA8507`)
converted unchanged and validated against schema-v1. The generated JSON
ran through the separate analysis host on a synthetic 128-byte header:
version 4 at `0x01` displayed its enum label, and the final 54-byte
field started at `0x4A`. This validates the original template's header
layout, not PCX image decoding. The third-party template is not bundled.
Re-run the source probe with `scripts/probe-bt-corpus.ps1` against a local
directory of `.bt` files; it records source hashes and converter diagnostics.
Pass `-PcxTemplate <path-to-PCX.bt>` to `scripts/smoke-bt-import.ps1` to repeat
the independent header parse without adding a third-party fixture to the repo.

Acceptance: formatting and strict all-feature workspace Clippy passed.
The six targeted suites passed 91 tests, and the three checked-in CLI
fixtures, optional upstream PCX fixture and separate read-only host smoke
passed. The previous release package was not replaced.

### Literal presentation and variable record instances

The Binary Template parser separates literal presentation metadata from
layout/editing attributes. Static names and comments override typedef
defaults per declaration. Portable named-record members carry optional
labels and descriptions without changing IDs, decoded-value keys, offsets,
or navigation paths. The ordinary structure expander and the shared
script/page observer publish the same metadata under their result budgets.
Static style, numeric color, format, open and hidden hints are annotated
as not applied. Callback and layout-changing attributes fail at the
attribute rather than being stripped or evaluated.

Structure member counts can now depend on previous integer members. The
lowerer identifies variable types before specializing them and emits a
reusable JSON sequence per byte order. Each instance calculates its actual
extent and keeps its own lexical scope. Nested single instances work;
arrays of variable-size records, variable unions and missing or forward
counts are rejected. Parsing a valid record declares its payload page
without reading the body, while invalid extents stop subsequent fields.

The same twelve [upstream templates](https://www.sweetscape.com/010editor/repository/templates/)
still produce one complete conversion. [GLB.bt](https://www.sweetscape.com/010editor/repository/files/GLB.bt)
now passes literal presentation and the variable member count before
stopping at its first custom read callback. This is a narrower migration
gap, not an additional successful conversion. The checked-in
`examples/bt-import/nested-count.bt` fixture reuses one definition for two
instances of 33 and 34 bytes with the trailer at `0x45`. The independent
host, schema and original PCX fixture tests remain part of acceptance.
A read-only host page round trip also preserved `Row tag`, its comment and
the original indexed path at offset 99.

Acceptance: formatting, strict all-feature workspace Clippy, and all 54
all-target workspace test suites passed (1,099 passed, zero failed, one
ignored). All five CLI fixtures and the separate analysis-host smoke passed.
The previous release package was not replaced.

### Bounded variable record walks

`repeat_records` consumes consecutive, possibly unequal-size records. A
literal or resolved count is exact; without one, the walk ends at the
document or enclosing storage boundary. The record cap bounds work, not
the static byte extent. Each item must advance the cursor, and the parser
does not probe the source for EOF. Indexed paths and the normal bounds,
revision checks, diagnostics and result budgets apply. An item that needs
a verified nested layout extent defers the walk rather than placing a
following item at a guessed offset.

The non-executing importer lowers a single declaration in
`while (!FEof())` to this node. Count-driven and literal arrays of variable
records require explicit `optimize=false` (or an inherited typedef
attribute) to avoid silently changing fixed-stride semantics. Imported
walks have a 1,024-record cap, and payload arrays remain metadata-only
until a page is requested. At this stage, general loop bodies and callbacks
were rejected, and `GLB.bt` was still stopped by a read callback.

An independently written [layout example](../examples/bt-import/glb-layout.bt)
uses the [Khronos GLB specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#glb-file-format-specification),
not the original callback-bearing template. On the Khronos Box.glb asset
(SHA-256 `ED52F7192B8311D700AC0CE80644E3852CD01537E4D62241B9ACBA023DA3D54E`),
the host found the 12-byte header, JSON payload at `0x14`, BIN payload at
`0x3F8` and exact end at `0x680`. This verifies the generic record walk
against real bytes, not full GLB validation or upstream template support.

Acceptance: formatting, strict all-feature workspace Clippy and 54
all-target workspace test suites passed (1,104 passed, zero failed, one
ignored). The regression suite verified EOF, truncated and zero-progress
items, the cap, and deferred nested extent replay. The CLI fixtures and
optional PCX/GLB checks passed, and the read-only host retrieved an indexed
record payload without changing its source. The previous release was retained.

### Portable record text and original GLB template import

The importer recognizes read/comment callbacks that return literal text
or format direct record members with a single `SPrintf` into a local
string. It resolves the record type and compiles the supported format
codes to schema-v1 text parts. No callback code is retained or executed.
Writes, cursor changes, other calls and unsupported formats still fail
with source locations. Arbitrary C formatting is not emulated.

The parser reuses decoded integer bindings, and printable ASCII can read
only an already resolved fixed member range of at most 64 bytes. Text
is published separately from field geometry and editability. Display
failures emit warnings rather than invalidating the underlying record;
the host DTO preserves severity and the Structure panel distinguishes
warnings from errors. Old diagnostics without a severity remain errors.

The same [twelve-file upstream corpus](https://www.sweetscape.com/010editor/repository/templates/)
now converts two unmodified templates: PCX and
[`GLB.bt`](https://www.sweetscape.com/010editor/repository/files/GLB.bt)
(SHA-256 `B1241B9E061E4FA38B50BCFE8C1DE44F2ED843033A18CFBB41CC20E9168D92F8`).
The original GLB template passed schema validation and read-only analysis
on the 1,664-byte Khronos Box sample. The static header value, computed
header comment and both chunk summaries were checked alongside the
existing exact payload offsets. This does not imply support for the ten
remaining corpus inputs, general callbacks or custom editors.

Acceptance: formatting, strict all-feature workspace Clippy and 54
all-target workspace test suites passed (1,107 passed, zero failed, one
ignored). The CLI fixtures, optional unmodified PCX and GLB tests and
independent analysis-host smoke passed. A separate wire check confirmed
that an unrepresentable display number leaves the eight-byte record
complete and publishes warning severity. The existing release was retained.

### Shared packed bitfields

Default padded unsigned declarations lower to named bitfield storage
types. Adjacent compatible slices share one unit; unnamed slices consume
bits, and type-width changes or overflowing slices start a new unit.
Little-endian default bit order starts at the least significant bit,
big-endian default starts at the most significant bit, as described in the
[010 Editor bitfield manual](https://www.sweetscape.com/010editor/manual/Bitfields.htm).
The importer rejects signed/unpadded storage, explicit direction overrides,
and packing that depends on control flow. This does not approximate those
layouts or expose a slice as an ordinary array-count scalar.

Named bitfields share validation and range projection with inline JSON
bitfields. A fixed record containing them remains eligible for paging.
The page reader decodes the storage once and publishes the same bit
coordinates as ordinary parsing, preserving the existing adjacent-bit
edit behavior. The script compiler accepts `bitfield_type` declarations in
root and library code; typed observations include the named values and
`__raw`, while whole-value writes are refused. The script type catalog
displays the slice ranges without expanding the enclosing window.

The same 12-file repository probe still converts two files. The original
`TGA.bt` now gets past its bitfield declarations and reaches an unsupported
display callback body. The independent `padded-bits.bt` smoke fixture
validates the portable Schema and exact packed geometry.

Acceptance: strict workspace Clippy and all 54 all-feature, all-target
test suites passed (1,110 passed, zero failed, one ignored). Read traces
verified storage grouping, endianness, padding and page-only reads.
The standalone host returned slice coordinates and ran typed bitfield
reads; schema and CLI smokes passed. The existing release was retained.

### Local MCP stdio adapter

The `mcp_stdio` example wraps `AnalysisHost` rather than calling parser
internals or acquiring permissions. Its protocol module validates the
JSON-RPC envelope, negotiates a supported version, and derives six tool
descriptions from the same dispatch catalog. The parse tool incorporates
the checked-in JSON template schema. Domain faults remain versioned
structured results; framing and method errors remain JSON-RPC errors.

The bounded input loop handles ping and matching cancellation while a
single worker owns mutable analysis state. Competing calls are rejected
instead of queued. An oversized input gets one error before the process
stops reading. The optional textual copy of structured results is capped
separately. The legacy JSON Lines and MCP examples share explicit startup
file capture; neither accepts paths from requests. No network transport,
desktop attachment, client installation, or edit authority is added.

The [MCP example](../examples/mcp-stdio/README.md) documents configuration
and the subprocess smoke. Windows CI builds and tests the adapter as a
separate artifact. An independent official MCP Python SDK 1.26.0 client
negotiated 2025-11-25, validated the advertised schemas, parsed an inline
template, paged a byte at offset 2 and observed a denied write script.

Acceptance: strict workspace Clippy and 55 all-feature, all-target
test suites passed (1,116 passed, zero failed, one ignored). Both
subprocess smokes passed. The MCP smoke covered negotiation, discovery,
deferred indexing across calls, denial of writes and request-provided
paths, analysis expiry and clean shutdown. No existing release or
client configuration was changed.

### View-length expressions and ordered record text

Binary Template array counts can fold checked integer arithmetic and
fixed-type `sizeof` at import time. A `FileSize()` operand lowers to the
JSON value source `view_length`, bound to the same immutable view used for
analysis and paging. It consumes no read budget or parent span. The
parser checks each resulting count, multiplication and byte range before
publishing a page descriptor. The importer uses the signed 64-bit extent
of [010 Editor file coordinates](https://www.sweetscape.com/010editor/manual/FuncIO.htm)
as the fixed-array ceiling.

Pure formatter equality chains lower to ordered JSON `choice` parts.
They use decoded direct members with no additional reads, and the same
record text budgets and diagnostics apply to desktop, CLI and MCP. The
importer checks that case values fit their member's type. It does not
execute callback source or support arbitrary expressions or functions.

The same 12-file probe now converts three unchanged upstream templates.
In addition to PCX and GLB, the original
[`QOI.bt`](https://www.sweetscape.com/010editor/repository/templates/file_info.php?file=QOI.bt&sort=&type=0)
(SHA-256 `8531F6430D362A6A4C494F77CAE952C43F40A221BA613064910CEE374439C9C4`)
validated against schema-v1 and parsed a synthetic 1×1 file through the
analysis host. The header was 14 bytes, its text reflected the decoded
fields, five encoded bytes remained paged, and the trailer was at
`0x13`. The MCP subprocess smoke verifies the same schema and text path
against a bound document. Tests also exercise zero-length payloads,
underflow, exact sizes above `2^53`, and invalid JSON case/source
combinations. No third-party source is bundled and no format handler
was added.

Acceptance: formatting, strict all-feature workspace Clippy, and 55
all-target workspace suites passed (1,120 passed, zero failed, one ignored).
The template/host and MCP subprocess smokes passed. The current release
package was not replaced.

### Lexical member value sources

The shared JSON `TemplateValueSource` accepts an optional `members` list
below its existing lexical `field`. This is an exact ID sequence, not a
split of the display path. Completed structs and sequences move their
already decoded child bindings to the enclosing scope; bitfield storage
publishes its extracted slice values with the storage byte order. This
reuses typed data, never formatted display strings or extra reads.
Skipped, incomplete, shadowing or non-record declarations stop traversal.
The binding tree follows the existing node budget and drops after parse.

The `.bt` lowerer resolves dot paths against prior declarations and their
declared endian state. It translates named bit slices through the
synthetic storage ID, retaining their original labels and geometry.
Counts and top-level `if` / `switch` work even if a variable prefix
moves the referenced member. This does not add indexed references,
branch statements within record definitions, or computed field expressions.

Acceptance: formatting, strict all-feature workspace Clippy, and 55
all-target suites passed (1,124 passed, zero failed, one ignored).
The nested-member fixture passed in the desktop draft pager, the
standalone analysis host and the MCP subprocess smoke. The same
upstream corpus remains at 3/12; the original PCX, GLB and QOI templates
also passed analysis again. No existing release was replaced.

### Record-local Binary Template control flow

The parser uses the same bounded declaration/branch grammar at the root
and inside structs. Plain fixed records still use packed named types.
Conditional records lower to reusable JSON sequences containing ordinary
switches. Only the selected arm advances the cursor; arrays with
`optimize=false` advance by each completed record's actual size and stop
on truncation. A named local bit slice can be a count or selector
without rereading its storage. Record bodies inherit the instance endian;
the importer refuses inner endian changes instead of assuming they are
lexically scoped.

The lowerer computes free names transitively in declaration order. It
specializes sequences only for the types and byte order of earlier
enclosing declarations they use, not for their bytes or values.
Branch-local names are not exported. Bounds on captured names, definition
variants and lowering steps prevent expansion before JSON validation.
The importer rejects optimized conditional arrays, dynamic unions,
branch-only member lookups and arbitrary callback/control-flow code.

Acceptance: formatting, strict all-feature workspace Clippy and all 55
all-target suites passed (1,129 passed, zero failed, one ignored). The
new 9-/8-byte record fixture passed desktop draft paging, independent
host analysis and the MCP subprocess smoke. The unchanged upstream
corpus remains 3/12, and PCX, GLB and QOI passed analysis again.
The existing release package was retained.

### Shared bounded numeric presentation

The `number_text` module owns numeric text options, validation, range
checks, padding and fixed-point float formatting. A JSON record's
`number` text part and the pure script `number_text(value, options)`
builtin use the same renderer. Integer text stays exact through the
full signed/unsigned 64-bit domain. Width and precision are bounded
before formatting; non-finite floats and incompatible values fail rather
than silently changing representation.

The Binary Template format parser lives separately from callback grammar.
It lowers hexadecimal, numeric width/zero padding, fixed float precision
and the supported `L` integer length modifiers to ordinary JSON data.
The recognized syntax follows the documented
[010 Editor formatting codes](https://www.sweetscape.com/010editor/manual/FuncInterface.htm).
Direct fixed ASCII member returns reuse the existing bounded read path;
the cap is 256 bytes. Numeric presentation stores typed float observations
alongside the existing integer bindings and does not reparse display
strings or reread scalar bytes. Unavailable record text produces a
warning without changing the field geometry or edit authority.

Acceptance: formatting, strict all-feature workspace Clippy and all 55
all-target suites passed (1,133 passed, zero failed, one ignored). The
independent host smoke verified exact u64 text, hex, signed padding,
fixed floats and bounded ASCII; the MCP smoke executed the same pure
script helper. The unchanged 12-source corpus remains 3/12. SHP now
gets past its floating-point formatter to a scalar-parameter callback;
STL gets past its caption/vector formatters to `SetBackColor`.
PCX, GLB and QOI analysis remained green. No release package was replaced.

### Packed record display across pages

A `presented` named-type wrapper keeps the target's resolved geometry,
scalar storage and node count while carrying a bounded, data-only record
text recipe. The shared registry validates every recipe, including unused
types, and charges it to the existing metadata budget. The template
expander inherits type text only when a field has no explicit recipe.
The Binary Template lowerer reuses identical wrappers instead of copying
callbacks into every member or page.

Ordinary parsing and packed field pages use the same IO-free text renderer
and format validation. The ordinary parser supplies typed bindings and
authorized bounded ASCII reads. Page projection supplies only already
decoded values; no additional source reads are performed. Numeric,
ASCII and conditional text all follow the same output bounds.

Packed field pages expose warning diagnostics for unavailable presentation
without invalidating bytes or leaf edit metadata. The full response is
capped at 64 KiB. Desktop page caches retain those diagnostics with each
page, replace/remove them with that page, and preserve baseline warnings
and retained pages across metadata continuations. The script codec and
ordinary decoded values remain independent of display text.

Acceptance: formatting, strict all-feature workspace Clippy and all 55
all-target suites passed (1,136 passed, zero failed, one ignored).
Tests verified nested/paged text parity, exact one-page IO, unchanged
float edit metadata, warning-only non-finite values, alias inheritance,
invalid recipes and result bounds. The desktop test verified that page
replacement removes page warnings but retains baseline warnings.
Independent host and MCP smokes passed with the new type schema. The
original PCX, GLB and QOI analysis still passed; the 12-file upstream
probe remains 3/12. The existing release package was retained.

### Return-only display predicates

Callback control flow is parsed separately from layout statements. A
bounded return-only switch or if/else chain becomes ordinary ordered
text predicates, preserving grouped switch labels, earlier enum constants
and signed comparisons. Assignments, IO calls and arbitrary return
expressions are refused. Even a default-only switch validates its selector
instead of masking an invalid field access.

The shared choice DTO accepts optional comparison operators and a nullable
fallback. Old omitted operators remain equality. Missing return paths
produce unavailable text warnings rather than an invented string.
Normal parsing, named type recipes, page projection and MCP use the same
integer-exact evaluation. Scalars retain their original values and edit
ranges; scalar-parameter callback execution is still unsupported.

Acceptance: formatting, strict all-feature workspace Clippy and all 55
all-target suites passed (1,140 passed, zero failed, one ignored).
The standalone host and MCP smokes verified grouped returns, signed
predicates and warning-only unmatched paths. A desktop regression verified
warning replacement and unchanged scalar edit metadata. The 12-source
probe remains 3/12; TGA now passes its return-only switch and reaches
unsupported bit-slice formatting at line 95. PCX, GLB and QOI analysis
still passed. The existing release package was retained.

### Shared display member paths and bit slices

Text parts and choice predicates accept an optional exact-ID `members`
path below `field`. Validation traverses record/union layouts and terminal
named bit slices; arrays are leaves. Bounded paths participate in metadata
charging and predicate identity. They are never reconstructed by splitting
an observed display path, so a literal dotted field ID cannot alias nested
IDs.

The Binary Template importer shares one AST member resolver between layout
operands and callbacks. It maps implicit source bitfield members through the
same synthetic storage IDs used by lowering, without assuming an offset or
packing order. Callback formatting and return predicates can use nested
integer, float, ASCII and bit-slice values.

The normal renderer traverses the completed field/binding tree and the
page renderer traverses decoded values. Neither reparses custom text for
upstream values. Bit leaves retain their storage/shift/width metadata;
formatting does not become edit authority.

Acceptance: formatting, strict all-feature workspace Clippy and all 55
all-target suites passed (1,143 passed, zero failed, one ignored).
The mixed-endian fixture verified nested ASCII, signed/float values and
bit-slice text, with exact page-only reads. A desktop worker test changed
one slice, verified updated summaries and unchanged neighboring bits,
then restored the original storage with one Undo. Independent host and
MCP smokes passed, including nested predicate/bit-value paths. The same
12-file probe remains 3/12; TGA now passes its bitfield formatters and
reaches `SetBackColor` at line 120. PCX, GLB and QOI analysis remained
green. The previous release package was not replaced.

### Proven outer-driven record arrays and original TGA import

An independent importer uniformity pass distinguishes layouts controlled by
immutable outer values from those controlled by each record's own bytes.
It walks conditional arms with lexical scopes and follows transitive child
captures, including bit-slice shadowing. It reuses the capture analysis;
neither document values nor a guessed first-item size enter the proof.
Default/true optimization can now be imported when this proof succeeds.
Data-dependent layouts still require explicit false optimization. Both
paths currently use the existing 1,024-record sequential expansion, with
member arrays remaining metadata-only pages. This does not implement
unbounded/lazy paging of the outer record array.

Static top-level color-call parsing is separate from layout/control-flow
parsing. Known palette names and literal BGR arguments become source-line
provenance explicitly marked not applied on the root layout. Computed or
shadowed arguments, conditional/record calls and oversized metadata fail
import. No color call runs or mutates the application theme. The behavior
is based on the upstream [interface function reference](https://www.sweetscape.com/010editor/manual/FuncInterface.htm)
and [array optimization rules](https://www.sweetscape.com/010editor/manual/Arrays.htm).

The existing Binary Template UI smoke scenarios now live in their own
module, with a generic uniform-row fixture added through the normal draft
preview controller. Production code has no TGA format branch. Optional
external-source smoke tests preserve the unmodified template's declared
Width/Height grouping and storage choices rather than correcting its
format assumptions.

Acceptance: all 55 all-feature/all-target workspace suites passed (1,147
passed, zero failed, one ignored); formatting and strict workspace Clippy
passed. New tests cover both selected row layouts, nested capture/local
shadowing, bit counts, metadata budgets and page-only pixel reads. A
desktop worker regression changes one second-row channel, preserves the
other bytes and trailer, refreshes its summary and restores it with one
Undo. Fresh standalone converter/host and MCP binaries passed their
smokes. The external corpus now converts 4/12 sources: original PCX, GLB,
QOI and TGA. TGA binary acceptance covers true-color pixels and indexed
color with an image ID/palette, and a second host request verifies the
last pixel's exact range, channel values and source callback text.

The optimized distribution build and both GUI startup/file-argument smokes
passed. Light, dark and 800x600 native captures under
`artifacts/bt-uniform-release/` were visually checked: preview was complete,
dialog bounds/scrolling and footer actions were retained. A separate
temporary-profile desktop session imported the unmodified external TGA
through the native file picker and displayed Complete/zero diagnostics,
its original header summary and auto-loaded first pixel page. The isolated
test instance exited normally; the user's workspace/settings were not used.
`dist/release/freeorbit.exe` now includes this increment (20,856,320 bytes;
SHA-256 `88741c952e32533dfc21a295dc2abdffd8d992e8558f146019b9f2a51ce00d59`).
Cursor/local-variable expressions, general callback execution and outer
record-array paging remain open work; the full five-part goal is not complete.

### Lexical expression inputs and checked composite counts

Named scalar expression inputs now use the same lexical observation boundary
as a primary field source. Exact field/member IDs and read-free document
length are optional modes; old positional-read DTOs serialize unchanged.
Cached inputs add neither read charges nor source span. Missing, shadowed
or type-incompatible bindings fail without an IO fallback. Signed binding
types require a nonnegative decoded value, while explicit unsigned types
retain raw-bit semantics. Conditions, offsets, lengths, switch selectors
and array counts share the same runtime evaluator in `parser/expressions.rs`.

The importer lowers bounded arithmetic over up to 16 distinct mapped
references into these ordinary JSON inputs. It preserves original byte
order and canonical bit-storage member paths. Checked u64 arithmetic,
bit operations/shifts, FileSize and fixed-type sizeof can be combined;
this is not C integer-promotion/wrapping or arbitrary function execution.
Count operands participate in transitive capture signatures and the
uniformity proof, including shadowing by mapped scalar/bit fields.
The regression family is a separate module instead of enlarging its
existing test driver.

Multiple independent dynamic maximum extents can sum beyond u64 even when
the resolved document layout fits. The compiler now saturates such
sequence upper bounds, but still rejects definite fixed-geometry
overflow. It does not use the saturated maximum as a verified offset:
actual offsets, ranges, enclosing read windows and resource limits keep
their existing checked runtime paths. Static-overflow and truncated-file
regressions explicitly distinguish these cases.

Acceptance: all 55 all-feature/all-target workspace suites passed
(1,156 passed, zero failed, one ignored), with formatting and strict
workspace Clippy passing. Mixed-endian nested signed/bit inputs calculate
four little-endian pixels without rereading the five-byte header; a
virtual array count above 2^53 remains exact. The desktop edit/reparse
regression changes width from 3 to 2, removes old pages, moves the
remaining range from 17 to 14 and restores the original bytes with one
Undo. The standalone converter/host smoke checks schema-v1 round trip,
exact tail/page geometry and custom pixel text. MCP stdio verifies named
field plus logical-length inputs, paging and the unchanged read-only
source fence. PCX, original GLB against Khronos Box, QOI and TGA binary
smokes remain green; the external corpus is still 4/12, not a claim of
general `.bt` compatibility. Layout locals/cursor commands, general
callbacks and lazy outer record arrays remain separate required work.

Distribution acceptance also passed using the newly optimized binaries,
not the debug examples: converter/schema/binary/page smokes, the stateful
analysis host and MCP stdio subprocess checks all passed. The distribution
now includes `examples/import_bt_template.exe`, `examples/analysis_host.exe`
and `examples/mcp_stdio.exe`. Both GUI startup modes passed, and native
standard/800x600 captures in `artifacts/bt-computed-release/` were inspected:
Complete/zero diagnostics, four paged items, correct big-endian header and
little-endian pixel text, bounded dialog and visible footer actions.
`dist/release/freeorbit.exe` is 20,872,704 bytes, SHA-256
`3da31f9f7d60756f0e22d350fcfe659770faae54f710e0a34662ffe5c61de672`.

### Uniform template-record paging across desktop and integrations

`TemplateArrayView` proves a record stride from opaque leaves and frozen lexical
observations, without reading a first record. It supports direct checked u64
page addressing, nested packed/executable arrays, exact read windows, cancellation,
availability holes and complete source/document/revision binding. Its separate
`prefix/item/count` definition remains available to the streaming CLI and
`open_template_array` host/MCP operation; it is not an installed JSON document.

Schema-v1 `record_array` fields now reuse that proof and reader from normal
template parsing. They capture the already parsed lexical scopes once; page
requests never reparse a header or scan preceding records. Finite declared upper
bounds remain usable inside explicitly sized structures, while dynamic maxima
can saturate without becoming trusted offsets. Item assertions execute lazily.
Item-local size dependencies, pointers, uncached raw layout reads, unstable
absolute alignment and unresolved nested extents are rejected rather than
assuming a representative first row. Nested alignment participates in the outer
proof too. Ordinary `.bt` imports automatically select this kind for proven
uniform default/true-optimized executable arrays. Explicitly unoptimized,
item-dependent walks keep their existing bounded sequential semantics.

The declaration DTO serializes metadata only. Its opaque local `Arc` reader
contains expanded fields and frozen observations, never native handles; serde
cannot restore it. Reader accounting includes compiler-only expanded named
layout caches, not just their small serialized references. Programs have a
512-KiB serialized bound and private readers/captures share a 1-MiB retained-data
meter per parse. Pages retain the 128-item/256-node/64-KiB output/1-MiB-read
bounds. Overlarge output fails explicitly instead of weakening the budgets.

Desktop requests add one variant to the existing background page worker and
reuse draft/installed destinations, generation/ticket/version fences and scalar
editing. Page results carry only newly published child declarations. Replacing
or evicting a parent retires descendant declarations, indices, diagnostics and
page caches together. Cache eviction protects ancestors of the page being loaded;
an eight-page nesting limit reports an error instead of detaching a visible child.
Unrelated deferred metadata replay moves an intact loaded subtree and its private
readers together. Prefix work counters do not define declaration identity.

The stateful integration host shares a bounded page-owned child registry between
normal templates and standalone arrays, replacing the earlier synthetic-template
coupling. Nested paths are accepted only after publication and are revoked with
their last cached publisher, ancestor retirement or analysis closure. The local
MCP adapter now advertises seven tools, including `open_template_array`; it still
does not connect to the running desktop or acquire sources from tool arguments.

This increment closes uniform outer-array paging, not general `.bt` execution.
Layout locals/cursor commands, general callbacks, fuller script workflows and
desktop-connected MCP sessions remain required work for the five-part goal.

Acceptance: the final all-feature/all-target workspace run passed all 57 suites
(1,175 passed, zero failed, one ignored), with formatting and strict workspace
Clippy passing. Coverage includes million-record direct tail access, counts above
2^53, source holes/staleness/cancellation, assertions, shadowing, nested alignment,
hidden named-layout retention accounting and finite fixed-container bounds.
Desktop workers cover 100,000 rows, parent/child cache retirement, header-driven
stride changes, old-result rejection, one-Undo scalar editing, unrelated deferred
replay and node-fitted Previous navigation. Host regressions cover unpublished,
overlapping, nested, evicted and closed paths and failed-open preservation.

Fresh optimized converter, host, MCP and streaming array-reader executables passed
their subprocess smokes. The unchanged original TGA template addressed row 59,999
at 360,012 and its final BGR pixel at 360,015, without row-body reads until the
pixel page was requested. The original PCX/GLB/QOI/TGA binary smokes passed; GLB
used Khronos Box. The external corpus remains 4/12 conversions, not broader `.bt`
compatibility. MCP verified both ordinary schema-v1 records and standalone arrays,
their published nested pages, close semantics and unchanged read-only source.

The final optimized GUI passed startup with and without a file argument. Native
light/dark and 800x600 captures in `artifacts/template-record-array-release/`
were inspected: the 100,000-record draft reports Complete/zero diagnostics and
0..16 loaded items, explicitly warns that unloaded items are not validated,
retains bounded scrolling and visible Cancel/Save as/Apply actions. Existing
uniform/computed-count draft captures also passed. A repeated GUI release build
finished up to date after the last navigation fix. The distribution includes
`examples/template_array_page.exe` as well as the converter/host/MCP executables.
`dist/release/freeorbit.exe` is 21,026,304 bytes; SHA-256
`33a48f49b30a3754b273194122aaf027935c9770f744973c2010366cdff20a84`.
The paired `examples/template-array/rows.json` was generated with the release
converter and independently validated against `templates/schema-v1.json`.

### Non-storage locals and logical cursor execution

Templates now have typed integer `local` and sequential `seek` nodes. They use
the existing bounded expression grammar, with checked i128 intermediates for
local initialization and signed relative movement, and declared integer-range
checks before binding. Existing unsigned size expressions keep their semantics.
Named expression inputs can request the current logical cursor without IO;
source modes remain mutually exclusive and validated before execution.

`parser/sequence.rs` owns stream execution separately from byte-range envelopes;
`parser/statements.rs` owns non-storage initialization and positioning. A sequence
can visit a distant field and restore its cursor without losing that field's
range or positioning its next sibling after the distant high-water mark. Branches
and record walks preserve final cursor effects. Fixed-stride windows remain
enforced. Hidden successful statements count toward node/read/result budgets,
including the exact-budget boundary, but are not published as editable fields.
Template debugging can observe completed local values as zero-storage events.

Typed scalar observations now retain their declared type in addition to raw
storage type/bits. Numeric presentation consumes this private typed scope rather
than requiring a materialized byte row, enabling local numeric text without
granting byte-range/edit authority. Mapped integer and bit-slice rendering keep
their original types and ranges. No local/template operation acquires handles,
opens paths or writes source bytes.

The importer shares an expression AST across counts, integer initializers and
cursor statements. It lowers initialized/default-zero integer locals, FTell,
absolute FSeek and signed FSkip into ordinary JSON. Captures and specialization
include local initializer dependencies; uniformity tracks tainted local aliases
and rejects own-byte/cursor-dependent sizes rather than guessing a first row.
General assignments/loops, richer local values and arbitrary callbacks remain
unsupported. These are bounded execution nodes, not an unrestricted C runtime.

Standalone array exports now set `sequential_prefix`: multiple declarations,
locals and seeks execute in one scope; the selected array begins at the restored
final cursor rather than the maximum observed prefix address. Old definitions
without the flag retain positional-prefix semantics. The same flag is declared
by the MCP input schema. Desktop previews, structure edits/reparse, on-demand
pages and the local read-only MCP host reuse the same core implementation.

### Checked mutable integer locals

`assign` updates the nearest lexical integer local through the shared template
parser. Private scalar bindings now distinguish local storage from mapped byte
observations; this is not a UI edit flag or a serialized source capability. A
mapped scalar, bit slice, composite or failed shadowing declaration cannot be
an assignment destination. RHS evaluation uses the same checked signed value
sources as local initialization, then validates the original declared range
before replacing the binding. No bytes or logical cursor are changed. Failed
assignment stops the containing sequence before subsequent source IO.

Assignments have independent field IDs for breakpoints and resource charging,
but introduce no lexical bindings or visible editable rows. Debugging retains
the zero-storage assignment event and refreshes the affected local value when
its declaration remains in the bounded observation window. Candidate locals
are filtered by lexical owner paths so an ended sibling scope is not updated.

The importer lowers standalone integer `=`, all ten arithmetic/bitwise/shift
compound assignment operators and prefix/postfix `++`/`--` into this JSON node.
The lexer distinguishes those operators from adjacent unary arithmetic.
Assignments in value expressions, chains, mapped-field writes, arbitrary calls
and noninteger locals remain explicitly unsupported. Type/byte-order/local
identity is part of a record's capture-specialization key. Ordered record walks
can accumulate into an outer local. Assignment-bearing records currently require
`optimize=false`: random-access stride proof cannot execute outer state changes.
Existing uniform array readers retain deep-cloned prefix captures, unaffected by
later reassignment. This preserves metadata-only open, exact page IO and the
existing source-version fences without inventing a mutable page continuation.

The external `mutable-locals.bt` fixture exercises branch mutation, reassignment,
increment, compound subtraction and a computed cursor skip. It is a normal
unapplied draft in native light/dark/compact capture scenarios, not a host format
branch. Desktop integration tests edit its mapped count, reparse computed widths
and trailer positions, reject local byte editing and restore the original with
one Undo. JSON, ordinary imports, standalone sequential prefixes and the local
read-only MCP host all share the same statement executor. General loops, richer
local values, general callbacks and desktop-connected MCP remain open work.

Acceptance: all 58 all-feature/all-target workspace suites passed (1,205 passed,
zero failed, one ignored); strict workspace Clippy and formatting passed. New
coverage includes every assignment operator, lexical shadowing, signed/range
failures before further IO, ordered outer-state accumulation, frozen published
array captures, sequential standalone prefixes, JSON target validation, retained
debug-local refresh and desktop reparse/Undo without local edit authority.

The optimized GUI passed startup with and without a file argument. Native
light/dark/800x600 screenshots in `artifacts/template-assignment-release/` were
inspected: the mutable-local draft is Complete with zero diagnostics, has two
payload items and trailer 238 at offset 4; compact footer actions remain visible
with bounded scroll areas. Existing 100,000-row and restored-cursor compact
previews also passed. The GUI executable is 21,136,384 bytes; SHA-256
`619a3a88bd7a971cfe3c83015287ab85395d9e749efe7a29ed7de9cddc778795`.

The optimized converter/analysis-host/MCP/array-reader subprocess smokes also
passed. New assignments execute through the read-only MCP boundary, without
source-byte changes. Existing original PCX/GLB/QOI/TGA binary checks and direct
100,000-row and 60,000-row TGA tail paging passed. The corpus remains 4/12,
not expanded `.bt` compatibility. The paired cursor and mutable-local JSON
examples were generated by the release converter and independently validated.

### Ordered template loops

`parser/loops.rs` owns pre-test iteration separately from sequential cursor
execution, scalar bindings and legacy forward-only record walks. A schema-v1
`loop` has a checked signed condition, bounded iteration ceiling, indexed item
and optional separately scoped step. It preserves both final logical cursor
and observed envelope; a computation-only body may stay at the same position.
Each condition test (including the terminating one) and executed body/step node
consumes the shared parser node budget. Reads, result retention, source windows,
staleness and cancellation remain cumulative. An exhausted true loop reports a
diagnostic before executing another body, never silently succeeds.

Compilation expands and validates item/step definitions recursively and admits
the bounded program once; runtime-dependent iteration costs are checked during
execution rather than multiplying independent loop maxima into unusable static
estimates. Uniform-stride proof explicitly rejects loops. Hidden expanded layout
caches inside loop nodes participate in private reader retention accounting.

The importer owns loop syntax and lowering in dedicated parser/lower modules.
It converts `while` and `for` to normal JSON, reuses typed integer initialization
and assignment, and keeps `for` initializer variables visible after the loop in
line with 010 Editor's documented scope. Body locals are gone before the step
executes. `FEof()` lowers to a read-free comparison of logical cursor and source
length; unary logical negation shares the bounded expression grammar. Existing
one-declaration root EOF walks retain their previous paths and behavior. Nested
and computation-only loops share ordinary lexical captures and debug item paths.
Break/continue, do-while, short-circuit logical operators, richer local values and
general callbacks remain open; this is not unrestricted `.bt` interpretation.

Acceptance: all 58 workspace all-feature/all-target suites passed (1,216 passed,
zero failed, one ignored), and strict Clippy passed. Coverage includes nested
loops, EOF forms, post-loop initializer visibility, independent body/step scope,
zero-byte computation, exact iteration/node budgets, fixed-container fences,
indexed cancellation and cursor restore versus high-water envelopes. A desktop
edit/reparse/Undo test proves that removing an iteration retires its old pages
and recomputes following offsets without preserving stale child descriptors.

The optimized GUI passed startup and file-argument smokes. Five native captures
in `artifacts/template-loop-release/` were inspected: the loop fixture reports
Complete/zero diagnostics, two indexed variable-size records, lazy payloads of
one and two bytes and marker 238 at offset 6. Light/dark and 800x600 previews
retain bounded scroll regions and visible Cancel/Save as/Apply actions; existing
large-array and mutable-local compact previews remain valid. The executable is
21,178,368 bytes; SHA-256
`061da8b236b9118ecf10b82584c4cf0621f091c76669382d965934cfc8f53226`.

Fresh release converter/host/MCP/array-reader smokes passed. The ordered fixture
retains two distinct variable records, accumulated locals, a zero-byte while,
marker at 6 and tail at 7. MCP independently executes a bounded two-item loop
with a separate increment step and unchanged source hash. Legacy PCX/GLB/QOI/TGA
binary fixtures, 100,000-record direct paging and original 60,000-row TGA tail
access passed. The external corpus remains 4/12; general callbacks and other
unsupported language constructs are not bypassed. The release-generated
`examples/bt-import/ordered-loops.json` independently conforms to schema-v1.

### Scoped loop exits and post-test execution

The same loop node now supports `post_test`, skipping only the initial condition
for do-while. Private parser flow state implements zero-storage break/continue
without source edit authority or serialized continuation handles. Sequences and
dynamic switches unwind their scopes on transfer; the nearest loop consumes it.
Break skips both step and condition, while continue still executes the separate
for-step. Iteration/read/node/result/cancellation limits are unchanged. Compiler
control validation walks expanded definitions and forbids a transfer escaping
positional structs, fixed-size switches or repeated storage containers; loops
inside those boundaries may still own their own exits.

The importer tracks lexical loop/switch targets and restores scope counters on
error paths. An invalid anonymous record inside a loop must produce a diagnostic,
not underflow the enclosing parse scope. Legacy arm-ending switch breaks keep
their original lowering. Conditional/block-nested switch breaks and struct-only
break semantics remain unsupported rather than being retargeted to an outer
loop. These restrictions do not imply full 010 Editor control-flow compatibility.

Loop labels now expose their source kind/line and item rows show indices. IDs,
paths, source-version fences and editable ranges are unchanged. The external
`controlled-loops.bt` fixture combines a skipped token, early stop and a post-test
continue. Its marker is 238 at 4 and seven lazy payload bytes start at 5; editing
the count to two moves these ranges to 3/4, retires loaded pages, and one Undo
restores the source. No file/game-specific code is introduced.

Acceptance: all 58 workspace all-target/all-feature suites passed (1,227 passed,
zero failed, one ignored), with formatting and strict Clippy passing. New tests
cover for-step execution after continue, skipped steps/post-tests after break,
nested-loop and legacy-switch targets, post-test exact budgets, zero-byte debug
events, source cursor restoration, invalid anonymous-record error unwinding and
compiler rejection of cross-storage/unbound transfers. Desktop edit/reparse,
page retirement and one-Undo restoration remain covered.

The optimized GUI passed startup with and without a file argument. Five native
captures in `artifacts/template-control-release/` were inspected: the new draft
reports Complete/zero diagnostics, three for-iterations and seven lazy payload
bytes, with source-line labels and indexed item names. Light/dark/800x600 views
keep bounded scroll regions and visible footer actions. Existing ordered-loop
and 100,000-record previews remain valid. The executable is 21,193,216 bytes;
SHA-256 `94801d60716dfa1b6d7f491601658c6a14bd6e572133b1a6797d41683c2325c4`.

Fresh release subprocess checks passed for the converter, analysis host, MCP
and array reader. The control fixture confirms marker 238 at 4 and seven payload
bytes at 5. MCP verifies continue still reaches its step, skipped scalar reads
are absent, and post-test break bypasses a deliberately invalid condition while
preserving the source hash. Original PCX/GLB/QOI/TGA binary checks and direct
100,000-record/60,000-row TGA paging passed. The corpus remains 4/12. The new
`controlled-loops.json` and refreshed ordered-loop display labels were produced
by the release converter and validated against schema-v1; normalization confirmed
that the existing ordered example changed only loop names, not IDs or geometry.

### Shared lazy expression compilation and compound predicates

`expression/parser.rs` now compiles the complete bounded grammar into a flat
arena, independently of numeric or typed-value semantics. `expression/program.rs`
executes it with explicit task/value stacks, so long flat chains do not recurse
while evaluating or dropping syntax. Syntax depth (64), work/node count (4,096),
call arity and composite literal limits are checked before execution. The
numeric adapters retain checked u64/i128 arithmetic; typed scripts retain
64-KiB intermediate values and cumulative 1-MiB value work.

Logical `&&`/`||` and right-associative `?:` schedule only selected nodes.
Numeric `!` is explicit in both adapters. Script conditional values retain the
selected type instead of introducing implicit C promotion. The integer compiler
walks every branch to validate syntax, source names and allowed operations;
runtime faults are checked only when reached. No expression grants IO, mutation
or native-call authority to scripts.

`integer_expr/resolved.rs` adapts a lazy name resolver without duplicating
numeric arithmetic. The template parser shares one source-resolution boundary
for raw bytes, immutable metadata, cursor and cached lexical observations.
New lazy expressions resolve each reached name once. Existing expressions
without these operators preserve their original eager raw-then-named read order.
Potentially untaken sources do not reserve parent storage; actual reads still
respect containing windows, cumulative budgets, cancellation and source fences.
An unavailable selected binding never falls back to byte IO.

A general schema-v1 `if` node owns a signed predicate and scoped selected branch.
It shares completed-cursor versus observed-envelope handling, loop transfer
validation, definition expansion, debug traversal and retained-cache accounting.
The importer keeps legacy simple branch paths and lowers richer predicates
through dedicated parser/lower modules. Desktop, CLI and MCP consume the same
ordinary JSON; no format-specific dispatch or new MCP tool is needed. General
enum expressions, richer `.bt` local values, struct exits, complex switch breaks,
callbacks and desktop-connected MCP remain separate gaps.

Acceptance: all 58 workspace all-target/all-feature suites passed (1,241 passed,
zero failed, one ignored), with formatting and strict Clippy passing. Coverage
includes true lazy numeric/typed evaluation, full integer-branch syntax checks,
flat-chain arena work/depth limits, selected input caching, skipped unavailable
sources/bindings, unchanged eager IO, fixed parent windows, branch cursor restore,
compound loop predicates and selected arithmetic faults. A desktop test loads a
page, edits the divisor, checks branch/count/marker changes and page retirement,
then restores the complete source with one Undo.

The optimized GUI passed startup and file-argument smokes. Five native captures
in `artifacts/short-circuit-release/` were inspected: standard/dark previews show
Complete/zero diagnostics, fallback at 1, two payload bytes at 2 and marker 238
at 4; the 800x600 view keeps bounded scroll regions and visible footer actions.
The previous controlled-loop and 100,000-record compact previews remain valid.
The executable is 21,289,472 bytes; SHA-256
`04a87ee972d3fac0a5c7765ae167e49f39cbccd4136044dc04ebd1fb307ebae6`.

Fresh optimized converter/host/MCP/array-reader subprocess checks passed.
Divisor ten selects the other branch, reduces payload length to one and moves
the marker to 3. MCP independently skips out-of-window raw sources and an
unselected invalid-read branch, executes the typed script counterpart and
retains read-only permissions with an unchanged source hash. Original
PCX/GLB/QOI/TGA binary checks and 100,000-record/60,000-row TGA tail paging passed.
The fresh twelve-source corpus remains 4/12; no unsupported code is executed or
bypassed. `examples/bt-import/short-circuit.json` was generated by the release
converter and independently validated against schema-v1. This completes this
expression increment, not the full five-part enhancement goal.

### Scalar presentation and the raw-value boundary

`TemplatePresentation.scalar` declares a recipe over one immutable virtual
member, `raw`. It is not a mapped child or a lexical layout binding. Existing
number/choice/literal operations and the ordinary text validator/renderer are
reused for scalar fields, enum aliases and scalar `presented` types. Optional
integer `number.expr` uses the bounded checked expression engine over the
decoded member; metadata retention includes its source. The importer resolves
callback operands through the shared Type/member resolver, rather than inventing
synthetic record types or storing a global callback execution context.

`StructureField.value` remains the scalar's original displayable raw value;
optional `display_value` carries read-only formatted text. Its storage is
accounted for in result retention, and omitted values preserve the prior wire
shape. Desktop normal/compact/draft trees choose `display_text()`; bounded
tooltips expose raw values, separate copy actions distinguish them, and edit
initialization remains based on raw values. No custom inverse/write callback
is inferred from a formatter. Existing record summaries keep their old contract.

The ordinary parser supplies its already-decoded scalar/float binding through
the virtual member. The packed-page adapter supplies the original ScriptValue.
Both share the IO-free renderer, including checked signed display arithmetic,
numeric output limits, enum predicates and unavailable-text warnings. A warning
does not erase source values, consume storage, change dtype/offsets or grant
edit authority. Cumulative result budgets and page source-version fences remain
in force. Typed page values and downstream script/layout inputs stay raw.

Imported scalar callbacks accept by-value/reference parameters, literal or
bounded return-only branches, and numeric SPrintf recipes; integer operands
support pure checked operators, including guarded conditions. Direct finite
float formatting is supported. Array callbacks, floating display arithmetic,
inline/general functions and write callbacks remain separate language work.

Acceptance: all 58 workspace all-target/all-feature suites passed (1,248 passed,
zero failed, one ignored), with formatting and strict Clippy passing. Coverage
includes scalar/enum/reference callbacks, checked/guarded numeric display,
parenthesized direct floats, unavailable arithmetic/non-finite warnings,
malformed/dead syntax rejection, exact source IO and lazy signed pages with raw
typed values. A desktop test verifies that display `4 shown` leaves the original
count/edit input at 2, invalidates loaded pages after an edit and restores source,
display and layout with one Undo.

The optimized GUI passed startup and file-argument smokes. Five native captures
in `artifacts/scalar-display-release/` were inspected: standard/dark previews
report Complete/zero diagnostics, `4 bytes`, `ready`, `0.50`, lazy signed display
rows `-6 bytes`/`8 bytes`, and marker 238 at 21. The 800x600 view keeps bounded
scroll areas and visible footer actions. Existing short-circuit and 100,000-record
compact previews remain valid. The executable is 21,327,360 bytes; SHA-256
`d7de1452d5296588f7e45ef9cdc881707ec93f156692d554cc4ba00591e259a1`.

Fresh optimized converter/host/MCP/array-reader subprocess checks passed.
Scalar callbacks preserve original edit values and signed lazy page data;
MCP independently checks raw 65/display 130, raw typed page values, script
reads of the original bytes and unchanged read-only permissions/source hash.
Original PCX/GLB/QOI/TGA binary checks and direct 100,000-record/60,000-row TGA
tail paging passed. The corpus remains 4/12; SHP now passes its scalar formatter
but stops at a separate unsupported record-endianness construct. Unsupported
callbacks/code are not bypassed. `scalar-display.json` is release-generated.

Per the updated delivery priority, do not continue expanding BT compatibility
as an open-ended workstream. Retain the verified import subset and ship it;
subsequent work should advance the programmable JSON/script foundation,
integration preparation, architecture and UX. The full five-part goal remains
active, not complete.

### General predicate control and structured script failures

`script/conditions.rs` owns one bounded predicate boundary for full-expression
`if`, `while` and `assert_value`. Grammar-only validation uses the shared arena
parser without resolving names or running semantics; actual conditions reuse
the typed evaluator and one numeric-truth operation. Conditions are capped at
1 KiB. Types/values remain runtime checks, not claims of complete static analysis.

`control_flow/loops.rs` now owns repeat and while frames, nearest-loop transfers
and field-group unwinding. While ends return to the actual header rather than
evaluating an invisible synthetic command. Every header/end/body visit therefore
shares statement/progress/cancellation meters and source-aware debugger stepping.
Calls retain their existing local/loop depths; value-only reducers permit these
pure control commands without gaining read/write authority. Executable JSON
record pages use the same compiled program, not a second looping interpreter.

`ScriptError::diagnostic()` yields a transport-safe typed kind, optional original
source/line and byte-bounded UTF-8 text. Unknown locations stay absent. A shared
capped formatter replaces duplicated fault-string handling. Host/MCP script and
executable-layout faults add optional diagnostic data while retaining error codes
and the old wire shape for other faults. No new MCP tool or desktop connection
is implied.

The script desktop adapter retains a typed task outcome instead of flattening
every worker failure to a string. Error outcomes carry their trusted document
fingerprint privately and are discarded when the source bundle/document changed.
They never carry a committable execution. A dedicated diagnostics view owns
bounded main/library context, read-only library presentation, Unicode/CRLF main
line selection and copy-location actions. Source changes and cancellations clear
the card. Run/Preview/Debug share this adapter; the general job manager remains
independent of scripting error types.

Acceptance: all 59 workspace all-target/all-feature suites passed (1,264 passed,
zero failed, one ignored); formatting and strict Clippy passed. New coverage
checks guarded numeric truth, mixed loops/transfers/group unwinding, exact
predicate budgets/cancellation, atomic assertion failure, original module
locations, byte-bounded UTF-8 diagnostics, JSON indexed record extents and
debug-versus-normal execution parity. Desktop cases reject stale failures,
retain no applicable failed plan, and verify both Unicode/CRLF line ranges and
the actual editor cursor selection. The headless UI test explicitly consumes
its texture deltas.

The optimized GUI passed startup and file-argument smokes. Six native captures
in `artifacts/script-predicate-release/` were inspected. Main/module failures
show the correct original line and bounded source context; 800x600 views keep
footer actions visible. A visual pass removed duplicate Output text when the
error card is present and added Copy error. The successful script previews
two variable-size records and three payload bytes with zero planned edits.
The general JSON array indexes five bytes and displays its second two-byte
record at offset 3, with byte value 67 at 4 and zero diagnostics.

Fresh optimized analysis-host and MCP subprocess checks passed, including
predicate loops/assertions, original module and executable-layout diagnostic
locations, immutable source hashes and rejection of writes. The existing
100,000-record page-only reader smoke also passed. The executable is 21,353,472
bytes; SHA-256
`10785599c8dd2f2c0bead4db6714e886775a352f0a757f4509de0bc79e9e526c`.
This increment advances the general JSON/script/UI/integration foundation;
BT compatibility expansion remains stopped and the full goal remains active.

### Immutable parser-position expression inputs

`script/position.rs` owns a two-u64 snapshot with checked cursor/end ordering
and four read-free queries: `tell()`, `remaining()`, `eof()` and `view_end()`.
It has no `ByteView`, host callbacks, filesystem access or session metadata.
The typed expression adapter accepts this context explicitly; grammar-only
validation still has no context and performs no evaluation. Ordinary locals
remain separate, so a local named `tell` cannot shadow the `tell()` builtin.

The interpreter refreshes the snapshot before each statement and before flow
dispatch, including repeated loop headers, call arguments and returns. Local
scopes copy only the immutable snapshot, not a source handle. A value-only carry
reducer clears the context before dispatch; its functions cannot recover an old
record position. Existing retained-value, statement, access and cancellation
meters are unchanged. EOF queries do not probe sparse pages or mask read errors.

Executable records already run through a fenced `RecordView`; its exclusive
logical end supplies the snapshot. A reserved five-byte span beginning at 1
therefore reports end 6, not byte count 5 or physical file length. Script-local
array reads use their own nested interpreter and leave the caller's position
untouched. This is shared JSON/script behavior, not a format-specific branch.

Debugger watches reconstruct the same snapshot from their existing public cursor
and document binding. No wire fields or source-read authority are added. All
selected frames use the current suspended cursor while retaining distinct local
values/namespaces. Malformed serialized positions fail validation rather than
underflowing. Desktop reference text and external examples explain this boundary.

The bounded-stream fixtures cover count-free binary packets and ASCII records
inside a reserved JSON window, with an untouched following trailer. Tests also
cover u64 limits, empty/clamped cursors, backwards seeks, imported functions,
legacy syntax, short-circuiting, sparse failures, atomic overlay writes, reducers,
debug watches and independent host paging.

Acceptance: all 60 workspace all-target/all-feature suites passed (1,279 passed,
zero failed, one ignored), with formatting and strict Clippy passing. This adds
13 dedicated position tests, one independent-host window test and one desktop
worker/preview test without changing the existing execution/commit contracts.

The optimized GUI passed startup and file-argument smokes. Six native captures
in `artifacts/parser-position-release/` were inspected: normal previews publish
two packets and three payload bytes with zero planned writes; the dark debugger
at source line 11 observes cursor 1, end 5, remaining 4 and EOF 0 without extra
reads. The JSON draft reports Complete/zero diagnostics and 5/5 indexed bytes
inside `[1,6)`. The 800x600 script/debug/template windows retain visible footer
actions and bounded vertical scrolling.

Fresh optimized host, MCP and reader subprocess checks passed. MCP traverses its
selected immutable source with EOF predicates and separately parses `3BCD` plus
a zero-length record inside the reserved `[1,6)` window of a nine-byte source;
the trailer remains at 6, writes are denied and the source hash is unchanged.
The 100,000-record page-only reader and carried variable-record tail reader also
passed. The independent analysis host retains its existing source/lifetime fences.

The distributable is 21,364,736 bytes; SHA-256
`d33709a466fce46913338fa2679f3f0d9c98e4304566c95c05ceb9353420af7c`.
No further BT compatibility or desktop-connected MCP authority was added; the
full five-part goal remains active, not complete.
