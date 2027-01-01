# Parameterized overlapping layouts

Open `data.txt` as a binary document. Either run `inspect.fobscript` in
the script workspace (with its adjacent `views.fobscript` library), or load
[`layout-union-array.json`](../../../templates/layout-union-array.json) in the
Structure pane and expand **Records**. The fixture is opt-in, not a built-in
format.

Each record begins with an ASCII length, followed by that many payload bytes
and a trailer. Three views independently interpret the same payload as raw
bytes, UTF-8 text and a leading byte. The first record occupies bytes 0–4:
its payload views all start at offset 1, its union occupies 3 bytes and its
trailer is at offset 4. The second record starts at offset 5 and occupies
3 bytes. Any trailing newline is outside the declared records.

In the script debugger, step into a `view` call to inspect its isolated
`width` parameter. Back in the caller, `$first.payload.text.name` is `"ABC"`.
In the template tree, click a view's field to locate its overlapping bytes.
The JSON template embeds the same declaration-only library; it does not
load files or gain new permissions during parsing.
