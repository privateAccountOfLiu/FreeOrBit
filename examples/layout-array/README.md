# Indexed variable-size layout arrays

This example uses the shared programmable `layout` engine, not a new format
parser. `definition.json` is a **core indexing-host configuration**, not a
schema-v1 JSON template that can be loaded in the Structure pane. For the desktop,
load [layout-record-array.json](../../templates/layout-record-array.json) against
`data.txt`, expand **Variable records**, and use **Pages…** for indexes/page size.
Installed and unapplied draft trees reuse background paging, with indexing
progress and Pause/Resume. The desktop owns at most eight private index handles
per tree; no checkpoints can be imported from JSON. Executable record fields
are read-only, including in installed templates. `paged_array` still denotes
fixed-size elements; `layout_array` denotes executable variable-size records.

`at`/`at_from` locate a JSON array and `count`/`count_from` bound its
record count. A fixed `span` or bounded `span_from` lets nested arrays reserve
storage without decoding their items. The [nested example](nested/README.md)
combines a length prefix, stateful records and a trailer. The
[deferred example](deferred/README.md) has no span: a sequence waits for an
indexed end before it can locate its trailer. Hosts open template declarations
with `LayoutArrayView::open_declaration` to retain enclosing read fences.
For script-local access, see the separate
[script array-view example](../scripts/lazy-arrays/README.md). Neither workflow
implements `.bt` compatibility or MCP transport.

From the workspace root:

```powershell
cargo run -p freeorbit-core --example layout_array_page -- examples/layout-array/data.txt examples/layout-array/definition.json 6 2 2 8
```

The final two numbers allow two completed/attempted records per work batch and
at most eight batches. Three `seeking` batches retain boundaries 2, 4 and 6;
the fourth reads records 6 and 7 at offsets 16 and 19 with sizes 3 and 5. That
last batch reads exactly eight bytes and reports `array_end` at offset 24.
The text fixture has a trailing newline outside the eight declared records.

Each record starts with an ASCII length digit, then that many UTF-8 bytes.
Version 2 adds a one-byte flag on odd original indexes. This demonstrates
typed parameters, exact u64 indexes, conditional fields and variable extents;
the format is synthetic and never automatically detected by the application.

`layout_array_page` is also built as
`dist/release/examples/layout_array_page.exe` for release acceptance. It retains
one host-owned index while handling its bounded batches, prints bounded progress
to stderr and one complete JSON response to stdout. If max-batches is exhausted,
that response explicitly remains `seeking`; it does not pretend the page is ready.
Starting a new process does not restore checkpoints from previous JSON output.

Core hosts use `LayoutArrayView::open`, then `execute_layout_array_read` with
their own selected byte view/session. Reuse the same index and repeat a `seeking`
request unchanged. Consume a `budget_exhausted` partial page and continue at its
`next_start`. `page_full` and `array_end` distinguish a full page from the real
declared array end. Every returned item carries a typed value and read-only
`items[INDEX]` field tree with absolute ranges.

Limits are per operation: at most 256 record attempts, 1,000 cumulative DSL
statements, 1 MiB source reads, 128 requested page items, 256 returned field
nodes and 64 KiB for the entire serialized response. Smaller work budgets are
allowed. A record that cannot fit a fresh budget fails explicitly. Interrupted
records restart at their verified boundary; partial reads do not become
checkpoints. The index retains at most 256 checkpoints, including the origin,
known array end and current resume boundary. Old intermediate boundaries may
be evicted, so a distant backwards request can need bounded reindexing.

Array instances have independent local scopes. Without `carry`, only constant
typed parameters and the optional original index are passed to invocations.
With `carry`, a private bounded state value travels with the verified boundary;
see the [stateful example](carry/README.md). Reads cannot precede the current
record, and the final cursor must cover its reads/fields; local overlapping
views are valid, but backward final extents and external pointer payloads are
not sequential record boundaries. Empty layouts are allowed without byte IO.

Each opened index has a distinct process-local `index_id`, including when its
source/parameters are identical. Requests echo that identity and the document
binding; replacing a layout/index cannot redirect an old request to new data.
The identity is a freshness fence, not permission to choose a host/source.

Checkpoints are private host state, never deserializable authorization. Results
and requests cannot supply checkpoint offsets. Source identity, instance,
revision, generation and length are checked before/after work. Cancellation,
sparse holes, truncation or invalid records publish no partial page/checkpoint
mutation. Decoding has byte-read permission only: no edit planning, native
handles, filesystem access, host metadata/region inspection or MCP transport.
Hosts still need bounded index lifetimes/counts and scheduling/cancellation.

Declarations/linking are validated at open without reading source data; the
linked program is compiled once per read batch and reused for every record in
that batch. This avoids compilation per skipped item without introducing a
self-referential compiled-program cache or another interpreter.
