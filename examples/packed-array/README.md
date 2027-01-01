# On-demand packed-array pages

This external example treats the first 8192 bytes of **any host-selected file**
as 4096 little-endian words. It does not recognize a file format or add a built-in
application branch. The input must be at least 8192 bytes. From the repository:

```powershell
cargo run -p freeorbit-core --example packed_array_page -- dist/release/freeorbit.exe examples/packed-array/layout.json 4000 16
```

Only items 4000..4015 are decoded: the page reads 32 bytes at offset 8000, returns
sixteen owned records and `next_start: 4016`. Opening the view compiles metadata
without reading source bytes. Adjust `count`/`offset` to the selected source;
the complete declared range must fit, even when requesting only a small page.

`PackedArrayView` is the host-owned, reusable compiled API. The stateless
`PackedArrayPageRequest` and structured `read_packed_array_page` operation expose
the same bounded read to future integrations. Their process-local binding must
come from the selected view; it is neither portable persistent state nor a source
selection/write authorization token.

Each page requests 1..128 items, at most 256 total value nodes (including the page
array), and at most 64 KiB source bytes. The existing 64 KiB retained-value and
32-level limits also apply; use smaller pages for complex types. `next_start`
handles the final shorter page; `start == count` returns an empty terminal page
without backend IO. Short reads, sparse holes, cancellation and stale views fail
instead of returning fabricated values.

The total `count` is u64, not an eagerly allocated array. Packed aliases, records,
overlapping unions, enums, flags, fixed nested arrays and endian-aware scalars use
the same decoder as scripts. Variable-size executable layouts cannot use this
fixed-stride API. They need indexing/checkpoints, which are not implemented here.
This example does not change `field_array`'s owned-value/result budgets or
implement an MCP server. The desktop can now consume the same mechanism through
the installed JSON `paged_array` kind; see
[paged-word-array.json](../../templates/paged-word-array.json) and the
[template guide](../../templates/README.md#on-demand-fixed-layout-arrays).
