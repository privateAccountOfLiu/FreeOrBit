# Guarded expression-driven records

Load `template.json` with `data.txt` (`2AB1C!Z\n`). Each record starts with one
ASCII digit, asserts the count is at most eight, then uses the shared script
`while` construct to read that many bytes. The first record is `0..3`; the
second is `3..5`. `!Z\n` remains outside the declared two-record array.

Expand Records or open its second page. Indexing, field groups and conditional
assertions use the ordinary read-only executable-layout engine, cumulative
budgets and source-version fences. Invalid lengths fail with a script source
location; they are not truncated or converted to zero. This is an external
generic example, not a built-in file format or a BT adapter.
