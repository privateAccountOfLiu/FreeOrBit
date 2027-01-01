# Read-only analysis host (JSON Lines)

This JSON Lines adapter shares the analysis host with the
[MCP stdio service](../mcp-stdio/README.md). It accepts versioned host
requests directly. Only the operator can select the startup file.

```powershell
cargo build -p freeorbit-core --example analysis_host --release --jobs 1 --target-dir dist
./scripts/smoke-analysis-host.ps1
```

For manual use, start `analysis_host` with one regular file chosen by the
operator (up to 64 MiB). The example captures a copy from a read-only handle,
checks size and modification time during capture, then closes the file. The
copy is fixed for the rest of the process. The reusable Rust `AnalysisHost`
can instead take a larger host-owned `ByteView` with a stable binding.

Write one UTF-8 JSON request per line on stdin; stdout contains one versioned
response per line. EOF closes the host. CRLF is accepted. Malformed JSON and
invalid operations produce a fault without ending the session. An over-limit
line emits `limit_exceeded` and closes the stream without draining the rest.

```jsonl
{"version":1,"operation":{"kind":"describe"}}
{"version":1,"operation":{"kind":"read_bytes","request":{"offset":0,"length":4}}}
{"version":1,"operation":{"kind":"analyze_static","request":{}}}
{"version":1,"operation":{"kind":"search_strings","request":{"region":"RT_DIALOG","page_size":8}}}
```

Success replies contain `version: 1`, `status: "ok"` and a `payload` with
`kind` and `result`. Fault replies contain `status: "error"` and a `payload`
with stable `code` and a bounded diagnostic `message`. Don't match message
strings. Byte offsets and counts are exact JSON integers; use a decoder
that preserves `u64` rather than routing them through floating point.

- `describe` reports the bound source fingerprint, kind and address space.
- `read_bytes`, `validate_template`, `analyze_static` and `search_strings` accept
  the corresponding [MCP arguments](../mcp-stdio/README.md) in `request`.
  Supply `{}` to use defaults for the two static-analysis operations.
  These requests preserve the current template and page cursors.
- `run_script` takes the existing `ScriptRequest` shape as `request`; only
  read-only execution is allowed. Libraries must be supplied as text, not
  opened by the adapter. It returns typed values and observations, never
  write authority or script-local array handles.
- `parse_template` takes `{ "template": { … }, "limits": { … } }` as
  `request` (limits are optional). Success installs one active analysis and
  returns its `analysis_id` plus metadata. Failure leaves the old one active.
- `read_array_page` takes `{ "analysis_id": ID, "path": "…", "start": 0,
  "page_size": 16 }`. It resolves the path using only the host's installed
  declaration. Executable arrays may include a bounded `budget`; repeat a
  `seeking` request unchanged and use `next_start` after a partial page.
  Packed-array field paths are absolute in the tree. Executable page item
  paths are rooted at `items[INDEX]`; the response separately identifies the
  declaration path. Seeking to the declared count verifies an end without
  returning an item page. `analysis_changed` indicates that dependent fields
  were re-evaluated; read the current analysis for fields and diagnostics.
- `get_analysis` takes `{ "analysis_id": ID }` and returns the current tree
  without reading bytes or materializing pages. `close_analysis` takes the
  same request and releases it. Replacing/closing a template rejects old IDs.

The host caps private executable index handles at eight; an evicted index may
need to seek again, but verified dependent fields remain resolved. Canceling
an operation through the Rust API cannot publish a new tree. A fully verified
private checkpoint may survive a canceled metadata replay; retrying can then
resolve the suffix without re-reading record bodies. A changed source binding
invalidates the host. The sequential example CLI has no in-band cancel command;
a future adapter supplies its own per-request cancellation flags and worker
scheduling. It must bind caller authorization before constructing a host.
