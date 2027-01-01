# Read an array without loading it

Open `data.txt` in FreeOrBit, then open `read.fobscript` in the script workspace
and choose **Preview**. The file is a synthetic example; there is no built-in
parser or extension registration.

Each record starts with an ASCII length digit. `layout_view_indexed` declares
three records without reading any of them. `field_item last records 2` finds the
last record by decoding the preceding boundaries and publishes its four-byte
range at `0x5`. Its text is `DEF`. `array_extent` then reports nine bytes, which
the script uses to locate the `!` trailer with a fixed-width `packed_view`.
The script cursor stays at zero and the preview makes no changes.

Set a breakpoint on `let extent array_extent records` and watch `$last.text`
to inspect the returned record. The view itself is not a value, and watches
cannot trigger IO. A breakpoint on the indexed command stops before the
command; indexed decoding is one debugger operation, not a step into each
skipped record.

Use `packed_view` for fixed-width records: even a huge count reads only the
requested element. Cold seeks into variable records must still decode
earlier boundaries and can exhaust the same script step/byte limits. Prefer
an explicit byte span when the enclosing format provides one.
