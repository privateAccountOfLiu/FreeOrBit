# State carried across records

Open `data.txt` and load
[`layout-carry-array.json`](../../../templates/layout-carry-array.json) in the
Structure pane. Each record uses the width supplied by its predecessor, then
ends with an ASCII digit giving the next width. The seed is one byte. The four
payloads are `A`, `BCD`, `EF` and `G`, at record offsets 0, 2, 6 and 9.
The array occupies 11 bytes; the trailing newline is not a record.

The equivalent core-host example can seek directly to the fourth record:

```powershell
cargo run -p freeorbit-core --example layout_array_page -- examples/layout-array/carry/data.txt examples/layout-array/carry/definition.json 3 1 1 8
```

With one record per batch, the first three batches establish boundaries 1, 2
and 3 at offsets 2, 6 and 9. The fourth returns `G` and reaches offset 11.
The host privately preserves both the offset and next width between batches.
No serialized output can be used to restore checkpoint state.

`carry.initial` is a tagged script value. `carry.reducer` names a function
receiving the old state, parsed item and original index. It returns the next
state. The reducer can use local values, branching, loops and pure helpers,
but cannot read source bytes, move the cursor or publish data. The layout
receives the incoming state after the optional index and before fixed
arguments. See the [script reference](../../../docs/script-reference.md).
