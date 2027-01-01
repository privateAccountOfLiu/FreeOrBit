# Parsing until the current window ends

Open `data.txt` and load `template.json`. The frame is `!2AB1C?` plus LF.
Its executable layout owns bytes `[1, 6)`, containing `2AB` and `1C`.
The layout reads both records with `while !eof()`; the following `?` at 6 and
LF at 7 are outside that window and stay ordinary JSON fields.

`tell()` is an absolute logical offset. `view_end()` is the exclusive logical
end of the authorized view (6 here), not its byte count (5), nor the native
file size (8). `remaining()` is `view_end() - tell()`. `eof()` is numeric 0/1.
All four functions inspect immutable statement-boundary values without IO or
session metadata access. They do not prove that sparse/live bytes are readable.
The same functions work in ordinary scripts, function arguments and watches.
Value-only carry reducers intentionally have no parser-position context.

The paired `examples/scripts/bounded-stream.fobscript` demonstrates count-free
binary size-prefixed packets against `02 41 42 01 43`, without any built-in
format support or BT import.
