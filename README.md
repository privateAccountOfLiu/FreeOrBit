# FreeOrBit

**2.0.2 · Windows x64**　[Download](https://github.com/privateAccountOfLiu/FreeOrBit/releases/tag/2.0.2) · [Python 1.x source](https://github.com/privateAccountOfLiu/FreeOrBit/tree/legacy/python-1.x)

FreeOrBit 2.0.2 是基于 Rust 的十六进制编辑器和二进制分析工作台。下载 Windows x64 发行包，解压后直接运行 `FreeOrBit.exe`。如需使用旧版 Python 模板，请保留 [1.0.5](https://github.com/privateAccountOfLiu/FreeOrBit/releases/tag/1.0.5)。

![FreeOrBit workbench](docs/workbench.png)

FreeOrBit is a high-performance binary editor and memory analysis workstation written in Rust.

The editor provides a 64-bit virtualized hex view, streaming file access, piece-table editing, undo/redo, and atomic save/save-as behavior.

可用 `FreeOrBit.exe --mcp-stdio "D:\Samples\packet.bin"` 启动只读分析服务。可通过 [MCP](examples/mcp-stdio/README.md) 分页筛选字符串、读取字节并校验[带断言的模板](templates/checked-packet.json)。[中文使用说明](docs/analysis-guide.zh-CN.md)包含客户端配置和测试数据。

Structure analysis supports bounded PE DOS/NT/COFF/optional-header/section-table parsing, built-in recognition for common binary formats, and bounded declarative JSON templates. The runtime does not execute legacy Python templates. See `templates/README.md` and `templates/example-header.json`.

PE metadata also drives RVA/file-offset mapping and entry-point disassembly with architecture and virtual-address detection for common Windows targets.

The bounded script workspace supports typed integer/float/text/byte values and owned arrays/records, checked pure expressions and collection updates, reusable by-value functions, isolated locals, shared packed record/union/array types, aliases/integer enums/flags, statically linked external script libraries with aliased lexical namespaces and file-aware debugging, programmable nested field declarations, preview/apply and call-stack debugging; see [the script reference](docs/script-reference.md). Read-only collection observations are browsable in pages and preserve their full tagged values in plans/watches. Generated binary structures are navigable observations and do not replace JSON templates. JSON drafts support asynchronous preview and field-level debugging; see [the template debugger guide](docs/template-debugger.md). Format-specific examples remain external, opt-in templates or scripts, not built-in application branches. [Supported `.bt` declarations](examples/bt-import/README.md) can be imported into a JSON draft without executing the original template. The [analysis host](examples/analysis-host/README.md) provides local JSON Lines; the [MCP stdio service](examples/mcp-stdio/README.md) shares the same host.

Fixed-layout JSON `paged_array` fields support background, bounded tree pages in both installed templates and unapplied draft previews. `layout_array` fields browse variable-size programmable records with private checkpoints, bounded resumable indexing and Pause/Resume. Nested arrays can reserve storage or defer dependent fields until the index verifies their end. Draft pages and executable-layout records are read-only and discarded when their source, document or editor lifetime changes. See the [desktop examples](examples/layout-array/README.md), including the [deferred trailer](examples/layout-array/deferred/README.md). Scripts separately support [on-demand local views](examples/scripts/lazy-arrays/README.md) with exact indexed reads, owned record values and optional publication of their byte ranges.

The desktop application accepts multiple file paths on the command line for Explorer/file-association launches and can safely reload file-backed tabs from disk with `F5`.

Windows process sessions attach with query/read rights only. Edited LIVE overlays can be written back only through the separate controlled-write review: it shows PID/module/VA and old/new bytes, requires typed confirmation, re-reads before each write, verifies afterward, and appends an audit record under `%LOCALAPPDATA%\FreeOrBit\logs`. Ordinary Save never writes a process.

Raw disks and volumes likewise open read-only. Administrator-only controlled write-back expands edits to complete sectors, shows physical offsets/LBAs, supports optional volume lock/dismount, rechecks the original bytes, flushes and verifies every range, and writes a separate device audit log. Ordinary Save exports a device-slice copy.

Normal no-argument startup restores a bounded `workspace-v1.json` with file/untitled tabs, cursor/scroll/bookmark state and validated autosave patches. Process/device/native handles are never persisted; externally changed files reject recovery instead of receiving stale edits. Binary, Memory and Compare Win11-style workspace presets are available from View.

The panel picker at the right of the document tabs switches tools and layouts. Automatic layout shows one panel below 920 logical points and restores the docked panes when the window widens. Choosing Split panes or Single panel overrides this for the current session. Select a document tab to return to the hex editor. Use `Ctrl+Shift+P` for the command palette, including commands that do not fit on the toolbar.

Hover over a toolbar icon for its command and available shortcut. The ellipsis on narrow windows opens more commands. Click the address in the status bar to jump, or right-click to copy it. Click the byte order to switch between LE and BE.

Messages appear above the status bar at the lower right. Compact windows use a single row. Click a message to see its full text. Copy preserves line breaks. Closing a message leaves background work running. A single task shows its name and progress when available. The cancel button stops all active tasks.

Choose the Compare preset to switch between the comparison and the document in the main pane, with disassembly on the right. Hover over the comparison matrix to see the sampled offset in each file. The horizontal axis refers to file A and the vertical axis to file B.

In ORF, expand Filters for range and matching options. Scroll the window to reach the distribution below the table on narrow screens. Click a current match to navigate or right-click to copy its value.

Click the byte count in the address header to cycle through 8, 16 and 32 bytes per row. Right-click it to return to the row width configured in View. Wider rows scroll horizontally while the vertical scrollbar stays at the edge of the editor.

The optional Frida sidecar supports bounded attach/spawn scripts, structured process/module probes, built-in IL2CPP export summaries, absolute-VA and module+RVA dumps to snapshot tabs, and an explicit audited Android server lifecycle. Server deployment accepts only a locally selected unpacked ELF whose filename matches the probed client version and device ABI; FreeOrBit performs no automatic binary download.

The reconstruction status is tracked in [`docs/PARITY_LEDGER.md`](docs/PARITY_LEDGER.md).

Large fixed-layout arrays also have a read-only on-demand core API: opening a
`PackedArrayView` compiles metadata without reading the full array; bounded page
requests decode only their selected ranges. See the executable
[packed-array example](examples/packed-array/README.md). Installed JSON templates
can declare `paged_array` fields and expand them in the desktop Structure tree,
with background page navigation, bounded caches and ordinary scalar edits; see
[the JSON example](templates/paged-word-array.json). This is separate from owned
script arrays and their paged display; variable layouts use the separate `layout_array` checkpoint index.

Per-user Explorer integration can associate common binary extensions with FreeOrBit (double-click to open) from Tools → File associations, with automatic backup/restore of existing handlers. Files can also be dropped onto the window or the executable icon to open them as tabs.
Repeated registration updates the executable without replacing the original handler backup. Removal preserves unrelated extension metadata and does not overwrite a detected later ownership change by another application. Native roundtrip tests use uniquely owned isolated registry subtrees, not real Explorer registrations.

The Structure pane keeps load/edit/locate actions visible. Template-library selection, folder management, source metadata and detailed diagnostics live in the scrollable **More…** panel; opening it does not displace the field list. Long source names wrap inside a bounded summary, and narrow docks use a single-line sort selector.
Run the deterministic performance baseline with:

```powershell
cargo run -p freeorbit-core --example performance_baseline --release
```

Script-generated range trees also support complete packed composite fields and
expression-counted record arrays; see the external
[dynamic array example](examples/scripts/dynamic-record-array.fobscript).
Parameterized `layout` definitions additionally support version/length-dependent
instances and array groups of variable-size records; see the external
[programmable layout example](examples/scripts/layouts/README.md).

`union_layout` runs named parameterized views from a shared byte origin and
advances by their maximum observed extent. Its typed values and overlapping
field ranges work in scripts, the debugger and read-only JSON layout-array
pages. See the [overlapping-layout example](examples/scripts/unions/README.md).

Executable arrays can opt into `carry`: an initial typed value and a
value-only reducer let one record affect the next. Forward and backward seeks
replay bounded private offset/state checkpoints. See the
[stateful array example](examples/layout-array/carry/README.md).

A fixed or data-derived storage span lets executable arrays nest in JSON
templates without eager record decoding. The
[nested packet example](examples/layout-array/nested/README.md) locates a
trailer after a padded stateful array and fences reads to its reserved bytes.

## On-demand template records

Uniform executable template records now use metadata-only `record_array`
declarations in installed/draft desktop trees and the read-only host/MCP.
Outer page seeks do not scan previous rows or rerun the header. Their nested
arrays are published only by successful parent pages; edits and cache retirement
invalidate old readers. See [the generic example and limits](examples/template-array/README.md).

General expression `if`, budgeted `while` and `assert_value` support guarded
parsers. Read-free `tell()`, `remaining()`, `eof()` and `view_end()` expressions
share the current logical position in scripts and watches. Executable layouts
respect reserved window ends rather than the native file's EOF; see the
[count-free binary script](examples/scripts/bounded-stream.fobscript) and
[bounded JSON stream example](examples/layout-array/bounded-stream/README.md).

## Build

```powershell
cargo run -p freeorbit
```

Build and verify the distributable GUI with:

```powershell
$env:CARGO_TARGET_DIR = "dist"
cargo build -p freeorbit --release
powershell -NoProfile -ExecutionPolicy Bypass -File ./scripts/smoke-gui.ps1
```

Capture the repeatable Win11-style UI visual regression set (light, dark,
minimum-width editor and common dialogs) with:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File ./scripts/capture-ui.ps1
```

Captures are written under `artifacts/ui/`. Screenshot-only startup flags bypass
workspace and settings persistence and are not part of the normal user workflow.

## Workspace

- `apps/freeorbit` contains the native desktop application built with `egui`/`eframe`. See the [application module boundaries](docs/application-architecture.md).
- `crates/freeorbit-core`: UI-independent byte sources and document editing engine.

Licensed under Apache-2.0.
