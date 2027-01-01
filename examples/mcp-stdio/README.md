# FreeOrBit read-only MCP stdio example

`mcp_stdio` is a separate local process for MCP clients. It adapts the same
stateful analysis host used by the JSON Lines example; it does not attach
to the running FreeOrBit desktop application.

Build the executable:

```powershell
cargo build -p freeorbit-core --example mcp_stdio --release --target-dir dist
```

In a client's stdio server configuration, set the command to the absolute
path of `dist/release/examples/mcp_stdio.exe` and give it one argument: the
absolute path of a file you want the client to analyze. Restart the server
to select another source. Do not point the client at sensitive data unless
you intend it to be available to that client.

The process opens an immutable snapshot of one regular file (up to 64 MiB).
Tool arguments cannot change the source, open paths, access process memory
or write bytes. Script libraries are supplied as inline source strings.
The process does not listen on a network socket or edit client settings.

The adapter negotiates MCP versions `2025-11-25` and `2025-06-18`, and
implements `ping`, `tools/list` and `tools/call` after the
[initialization handshake](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle).
It uses [newline-delimited stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports);
stdout contains only protocol frames. Supported tools:

- `describe_source`: get the source binding and length.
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
```
