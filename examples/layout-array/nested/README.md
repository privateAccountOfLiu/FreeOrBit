# Nested arrays with reserved storage

Open `data.txt` and load
[`layout-nested-array.json`](../../../templates/layout-nested-array.json)
in the Structure pane. Expand **Frame → Packet → Records**. The initial
ASCII digit `7` declares seven bytes of array storage starting at offset 1.
The template caps that declaration at eight bytes.

The two records occupy six of those bytes. Their payloads are `A` and
`BCD`, with the second width carried from the first record. The last reserved
byte is padding. **Trailer** stays at offset 8 and **Frame marker** at offset
9, including before any record page is loaded. After indexing, the array
reports six indexed bytes out of seven reserved bytes.

`span` sets the reserved byte length, or the hard maximum when
`span_from` reads a length from the containing base (the current sequence
cursor for a sequence child). The array's body cannot consume padding beyond
its declared storage or read adjacent fields. Bytes left over after decoding
the declared record count are not checked by the array.

The host definition supplies the same resolved byte window as `byte_len`:

```powershell
cargo run -p freeorbit-core --example layout_array_page -- examples/layout-array/nested/data.txt examples/layout-array/nested/definition.json 1 1 1 4
```

Two one-record batches reach offsets 3 and 7. The tail returns `BCD` at
offset 3, with a four-byte record, while the reserved storage ends at offset
8. The CLI does not decode the padding or trailer. Unknown-extent arrays
without a span use [deferred extent resolution](../deferred/README.md) instead.
