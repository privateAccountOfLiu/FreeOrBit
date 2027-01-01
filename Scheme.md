# FreeOrBit Rust Reconstruction Scheme

## Mission

Rebuild the [Python 1.x edition](https://github.com/privateAccountOfLiu/FreeOrBit/tree/legacy/python-1.x) in Rust as a Windows-first,
high-performance and extensible binary and memory analysis workstation.

The project has three permanent objectives:

1. Implement every user-visible feature of the Python application. A safer or
   more capable replacement is acceptable, but silent feature removal is not.
2. Deliver an enterprise-grade analysis UI with persistent workspaces,
   structured diagnostics, scalable panels and strong keyboard accessibility.
3. Support high-performance file, process-memory, raw-device and remote-device
   workflows without dense copies of large or sparse address spaces.

The fixed distribution artifact is:

`dist\release\freeorbit.exe`

## Engineering Rules

Delivery priority (2026-11-06): BT import is a bounded supplementary path, not
an open-ended prerequisite for shipping. Keep the verified subset and stop
further compatibility expansion in the current workstream. Prioritize runnable
builds and subsequent general JSON/script, integration, architecture and UX work.
Do not claim full BT compatibility from subset tests or corpus conversion counts.

- Use 64-bit offsets and addresses throughout.
- Stream large files and memory regions; never load an entire source by default.
- Long-running search, parse, hash, compare, save and remote operations must not
  block the UI thread.
- Process and disk sessions are read-only by default. Direct writes require
  explicit capability acquisition, confirmation, verification and audit data.
- File save, process write-back, disk write-back and export-copy are distinct
  commands with distinct semantics.
- Keep Win32 unsafe code and native handles outside the UI and core algorithms.
- Bind tools to stable session/view identifiers, never long-lived vector indices.
- Do not execute legacy Python templates in the main process. Prefer bounded JSON,
  sandboxed scripts or an isolated compatibility helper.
- Every increment must pass formatting, workspace tests, strict Clippy, release
  and dist builds, and GUI smoke validation.
- Performance redesigns require benchmarks rather than assumptions.

## Implemented Baseline

### Complete or Improved

- Streaming file source, 64-bit virtualized hex view and Piece Table editing.
- Insert, overwrite, delete, one-step batch edits, undo and redo.
- Atomic Save/Save As, F5 reload, multi-tab and command-line multi-file opening.
- Adaptive 8/16/32-byte Hex and ASCII layout.
- Hex/ASCII search, wildcard search, replace-current and Replace All.
- Full bookmark editing, filtering, multi-delete and legacy JSON compatibility.
- Hashes, byte tools, selection conversion and Hex text import/export.
- Compare view, synchronized scrolling, difference navigation and dot plot.
- ORF and typed numeric search with cancellation and result bounds.
- Capstone multi-architecture disassembly.
- PE32/PE32+ headers, sections, RVA mapping and entry-point VA disassembly.
- Safe bounded JSON templates and common native format parsers.
- Complete keyboard/context navigation, address history and float16 conversion.
- Background cancellable disassembly with stale-result rejection and export.
- Editable highlighted structures, external rules and safe legacy-template migration.
- Persistent Binary/Memory/Compare workspaces, bounded autosave and crash recovery.
- Win11-style light/dark/high-contrast themes, density/scale controls and runtime
  English/Simplified Chinese shell text.
- Sparse Windows process-memory sessions, maps, snapshots and audited controlled
  write-back with pre-read and read-back verification.
- Raw physical-disk/volume slices with sector-safe audited controlled write-back.
- Per-user file association, elevation and explicit nonpersistent debug privilege.
- Bounded user scripting without Python/native-object escape, including
  cursor-relative navigation (`seek`, `skip`, `tell`) and endian-aware typed
  scalar reads for non-sequential binary inspection.
- ADB workstation plus bounded Frida attach/spawn, audited server lifecycle,
  built-in GumJS module/IL2CPP summaries and address-preserving dumps.

## Delivery Phases

## Phase 0: Quality Baseline and Parity Ledger

- Maintain a feature ledger mapping each Python menu, dialog, service and platform
  module to `complete`, `partial` or `missing` Rust functionality.
- Add benchmark coverage for fragmented edits, random viewport reads, save,
  search, numeric scan and ORF throughput.
- Add property tests comparing Document edit sequences against a `Vec<u8>` model.
- Add fuzz targets for templates, structures, PE, search patterns and edits.
- Establish Windows CI and repeatable GUI/distribution smoke scripts.
- Record performance and UI baselines before structural redesign.

Exit criteria: every Python feature is tracked; quality and performance regressions
are measurable.

## Phase 1: Application Decomposition

Extract the monolithic application into:

- `session/`: source/session identity, metadata and lifecycle.
- `commands/`: shared commands used by menus, shortcuts and context menus.
- `jobs/`: bounded background execution and result ownership.
- `persistence/`: settings/workspace DTOs and atomic writes.
- `platform/`: safe adapters, with Win32 code in a dedicated crate later.
- `ui/shell.rs`, `ui/hex_view.rs`, `ui/tabs.rs`, `ui/status_bar.rs`.
- Tool-specific panel/window state modules.

Introduce stable `SessionId`, `ViewId`, `SessionKind`, `AddressSpace`,
`SessionCapabilities`, `DocumentViewState` and `SourceGeneration`.

Exit criteria: `FreeOrBitApp::update` composes views and dispatches actions; tool
lifecycle is not tied to tab indices; behavior remains unchanged.

## Phase 2: Source, Snapshot and Document Scalability

- Define exact positional-read and partial-read semantics for `ByteSource`.
- Add source identity, generation, richer capabilities and regions/segments.
- Replace shared seek-cursor file reads with concurrent positional reads.
- Add `ByteView` and immutable `DocumentSnapshot`.
- Make algorithms operate on snapshots without copying whole ranges.
- Enforce fixed-length source policy in the Document layer.
- Add history memory budgets and prepare block/spool-backed large edits.

Exit criteria: concurrent reads are safe; background tasks see stable revisions;
fixed sources cannot resize; large scans do not need complete copies.

## Phase 3: Unified Job System

Implement a bounded `JobManager` with job IDs, cancellation, progress, batched
results, session/revision/generation identity and repaint notification.

Migrate in order: ORF, numeric search, ordinary search, digest, compare, structure
parsing, disassembly, save/export and large byte transforms.

Exit criteria: expensive operations keep the UI responsive; shutdown reclaims
workers; stale results are rejected or clearly marked.

## Phase 4: Enterprise Workspace UI

- Preserve the current restrained light visual language while tokenizing colors.
- Add a dock workspace: Explorer/Bookmarks/Structure on the left,
  Hex/Disassembly/Memory Map in the center, Inspector/Source Details on the right,
  and Results/Tasks/Diagnostics at the bottom.
- Add Binary, Memory and Compare layout presets and persistent custom layouts.
- Add scalable session tabs with overflow, reorder, close variants and source state.
- Create one command registry and `Ctrl+Shift+P` command palette.
- Add structured notifications, diagnostics and concurrent task status.
- Add virtualized tables for processes, regions and large result sets.

Exit criteria: all panels can be hidden/recovered, layouts persist, large lists are
virtualized and the Hex editor keeps adequate space.

## Phase 5: Editor and Analysis Parity Polish

- Hex context menu: copy Hex/ASCII/address, paste, export, convert, bookmark,
  disassemble and structure actions.
- Home/End/PageUp/PageDown, Tab mode toggle and optional nibble navigation.
- Go To dialog with history and file/VA/RVA/module/physical address modes.
- float16 conversion and manual byte-tool ranges.
- Structure field hover path and range highlight in Hex.
- Debounced background disassembly following cursor, selection, architecture and
  revision; ASM/TXT export; instruction-to-file navigation.
- Virtualize disassembly, search, ORF, numeric, bookmark and structure result views.
- Add accessible names/focus and an optional screen-reader Hex table mode.

Exit criteria: original editor interactions are covered and analysis navigation is
bidirectional without blocking the UI.

## Phase 6: Settings, Persistence, Theme and I18n

Store versioned data under `%LOCALAPPDATA%\FreeOrBit`:

- `settings-v1.json`, `workspace-v1.json`, `logs/`, `cache/`, `autosave/`,
  `plugins/`.

Implement runtime English/Simplified Chinese, System/Light/Dark/High Contrast,
fonts, scaling, density, bytes-per-row policy, endian/address defaults, task limits,
recent files, Go To history, layouts, template directories and accessibility.

Use atomic writes, migrations, validation and corruption recovery. Never persist
live handles.

Exit criteria: language/theme/layout survive restart and damaged configuration does
not prevent startup.

## Phase 7: Editable Structures and Template Ecosystem

- Add symmetric scalar/bytes encoding with range and endian validation.
- Apply a field write as one undoable edit and immediately reparse.
- Add external template directories, registration, magic/extension auto-match,
  manual override, built-in chooser and last-template persistence.
- Add a Python-template migration/reporting utility for declarative templates.
- Bound template file size, parse time, output and resource consumption.

Exit criteria: fields are safely editable; templates auto-match predictably; no
arbitrary Python executes in the main process.

## Phase 8: Read-Only Windows Process Sessions

Add a `freeorbit-windows` crate containing isolated Win32/unsafe code and RAII
handles. Implement process/application/window discovery, architecture, modules,
`VirtualQueryEx`, minimum-rights `OpenProcess`, `ReadProcessMemory` and rich errors.

Build a virtualized process picker and sparse live Session with region map, module
RVA, page cache, partial/unreadable bytes, LIVE/DISCONNECTED state, refresh,
reconnect, snapshot and export.

Exit criteria: target exit and inaccessible regions are safe; no dense 0-to-max-VA
allocation; default attach requests no write access.

## Phase 9: Memory Map, Snapshots and Live Comparison

- Region table with Start/End/Size/State/Protection/Type/Module/Section/Path.
- R/W/X/Guard/Image/Mapped/Private filtering and module grouping.
- Follow cursor, double-click navigation, region search/export/bookmark.
- Snapshot region/module/all readable memory.
- Compare live memory to snapshots and highlight changed/stale bytes.

Exit criteria: large maps are virtualized, holes remain sparse and snapshots can be
saved/analyzed as independent read-only sessions.

## Phase 10: Controlled Process Writes

- Explicitly acquire write rights per session.
- Track and write dirty ranges only.
- Re-read before write; display PID/module/VA/old/new bytes.
- Confirm, `WriteProcessMemory`, flush instruction cache where needed, verify and
  audit every operation.
- Keep failed writes in the overlay and label Undo as best effort for live targets.

Exit criteria: normal Save never writes a process; Save As exports; races are not
silently overwritten.

## Phase 11: Raw Disk and Volume Sessions

- PhysicalDrive/volume paths, geometry, sector sizes, partition data, offset/LBA.
- Fixed-length, read-only default sessions with refresh, export, search and parsing.
- Controlled write mode with administrator status, destructive warnings, alignment,
  optional lock/dismount, dirty-range flush and verification.

Exit criteria: read-only mode cannot write; unaligned/out-of-range operations fail in
the platform/core layer; write failure retains overlays.

## Phase 12: Windows Integration

- HKCU Open-with registration/detection/removal.
- Optional UAC `runas` restart and visible administrator state.
- Explicit, nonautomatic `SeDebugPrivilege` workflow.
- Embedded icon, About dialog, native startup errors and optional splash.

Exit criteria: file association requires no administrator rights and quoted command
lines handle spaces safely.

## Phase 13: Safe Scripting and Extensions

Prefer bounded Rhai/Lua or WASM. If exact Python compatibility is required, use an
isolated helper process with narrow, versioned IPC rather than unrestricted embedded
CPython.

Expose `editor.read`, `write`, cursor access, messages, session metadata and region
queries through capabilities. Add CPU/time/memory/output limits, cancellation,
read-only snapshots by default and one undo transaction per script.

Never expose native handles. Run native extensions out of process.

Exit criteria: infinite scripts terminate; permissions are enforced; script failure
cannot corrupt application state.

## Phase 14: Android and ADB

- Configurable ADB path and device serial.
- Device/package/process discovery, shell, logs and cancellable background tasks.
- Import device files/dumps as memory sessions.
- Strict argument passing, timeout and output limits; no shell-string concatenation.

Exit criteria: ADB works independently of Frida and device disconnects are safe.

## Phase 15: Frida and IL2CPP

- Choose version-isolated native binding or sidecar architecture.
- Environment/version/root/server probes.
- Official HTTPS download, architecture/version/checksum validation and XZ unpack.
- Push/chmod/start/stop with risk acknowledgement.
- USB/serial/remote, attach/spawn and advanced argv/env/cwd/stdio/realm options.
- GumJS editor/logs, import/export, RPC, VA/RVA dumps and Memory Session creation.
- IL2CPP bridge/agents, cleanup and reconnect.

Exit criteria: unavailable or incompatible Frida does not affect other features;
remote input is bounded and safely quoted; sessions clean up deterministically.

## Phase 16: Advanced Performance and New Capabilities

Add only with benchmark justification:

- Indexed Piece Tree/B-tree and block/spool-backed history.
- Split Hex/Disassembly views, pointer follow/chains and cross-session search.
- Entropy/string/difference maps, rule scanning and reports.
- PE imports/exports/relocations/resources; ELF and Mach-O.
- Minidump/crash-dump sessions and module snapshot timelines.
- Richer cross-session analysis maps and crash-dump timelines building on the
  implemented bounded workspace autosave and recovery foundation.

## Parity Ledger

Update this table whenever a feature changes.

| Domain | Status | Next gap |
|---|---|---|
| File editor/model | Complete/improved | Immutable snapshots and benchmarks; concurrent positional FileSource reads complete |
| Hex editor | Complete/improved | Virtualized 64-bit editing, keyboard/context navigation and offset/VA/RVA/physical/module addressing |
| File lifecycle | Complete | Background save |
| Search/replace | Complete/improved | Shared background jobs |
| Bookmarks | Complete/improved | Workspace persistence and legacy JSON import/export |
| Hash/byte tools | Complete | Manual ranges/background work |
| Selection conversion | Complete | Integer and float16/32/64 conversion in both byte orders |
| Compare | Complete | Background setup/virtual results |
| ORF/numeric | Complete/improved | Shared jobs/snapshots |
| Disassembly | Complete/improved | Background job, stale-result rejection, virtualized results, auto-refresh/export/navigation |
| PE analysis | Complete/improved | Imports/exports/resources |
| Built-in structures | Complete/improved | Fixed-length scalar/Hex/ASCII editing, Hex range highlight and hover paths complete |
| External templates | Improved, still incomplete | Registry, auto-match, safe static legacy migration, fixed-length writes, ordered conditions, byte and unsigned-scalar assertions, sequential fields and byte alignment, shared packed record/union/array types, aliases/integer enums/flags, named reusable struct/sequence layouts with bounded acyclic expansion, asynchronous draft preview/navigation without applying, field-path breakpoints with Into/Over/Out/Pause/Continue/Stop and bounded pure watches, length-prefixed and bounded NUL-terminated strings, bounded sentinel/count/bitmask repeats, strict switches, and checked multi-source expressions for lengths/counts/selectors/offsets/conditions; richer control flow, unrestricted functions and 010 Editor `.bt` compatibility remain open |
| Settings/i18n/theme | Complete/improved | Atomic settings, Win11-style themes, scale/density and runtime bilingual shell |
| Dock workspace | Complete/improved | Persistent Binary/Memory/Compare layouts and bounded recovery |
| Process memory | Complete/improved | Sparse LIVE sessions, maps, snapshots and verified/audited controlled writes |
| Memory map/snapshots | Complete/improved | Virtualized regions, refresh and address-preserving captures |
| Raw disk | Complete/improved | Read-only default slices plus sector-aligned verified/audited controlled writes |
| Windows integration | Complete/improved | File association, UAC restart, privilege and icon resource workflows |
| User scripting | Improved, still incomplete | Bounded DSL with conditions, repeats and budgeted `break`/`continue`, reusable typed-value functions/parameters/isolated locals/returns and bounded recursion, signed/float/text/bytes locals, statically linked declaration-only script libraries with aliased lexical namespaces and file-aware diagnostics/debugging, owned arrays/records with checked access, immutable updates and paged observation views, shared packed record/union/array types, aliases/integer enums/flags and qualified constants, checked pure value expressions/conversions, shared retained-scope budgets, typed overlay writes and range-bound published results, programmable nested scalar/byte/text field declarations with shared node/retained-data budgets and group unwinding, version-bound preview/apply, Into/Over/Out/breakpoint/pause/continue/stop with frame-local watches and selectable call stacks, shared binding/suspension transport with JSON template debugging, immutable planning and atomic one-Undo commit; richer programmable layouts, `.bt` compatibility and desktop-connected MCP sessions remain open |
| Android/ADB | Complete/improved | Discovery, shell/logcat/pull-open and isolated cancellable jobs |
| Frida/IL2CPP | Complete/improved safe core | Attach/spawn, audited local server, built-in bounded agents and snapshot dumps |

## Universal Definition of Done

Parser expressions now include read-free `tell()`, `remaining()`, `eof()` and
`view_end()` inputs. Ordinary scripts and JSON executable record windows reuse
the same statement-boundary snapshot, checked arithmetic and pure expression
evaluator. Position observations do not expose session labels/regions or grant
byte IO; pure carry reducers remain position-free. Whole-view EOF and a reserved
layout window's exclusive end are distinct. This advances the general parser,
debugger and integration foundation without expanding BT compatibility.

General scripts now also support full-expression `if`, predicate `while` and
`assert_value`, sharing typed numeric truth and bounded execution with JSON
record layouts. Repeated predicate tests remain debugger-visible and budgeted.
Failures retain original main/library locations through structured diagnostics,
bounded desktop context/navigation and optional host/MCP fault data. These are
general DSL capabilities, not further BT syntax expansion or a declaration of
full five-part completion.

Uniform, outer-observation-driven template records now have schema-v1
`record_array` declarations, reusing the standalone metadata-only stride proof
and direct page reader. Ordinary `.bt` imports and desktop installed/draft trees
use them without sequentially expanding the outer rows. Page-owned descendant
descriptors, edit/revision fences and private reader budgets are shared with
the read-only host/MCP boundary. This does not implement item-dependent fixed
stride inference, unrestricted `.bt` control flow or general callbacks;
the full five-part enhancement goal remains unfinished.

The latest programmable-layout increment adds shared composite `field` trees
and expression-counted `field_array` observations, with exact packed/overlapping
ranges and owned locals. Read-only observations use existing cumulative limits;
they are not variable-size named types, lazy large arrays or `.bt` compatibility.
External synthetic script/JSON fixtures remain opt-in, not host format branches.
Parameterized `layout` / `field_layout` now also supports executable variable-size
records and array groups with independent item extents. Functions/layouts share
call/definition/retained-value budgets; parameters/computed locals are not returned
as fields. `union_layout` calls named views at the same origin and advances
by their maximum actual extent, in scripts and indexed JSON layout arrays.
This does not implement `.bt`.

Fixed-layout arrays now additionally have a host-owned metadata-only
`PackedArrayView` and a bound structured page request. A u64 total count does not
materialize its elements: only explicitly requested pages are read/decoded, under
128-item/256-node/64-KiB page limits and the existing value depth/storage budget.
Installed JSON `paged_array` fields now connect this API to background desktop
tree pages, bounded caches, integer-exact page navigation and ordinary scalar
edits. Draft Preview and completed debug results share this paging controller
with separate identities and a read-only tree, without installing the draft.
Independent variable-size layouts now also have a core host-owned checkpoint
index with bounded resumable scans and read-only page observations. Top-level
JSON `layout_array` fields now reuse this index in installed/draft desktop trees,
with bounded background batches, private handles and progress/Pause/Resume.
An opt-in value-only reducer carries bounded typed state between records;
checkpoints retain offset/state pairs and replay them after eviction.
Nested arrays can reserve a known storage span, including a length resolved
from a checked prefix; later fields parse without eager record reads.
Nested declarations without a reserved span defer dependent fields until the
bound index verifies the actual end. Installed and draft trees replay bounded
metadata in background without decoding those records twice. Explicit storage
and stride boundaries still fence reads. Script-local `packed_view` and
`layout_view` use exact on-demand access and can publish record ranges without
turning the view into a serializable value. Both use cumulative script limits;
ordinary owned-value limits are unchanged.

Explicit `.bt` import converts a documented declaration subset to ordinary
JSON drafts, specializing packed types per instance byte order and mapping
supported arrays to `paged_array`. Tagged and typedef integer enums use the
shared named-type catalog. Bounded `if` and `switch` declarations reuse one
previously parsed integer, accept earlier enum constants, and advance by the chosen arm's
actual extent. Literal labels and comments survive on packed members and
in pages; pure read/comment formatters translate to bounded record text.
Other callbacks and layout-changing attributes are rejected. Single variable-length
structure instances reuse JSON sequences with member-scoped counts.
Bounded single-declaration EOF loops and explicit unoptimized variable
arrays use consecutive records with no guessed stride.
Default padded unsigned bitfields share a packed type representation with
JSON templates, array pages and typed scripts.
Checked array-size arithmetic over `FileSize()` and fixed-type `sizeof`
reuses a read-free JSON document-length value source. Pure display
conditionals lower to ordered text choices over decoded integer members.
Array counts and branch selectors can reuse nested record members and
packed bit slices at their actual parsed locations. Struct bodies can
contain branches and capture previously mapped enclosing declarations;
conditional records use the selected arm's actual extent, not a guessed
stride.
Bounded numeric record text and pure script `number_text` share one
renderer for exact integers, hexadecimal, width/zero padding and fixed
float precision. Unsupported formats and non-finite numeric formatting
fail explicitly; they do not change layout or grant write authority.
Data-only `presented` named types carry record summaries and computed
comments through nested layouts and fixed-stride pages. Page text uses
decoded values without extra source IO; page-scoped display warnings
are replaced with the page rather than accumulating.
Return-only `switch` and `if` display callbacks lower to ordered numeric
text predicates, including grouped labels and explicit unavailable
return paths. Pure scalar-parameter read/comment callbacks now use an explicit
scalar presentation recipe and separate `display_value` from the original
editable value. Integer display arithmetic shares checked expression semantics;
array callbacks, floating display arithmetic and custom write callbacks remain open.
Text recipes can traverse exact-ID member paths and terminal unsigned bit
slices. The importer shares member resolution with layout operands;
normal and paged text reuse typed values, preserving raw edit metadata
and source-version fences.
The 12-source upstream corpus now converts PCX, GLB, QOI and TGA unchanged;
struct-specific exits, complex switch breaks, richer local values, general callbacks and full compatibility
remain open.
Unsupported code produces source
locations and is never executed. This is not a complete `.bt` interpreter.

For integrations, a read-only host binds one immutable view and owns
template analysis IDs, array indices and verified extents. The standalone
JSON Lines and MCP stdio examples share this boundary and stable error codes.
The local MCP process exposes source description, template parsing, array
paging and read-only scripting, without desktop state or a network listener.
Only the operator selects the source at startup.

Ordered pre-test JSON `loop` execution now backs imported `while` and `for`,
including nested/empty/computation-only bodies, separately scoped steps,
post-loop initializer visibility and read-free `FEof()` conditions. Runtime
iteration, node/read/result and cancellation bounds remain explicit. These
loops now support scoped break/continue and post-test do-while execution.
Shared bounded expression compilation additionally supports short-circuit
`&&`/`||`, `?:` and compound numeric `if` predicates. Only selected expression
inputs are resolved; old non-lazy sources retain their eager contract. Typed
scripts preserve the selected value's type. Richer `.bt` local values,
struct-specific exits, complex switch breaks, arbitrary callbacks and full
compatibility remain open, as does live desktop MCP registration.

FreeOrBit is complete only when:

- Every Python feature is `Complete` or replaced by a documented safer/stronger
  workflow.
- File, process, disk, dump, ADB and Frida data use a coherent Session model.
- The UI provides persistent enterprise workspace layouts, settings, tasks and
  diagnostics.
- Large operations remain responsive and cancellable.
- Process/disk writes are disabled by default, verified and audited.
- Parsers, templates, scripts and plugins have explicit resource boundaries.
- Workspace tests, strict Clippy, release/dist builds and GUI smoke tests pass.
