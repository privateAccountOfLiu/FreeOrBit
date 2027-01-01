# Uniform template-record arrays

`rows.bt` is a synthetic example of the general template machinery, not a
file-format extension. Its 11-byte header controls the number, shape and size
of records. Each row contains a marker and an on-demand packed pixel array.

## Desktop / ordinary schema-v1 templates

The generated [`rows.json`](rows.json) is also included for direct loading;
it uses the same header/row layout and is not the standalone configuration.

Import the `.bt` file from the Structure panel as usual, or convert it:

```powershell
./dist/release/examples/import_bt_template.exe examples/template-array/rows.bt
```

Uniform, outer-value-driven executable arrays become `record_array` fields.
They use the existing installed/draft structure tree and page controls. A
minimal field kind looks like this (the item is an ordinary template field):

```json
{
  "type": "record_array",
  "count": 100000,
  "item": {
    "id": "row", "name": "Row", "at": 0,
    "kind": { "type": "scalar", "dtype": "u8" }
  }
}
```

`count_from`, when supplied, resolves a previously observed lexical integer
or document-length expression; `count` remains its hard maximum. The item
may contain conditional/sequential fields, reusable layouts, assertions,
packed arrays and further uniform record arrays. Opening the declaration
reads no item bytes: opaque scalar leaves and captured outer observations
prove its stride. Later fields use the checked `count * stride` range.
Seeking to the last row does not walk earlier rows or rerun the header.

An item cannot require its own bytes to determine its extent. Pointers,
variable strings, uncached positional layout inputs and unresolved nested
extents fail the proof. Absolute alignment must remain stable across rows.
Per-record assertions run only when that record is selected. Zero-count
arrays have zero extent and no item prototype is evaluated.

Pages are bounded to 128 records, 256 field nodes, 64 KiB serialized output
and 1 MiB reads; fewer records can fit the node budget. An overlarge result
fails explicitly rather than raising the limits. Reader programs are at most
512 KiB; captured values/readers share a 1 MiB retained-data budget per parse.
The desktop keeps eight loaded pages and protects a loaded child's ancestors
from ordinary cache eviction. At the nesting/cache limit it reports an error.
Replacing/evicting a parent retires its descendant descriptors and caches.
Editing invalidates old readers/results; loaded scalars still use one Undo.

Wire metadata does not serialize private readers or lexical captures. A
deserialized descriptor cannot reopen an array. Integrations retain the
owning analysis and request pages through its source-bound ID and field path.

## Standalone array configuration

The optional `--array` export selects one top-level array independently:

```powershell
./dist/release/examples/import_bt_template.exe examples/template-array/rows.bt --array rows
./dist/release/examples/template_array_page.exe data.bin rows-array.json 99999 1 --inner .pixels 1 1
```

Save the first command's JSON output as `rows-array.json`. This separate
`prefix/item/count` configuration is **not** an installed schema-v1 template.
Converted configurations set `sequential_prefix: true`: prefix declarations,
locals and cursor statements run in one lexical sequence, and the array's
default offset is its final logical cursor (not its largest observed address).
Old configurations without this flag keep positional prefix-field semantics.
The streaming CLI assumes its selected regular file stays unchanged during
the invocation. Its prefix is read once and tail pages use direct u64 offsets.

The stateful host/MCP also accepts `open_template_array`, reads its outer
records at `items`, then accepts only nested paths returned by successful
pages. Up to eight publishing pages retain child paths; eviction or closing
the analysis revokes them. `parse_template` provides the same record paging
inside ordinary JSON templates. The reference MCP process still uses one
operator-selected immutable regular-file capture, not the running desktop.

Run `scripts/smoke-template-arrays.ps1` for 100,000-record CLI acceptance.
An optional unmodified external TGA template exercises 60,000 rows without
adding format knowledge to production code. Nonuniform `.bt` record walks
remain bounded sequential imports; this is not general `.bt` execution.
