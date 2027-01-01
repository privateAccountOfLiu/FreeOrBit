# FreeOrBit Python-to-Rust Parity Ledger

This ledger is the source-of-truth companion to `Scheme.md`. `Complete` means the
Rust workflow is user-visible and covered by automated tests. `Partial` means a
usable subset exists. `Missing` means the Python workflow has no Rust UI yet.

## Main window commands

| Python command | Rust status | Evidence / next gap |
|---|---|---|
| New, Open, multi-file CLI open | Complete | `apps/freeorbit/src/app.rs`, `main.rs` |
| Open Process | Complete/improved | minimum-rights Win32 session, virtual picker, sparse LIVE Hex, Memory Map |
| Open Disk / Volume | Complete/improved | GENERIC_READ-only default device slices, geometry/alignment checks, sector cache, refresh/export and explicit verified/audited sector-safe write-back |
| Save, Save As, atomic replacement | Complete | `document.rs`, document tests |
| Reload (F5) | Complete | reload tests |
| Undo / Redo / Copy / Paste / Cut | Complete | app and document tests |
| Go To offset / VA | Complete/improved | explicit offset/VA/RVA/physical/module modes, PE mapping, session validation and persistent recent history |
| Find / Replace / Replace All | Complete | streaming search/replace tests |
| Checksum / hash | Complete | CRC32, Adler32, MD5, SHA-1/256/512 |
| Compare / matrix | Complete | synchronized hex, ranges and dot plot |
| Hex text import / selection export | Complete | explicit parse/export workflows |
| Convert selection | Complete | text, signed/unsigned integers and float16/32/64 in both byte orders |
| Disassembly | Complete/improved | debounced immutable-snapshot background decode, stale-result rejection, export and navigation |
| ORF / numeric search | Complete/improved | bounded cancellable scans |
| Android debug | Complete/improved core | independent ADB Workbench, bounded discovery/safe argv shell/logcat/pull-open plus isolated Frida sidecar and explicit audited server lifecycle; advanced IL2CPP RPC continues |
| File association | Complete/improved | per-user Open With, idempotent original-handler backups, native type-preserving restore, preservation of detected external ownership/metadata changes, isolated Win32 roundtrip scopes and explicit UAC restart |
| Settings | Complete/improved core | atomic themes, scale, density, row-width/endian defaults, histories, template/tool paths and runtime English/Simplified Chinese shell; deeper technical-window translations continue as presentation polish |
| About / icon / splash | Complete/improved | Win11-style About window, generated runtime icon, and optional build-time PE icon embedding when `windres` is available; no blocking splash by design |

## Editor and dock services

| Python module | Rust status | Evidence / next gap |
|---|---|---|
| `view/hex_editor_view.py` | Complete/improved | 64-bit virtual view, adaptive rows, keyboard/context actions |
| `services/search.py` | Complete/improved | wildcard streaming search and replacement |
| `services/bookmarks.py` | Complete | edit/filter/import/export and legacy JSON |
| `services/byte_tools_dock.py` | Complete/improved | selection or explicit bounded half-open ranges; all edits remain one Undo transaction |
| `services/checksum_dialog.py` | Complete | streaming digest algorithms |
| `services/compare_view.py` | Complete | difference navigation and synchronized view |
| `services/compare_matrix_widget.py` | Complete/improved | bounded dot plot |
| `services/disasm_dock.py` | Complete/improved | Capstone parity, shared cancellable job ownership, bounded output, export/navigation and scroll virtualization |
| `services/orf_window.py` | Complete/improved | bounded result set and cancellation |
| `services/script_runner.py` | Improved safe core, richer language partial | statically linked declaration-only libraries with aliased lexical namespaces and file-aware diagnostics/debugging, bounded owned arrays/records with checked access, immutable updates and paged observation views, shared packed record/union/array types, aliases/integer enums/flags, typed-value DSL functions/isolated locals/returns/recursion, stack-aware Into/Over/Out and read-only frame watches, immutable preview/apply, cumulative cancellation/output/access limits and one-Undo atomic commit; richer programmable layouts, `.bt` syntax and desktop-connected MCP sessions remain open |
| `template/structure_dock.py` | Complete/improved | safe JSON, highlights and fixed writes |

## Template formats

| Python template | Rust status | Notes |
|---|---|---|
| PE DOS/NT/COFF/optional/sections | Complete/improved | safe bounded native parser |
| GIF, JPEG, MP3, MP4, PDF, PNG, WebP, ZIP | Complete/improved | native bounded parsers |
| Arbitrary Python template execution | Replaced | bounded declarative JSON plus offline non-executing static-builder migration/reporting tool |
| 010 Editor `.bt` migration | Partial | non-executing import of packed types, padded unsigned bitfields, integer enums, record-local branches with lexical captures, variable records, declaration-only EOF loops, document-length/compound cached-field count arithmetic and pure display formatters; proven outer-driven uniform arrays use metadata-only `record_array` declarations with direct outer paging and lazy nested member arrays in desktop/host/MCP; static top-level color calls retain unapplied provenance. Original `PCX.bt`, `GLB.bt`, `QOI.bt` and `TGA.bt` passed a 12-file repository probe (4 converted, 8 unsupported). Integer locals, checked reassignment/compound/increment statements and FTell/FSeek/FSkip are implemented, with lexical state, ordered record accumulation and immutable page captures; ordered while/for loops share indexed bodies, separate steps and cumulative budgets; scoped break/continue and do-while share this executor and preserve step/cursor semantics; struct-specific exits, complex switch breaks, richer local values and general callbacks remain open |
| External rules / auto-match registry | Complete/improved | bounded persisted JSON directories, stable matcher auto-apply/manual override and strict legacy static-builder migration complete |

## Platform and remote domains

| Python module/domain | Rust status | Required phase |
|---|---|---|
| `win_process_list.py`, `win_memory.py` | Complete/improved | read-only default minimum-rights sessions, sparse holes, modules, snapshots/LIVE comparison, plus explicit transient-right controlled writes of dirty ranges with PID/module/VA old/new review, typed confirmation, pre-read race rejection, instruction-cache flush, read-back verification, overlay retention and append-only audit |
| `disk_raw.py` | Complete/improved | read-only default PhysicalDrive/volume slices with geometry/cache/export plus Administrator-gated, sector-expanded controlled writes, physical offset/LBA review, typed destructive confirmation, optional lock/dismount, pre-read race rejection, flush, read-back verification, retained overlay and separate audit |
| `win_file_assoc.py`, `win_elevation.py` | Complete/improved | HKCU-only reversible Open-with, quoted command lines, visible admin state, explicit UAC restart and explicit nonpersistent `SeDebugPrivilege` confirmation with `ERROR_NOT_ALL_ASSIGNED` handling |
| `script/editor_api.py` | Complete/improved safe replacement | read/write/fill/xor/cursor/message without Python object-model escape or native handles; statically linked declaration-only libraries with aliased lexical namespaces and file-aware diagnostics/debugging, owned arrays/records with checked access, immutable updates and paged observation views, shared packed record/union/array types, aliases/integer enums/flags, reusable typed-value functions, isolated scopes and programmable nested read-only scalar/byte/text structures share bounded execution/publication budgets; richer programmable layouts and `.bt` compatibility remain incomplete |
| `android_adb.py`, Android UI | Complete/improved | isolated crate, parameter arrays, timeout/cancel/output caps, discovery, logcat and pull/open Workbench; empty-device smoke |
| `android_frida_install.py`, Frida UI | Complete/improved core | isolated bounded sidecar, probes, one-shot attach/spawn, absolute-VA dump, structured ABI/root/version state, local unpacked-ELF version/arch validation, fixed-path push/chmod/start/cleanup, typed risk confirmation and pre-action audit; automatic downloads intentionally replaced by verified local selection |
| IL2CPP bridge/agent workflows | Complete/improved core | bounded local agent selection plus built-in one-shot module inventory/IL2CPP export summary, strict marker JSON, absolute-VA and module+RVA dumps to address-preserving snapshots, output export and deterministic temporary-script cleanup; persistent arbitrary RPC is intentionally not emulated through a fragile CLI REPL |

## Architecture and quality

Runtime-sized packed field arrays now extend the script/template foundation:
`field NAME TYPE` projects shared composites to read-only ranges, while
`field_array NAME ELEMENT COUNT_EXPR` returns an owned runtime-sized array and
its nested range tree. Fixed layouts/aliases, overlapping union views, scoped
types/watches and cumulative result/value/read limits are shared, not implemented
as format-specific branches. See `docs/script-reference.md` and the paired
external `dynamic-record-array` script/JSON examples. Variable-size named record
types now also have a programmable counterpart: `layout` definitions with typed
parameters, conditional/length-dependent members, nested instances and ordered
array groups. Captured fields use the shared retained-value meter; static packed
`types` stay separate. `union_layout` adds parameterized overlapping views
using the same calls, ranges and budgets in scripts and JSON layout arrays.
`.bt` compatibility remains a gap for the desktop template workflow. The read-only core
now provides fixed-layout `PackedArrayView` pages and a fingerprint-bound
structured operation: metadata-only open, u64 total count, exact page-only IO,
128-item/256-node/64-KiB bounds, shared typed decoder, cancellation, sparse-hole
and stale-source rejection. Installed JSON templates now expose this as
`paged_array`: background tree-page loading, exact indexed ranges, bounded
eight-page caches, first/previous/next/last/index navigation and normal scalar
editing with version/epoch/ticket fences. JSON draft Preview and completed debug
results now reuse these pages in a separate read-only tree, with unique preview
identities, source/version fences and no installed-template mutation. Independent
variable-size `layout` instances now have a core `LayoutArrayView` index with
host-private checkpoints, bounded resumable seeking, exact ranges/typed values,
cumulative work/page limits and a read-only capability-gated operation. Top-level
JSON `layout_array` declarations connect it to installed/draft desktop pages,
bounded private index handles and indexing progress with Pause/Resume. Separate
script-local `packed_view` / `layout_view` commands read selected items without
materializing the array. They share the interpreter's cumulative limits and
reuse verified checkpoints for variable records. This does not raise
`field_array` budgets, serialize lazy view handles or implement MCP
transport. See `examples/layout-array/README.md`.

Reserved `span` / `span_from` windows allow executable arrays inside sequences,
structs, switches and repeats. Metadata locates following fields independently
of page work; index IO cannot cross the resolved byte window. Without a reserved
span, nested arrays defer dependent sequence/repeat fields until their indexed
end is verified. Background metadata replay preserves loaded pages and never
decodes their records again. The host API holds source-bound evidence privately.

A separate versioned `AnalysisHost` binds an authorized view, owns one active
template or standalone uniform array plus bounded page/index registries, and
exposes script, template, page and close operations to a non-GUI client.
JSON Lines and the eleven-tool MCP stdio service use an operator-selected
immutable file capture and stable fault codes. Both the desktop executable's
`--mcp-stdio` mode and the standalone example provide byte reads, template
validation, cached static summaries, string paging and two embedded JSON resources.
Live desktop session registration remains separate work.

Shared expression compilation now admits numeric `!`, lazy `&&`/`||` and
right-associative `?:`. Typed scripts preserve the selected value's type;
JSON sources resolve only selected reads/bindings for these expressions while
retaining old eager behavior otherwise. A general schema-v1 `if` node owns
compound imported numeric predicates, selected lexical scopes and actual
cursor extents. It reuses loop-control validation, debugging and source fences.
This is not unrestricted `.bt` interpretation or a live desktop MCP connection.

Scalar read/comment callbacks now lower to the same bounded text data as record
callbacks. An explicit scalar recipe sees only its decoded `raw` value; optional
integer number expressions use the shared checked evaluator. `StructureField`
retains raw `value` and separately publishes `display_value`, including on packed
pages. Layout bindings, typed page values, script reads and raw editing do not
use the display string. Array callbacks, floating display arithmetic and custom
write callbacks remain unsupported; this does not imply full `.bt` compatibility.

The general DSL now has full-expression `if`, bounded `while` and `assert_value`.
They share typed numeric truth, short-circuit grammar and cumulative budgets
across ordinary scripts, functions, reducers and executable JSON layouts.
Repeat/while transfers use one scoped loop module and close inner field groups.
Script errors expose bounded structured source diagnostics; desktop failures
retain source context without committable edits, and read-only host/MCP faults
carry the same optional diagnostic without changing stable error codes.
BT compatibility expansion remains stopped under the current delivery priority.

Read-free parser position expressions (`tell()`, `remaining()`, `eof()`,
`view_end()`) now complement the general control flow. They refresh at statement
boundaries, share function and watch semantics, preserve u64 offsets and respect
executable-array window ends rather than inspecting native file/session metadata.
They do not make sparse bytes readable or grant byte access. Value-only carry
reducers explicitly clear this context. The external bounded-stream JSON fixture
keeps its trailer outside the EOF-driven layout; no format-specific host branch
or further BT compatibility is involved.

Opt-in `carry` supplies a bounded initial value and value-only reducer for
state across records. Index checkpoints atomically retain offset/state pairs;
the ordinary paging UI and CLI reuse them without exposing resume authority.

| Requirement | Status | Evidence / next gap |
|---|---|---|
| 64-bit offsets and positional reads | Complete | `source.rs`, concurrent read tests |
| Stable session/view IDs and capabilities | Complete/improved core | source/session IDs, job ownership and stale-result rejection cover editor/search/digest/disassembly/scripts/process/disk/ADB/Frida operations; ephemeral remote handles are never persisted |
| Immutable logical document snapshots | Complete/improved | logical snapshots plus independent VA-preserving memory-region captures |
| Fixed-length source policy | Complete | model-level tests |
| Unified cancellable job manager | Complete | bounded pool, cancellation, ownership validation, typed results and active-task UI |
| Workspace/autosave/recovery | Complete/improved | bounded atomic `workspace-v1.json`, 10-second autosave, file/untitled tabs with view/bookmark state, ordered expected-byte recovery patches, changed-baseline rejection, corrupt-file quarantine, no native handles, and Binary/Memory/Compare presets |
| Property/model tests | Complete | 2,000 deterministic edits plus undo/redo |
| Repeatable performance baseline | Complete | `cargo run -p freeorbit-core --example performance_baseline --release` |
| Parser/edit fuzz targets | Complete | separate bounded `fuzz/` cargo-fuzz project covers template JSON, common structures, PE, search patterns and edit/undo/redo sequences; local machine currently lacks cargo-fuzz so ordinary tests remain the active gate |
| Strict formatting/tests/Clippy | Complete | workspace commands in `Scheme.md` |
| Windows CI and GUI smoke automation | Complete | pinned Rust quality gate, release artifact upload and deterministic hidden GUI startup smoke |
