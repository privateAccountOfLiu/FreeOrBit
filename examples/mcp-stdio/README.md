# FreeOrBit read-only MCP stdio service

Use FreeOrBit 2.0.2 or later with a client that supports stdio. Set
`command` to the executable's absolute path and pass the two arguments
separately. Replace the sample paths with files you intend the client to read.

```json
{
  "mcpServers": {
    "freeorbit": {
      "command": "D:\\Tools\\FreeOrBit.exe",
      "args": ["--mcp-stdio", "D:\\Samples\\packet.bin"]
    }
  }
}
```

This starts in headless mode. To build both entry points locally:

```powershell
cargo build --locked -p freeorbit --release --target-dir dist
cargo build --locked -p freeorbit-core --example mcp_stdio --release --target-dir dist
```

The standalone `dist/release/examples/mcp_stdio.exe` uses the same implementation
and accepts just the file path. Restart the server to select a different file or
refresh the snapshot. Neither entry point attaches to an open desktop tab.

The process opens an immutable snapshot of one regular file (up to 64 MiB).
Tool arguments cannot change the source, open paths, access process memory
or write bytes. Script libraries are supplied as inline source strings.
The process does not listen on a network socket or edit client settings.

The adapter negotiates MCP versions `2025-11-25` and `2025-06-18`, and
implements `ping`, `tools/list` and `tools/call` after the
[initialization handshake](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle).
It uses [newline-delimited stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports);
stdout contains only protocol frames.

After initialization, use [resources/list and resources/read](https://modelcontextprotocol.io/specification/2025-11-25/server/resources)
to discover and retrieve two built-in JSON texts. The URI allowlist is fixed.
`freeorbit://templates/schema-v1` holds the layout schema and
`freeorbit://templates/checked-packet` holds a runnable template for bytes
`82 41 42 00 21`. Parse the returned `contents[0].text` as JSON and pass it
as `template` to `validate_template` or `parse_template`.

## Tools

- `describe_source`: get the source binding and length.
- `read_bytes` returns uppercase hex and printable ASCII for an exact `offset`
  and `length` (1–4096). Missing bytes and out-of-range requests fail.
- `validate_template` compiles the supplied `template` and reports its ID, name,
  declared span and counts without reading the source or replacing the active tree.
- `analyze_static` reports format, architecture, hashes, PE counts and scan
  metrics. Optional `minimum_characters` is 2–4096 and defaults to 4.
- `search_strings` uses the same scan, cached for the last minimum length.
  Combine literal `contains`, optional `case_sensitive` (default false),
  case-insensitive `region` (e.g. `RT_MENU`), `kind` (e.g. `url`) and `encoding`
  (`utf8`, `utf16_le`, `utf16_be`). Text and region filters each allow up to
  512 UTF-8 bytes. Set `page_size` to 1–64 (default 32) and `start` to a zero-based
  filtered index. Repeat with the same filters and `start = next_start` until
  it is null. `total` counts matched records in the scan, `truncated` flags scan
  limits including the 50,000-result cap. Each item has a byte offset, length,
  encoding, kind, region, character count and text. Very long raw matches display
  the first 4096 characters plus an ellipsis. Use byte reads for full source data.
- `parse_template`: parse inline JSON and create the active analysis.
- `open_template_array`: open a separate uniform `prefix/item/count` array
  definition; seek directly through outer pages at `items`.
- `read_array_page`: use the returned analysis ID and field path. After
  a `seeking` result, call again to continue the same bounded index.
- `get_analysis`: get the updated tree after deferred extents resolve, or
  the standalone array descriptor.
- `run_script`: inspect the snapshot with the bounded read-only DSL.
- `close_analysis`: release the active analysis and its indexes.

The complete versioned analysis response is returned as
`structuredContent`, including tool-level faults. Small successes also
provide a JSON text copy; large results do not duplicate the full payload
in text. There is one active analysis and at most one in-flight tool call.
An additional tool call while busy receives JSON-RPC error `-32001`.

Ordinary JSON `record_array` fields and standalone uniform arrays publish
nested paths only after their parent pages succeed. Eight publishing pages
bound their lifetime; cache eviction/analysis replacement/close revoke old
paths. Private captured observations are never restored from JSON. See
[uniform record arrays](../template-array/README.md).

Ping and matching `notifications/cancelled` are still handled by the
input loop. Cancellation is cooperative; a call already completed may
still return its result. Closing stdin stops the process.

Run the subprocess acceptance test:

```powershell
./scripts/smoke-mcp-stdio.ps1
./scripts/smoke-mcp-stdio.ps1 -Desktop -Executable dist/release/freeorbit.exe
```
