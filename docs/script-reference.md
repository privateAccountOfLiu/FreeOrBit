# FreeOrBit script reference

Scripts run against a document snapshot. Successful writes are applied as one
undoable batch; saving to a file or writing back to a process/device remains a
separate operation. A failed script does not commit its planned edits.

The desktop workspace offers **Preview**, **Apply preview**, and **Run**.
Preview executes against the current snapshot and retains its trusted plan
without changing the document or adding an Undo step. It shows planned
overwrite ranges, published results and final variables. Preview results may
contain values from the planned overlay; the document still contains its
original bytes until applied. Range navigation locates the corresponding
document bytes. Apply preview commits that same plan as one Undo step and then
discards the pending plan. Editing the script, changing the document or closing
its session invalidates the preview; preview again before applying. Run keeps
the direct execute-and-apply workflow. Cancellation and failures discard the
pending execution.

Failures now retain a structured diagnostic instead of relying on parsing an
error string. The desktop shows the original main/library location and a bounded
source excerpt; **Go to line** selects the main-script line using Unicode
character offsets, including CRLF sources. Library snapshots remain read-only.
Editing/reloading sources clears the old diagnostic; in-flight results from a
different source bundle or document revision are discarded. Failed runs/debug
sessions never retain an applicable preview or commit earlier planned writes.
Integrations can call `ScriptError::diagnostic()` for the same typed kind,
optional source/one-based line and UTF-8-bounded message. Locations are omitted
when unknown, not guessed from statement progress. Host/MCP script and executable
layout faults optionally include this `diagnostic`; existing fault codes remain
unchanged and non-script faults keep their previous JSON shape.

## Desktop debugger

**Debug** runs the same bounded interpreter on the same immutable snapshot as
Preview. Open **Debugger settings** to enter up to 64 comma-separated one-based
source line numbers. By default it pauses before the first statement. Clear
**Pause before the first statement** to run directly to a breakpoint. Blank,
comment, function/type-declaration and out-of-range lines are rejected; ordinary commands in untaken
branches do not trigger breakpoints. Breakpoints are fixed for that execution.

When paused, **Into** advances one active command or conditional boundary and
enters calls. **Over** advances without entering called functions; **Out** runs
until the current function returns (at main scope, it runs to completion).
Explicit breakpoints and Pause still interrupt Over and Out. **Continue** runs
to the next breakpoint, and **Stop** discards all planned
changes. Loop breakpoints stop on every visit. **Pause** requests suspension at
the next active statement boundary; it does not interrupt a positional read in
the middle. Skipped statements still consume the interpreter's statement budget.

The pause card shows the next source line, a bounded source-context excerpt,
cursor, visited-statement count, accessed bytes and planned-byte count. Variables
and published results reflect the already executed overlay, not committed bytes.
**Call stack** lists main through the active function, with each caller's suspended
call-site line. Select a frame to inspect its locals and source context;
selection never resumes execution. Each new pause selects the active frame again.
**Watch expression** evaluates pure typed expressions over the selected frame's locals
(for example `($count + 1) * 4`). It cannot read bytes, execute commands or assign
variables. Expressions are limited to 1 KiB and the normal expression depth/work
bounds. **Go to debug cursor** navigates the original document without editing it.

Successful debugging ends as a preview that can be applied, not an automatic commit.
**Apply preview** then commits one Undo step. Source/document changes, closing
the source session or closing the debugger window cancel suspended execution.
Cancellation is polled while waiting for commands, including during shutdown.
Only one pause state and one command are queued; no unbounded trace is retained.
A paused debugger occupies one background worker, so stop it when no longer needed.
The task notice marks paused work separately and only animates for running jobs.

Core integrations can use `debug_script_with_progress_in_environment`,
`ScriptDebugOptions`, `ScriptDebugControl`, and serializable `ScriptDebugState`
and `ScriptDebugCommand` values. The host owns suspension, authorization and
cancellation; serialized states do not authorize edits. The read-only structured
analysis endpoint is unchanged. There is no MCP debugger transport yet.

This implements the bounded DSL's stepping, function-stack and read-only-watch
workflow, not editable watches, arbitrary native functions or `.bt` execution.
JSON-template field debugging is documented separately in
[the template debugger guide](template-debugger.md).
The broader reference workflow is described in the
[010 Editor debugger manual](https://www.sweetscape.com/010editor/manual/Debug.htm).

One command per line. Empty lines and lines beginning with `#` are ignored.
Offsets, lengths and byte values accept bounded unsigned expressions. Besides
decimal, `0x` hexadecimal, `0b` binary and `0o` octal integers, expressions support `$NAME`,
parentheses, `+ - * / %`, bitwise `& | ^`, shifts `<< >>`, comparisons,
numeric `!`, short-circuit `&&` / `||`, and conditional `?:`.

Use a single `_` between integer digits for readability. Integer expression
helpers are shared with [JSON templates](../templates/README.md). They include
`min`, `max`, `clamp`, `bits` (low bit first), `ceil_div` for nonnegative
sizes and `align_up` for power-of-two boundaries. All-unsigned arguments
produce a checked unsigned result. Signed inputs require a result fitting i64.

```text
let word align_up(ceil_div(9,2),4)
assert_value bits(0b1111_1111,4,4)==0o17 && clamp($word,1,16)==8
```

## Reusable scalar types and integer enums

Type declarations are top-level compile-time metadata, not visited statements
or executable breakpoint locations. Forward references are allowed. Declarations
inside functions, branches or structures are rejected even on an inactive path.

```text
typedef ResultCode State
typedef Count u16be
enum State i16le
member Error -1
member Idle
member Ready
endenum
struct record
field state ResultCode
field count Count
endstruct
let again read_typed_at ResultCode 0
if_eq $state $State.Error
message Error
endif
# Only when the host grants edit_overlay; still just a planned overlay:
write_typed ResultCode 0 $State.Ready
```

`typedef NAME TYPE` aliases a primitive scalar, another alias, or an integer
enum. It does not yet alias a composite value or reusable structure definition.
`enum NAME INTEGER_TYPE` fixes integer width and byte order. Its storage may be
an alias of a plain integer, but not a float or another enum. `member NAME
[LITERAL]` accepts decimal or signed `0x` literals; an omitted value starts at
zero or increments the preceding member. Values must fit the resolved storage,
including automatic increments. `endenum` closes the declaration. Duplicate
member names and cycles/unknown references are compile errors, including unused
declarations. Equal numeric members are allowed; displayed labels select the
first lexicographic name deterministically. Unknown numbers remain valid raw
observations; an enum is not a strict membership assertion.

`$State.Ready` and `$ResultCode.Ready` are read-only qualified constants. They
work in expressions, comparisons, function scopes and selected-frame watches,
without creating mutable locals. Field/read assignments contain ordinary signed
or unsigned numeric values; named type identity and matching members are retained
in scalar publications and generated structure nodes, not a new composite value.
Floating aliases retain the normal float read/write behavior.

JSON `presented` types may also wrap a scalar with `presentation.scalar:true`.
This is display metadata over an immutable `raw` observation, not a transformed
numeric type: script reads, arithmetic and typed values retain the underlying
number. Template catalogs are not implicitly injected into script declarations;
script typed reads use their own declared storage type and the original bytes.
Paged structure responses may expose a separate `display_value` without
changing their typed `page.values`. Use the pure `number_text` formatter when a
script itself needs a text value; presentation grants no inverse write operation.

`field NAME TYPE`, `publish_scalar NAME OFFSET TYPE` and
`publish_scalar_next NAME TYPE` accept named types as well as primitives.
`let NAME read_typed TYPE` reads at and advances the cursor;
`let NAME read_typed_at TYPE OFFSET` leaves it unchanged.
`write_typed TYPE OFFSET EXPR` shares the same integer/float encoders, permission,
range/access checks and one-Undo host commit as existing typed writes. It cannot
write files, process memory or devices directly. Read-only structured analysis
continues to reject it before any overlay modification.

Names are case-sensitive ASCII identifiers, at most 128 bytes; primitive names
are case-insensitive and cannot be shadowed. The registry allows at most 128
types, 256 members per enum, 1024 members overall, 32 references per chain and
64 KiB estimated metadata. Immutable definitions are shared by function scopes;
their budget is separate from the existing retained-local-value budget. The
desktop **Named types** catalog shows aliases and expandable qualified members
inside a bounded scrolling region with wrapping headers.

JSON templates use the same registry, validation and storage semantics through
their optional top-level `types` map and `named_scalar` fields; they do not
implicitly import the current script's namespace. `ScriptPlan`, execution and
root debug state expose an optional `types` catalog. Named publications use
`type: "named_scalar"` with `type_name`, `dtype`, raw `value` and optional
`member`; old plans/debug states without `types` still load. These DTOs confer
no write/commit authority. See the external
[named record example](../examples/scripts/named-types-record.fobscript) and
[matching JSON template](../templates/named-types-record.json), both using
synthetic `FF FF 00 03` bytes.

## Unsigned enum flags

`flags NAME UNSIGNED_TYPE` / `member NAME [MASK_LITERAL]` / `endflags` declares
bit-mask metadata, usable through aliases, imported libraries and packed types.
The storage must resolve to a plain unsigned integer, not a signed integer,
float, enum or another flags type. Zero and composite masks are legal; literals
preserve full u64 precision. An implicit member starts at 1, then uses the bit
above the highest set bit of the previous mask; an explicit zero resets it to 1.
Auto-assignment past the storage width fails at compile time, never wraps.

```text
flags Permissions u16le
member None 0
member Read
member Write
member ReadWrite 3
member Execute
endflags
typedef Access Permissions
let access read_typed Access
let info flag_info("Access", $access)
publish_value info $info
# Optional overlay edit (normal spaces in expressions are supported):
# write_typed Access 0 $access | $Permissions.Execute
```

JSON uses `{"kind":"flags","storage":"u16le","members":{"Read":"1","Write":"2"}}`
in `types`; field kinds `named` / `named_scalar` share the same interpretation.
Exact declared masks take precedence. Otherwise display chooses atomic members
in ascending bit order, then larger fully matching composite masks with stable
mask/name ordering, omitting members that add no covered bits. Equal masks use
the first lexicographic name for display, but all constants remain available.
Unknown bits are outside the union of all declared masks. Known bits for which
no complete member matches are `unlabeled`, rather than incorrectly called
unknown. Both are shown explicitly and retained in the raw numeric value.
Zero without a zero member has no label. Truncated fields have neither a
fabricated value nor a flag label. Existing ordinary enum equality is unchanged.

Pure `flag_info("TYPE", VALUE)` returns an owned record with `value`, `members`
(an array of canonical qualified names), `unknown_bits` and `unlabeled_bits`.
It rejects non-flags types, negative/float masks, bad arity and out-of-width
values. It reads no bytes and works in frame-local watches and read-only
structured analysis. Catalog scans and returned values consume the existing
expression-work/value-storage budgets; small output does not hide costly scans.
The core `NamedFlagValue` carries the same observations for structured clients.
Writes preserve unknown bits when the expression preserves them; storage range,
permissions and atomic one-Undo apply remain unchanged. No native capabilities
or MCP transport are granted. See the paired external `named-flags-record`
JSON/script examples for synthetic input `83 00 12 34`.

中文：标志枚举只使用无符号存储，可命名零值、单个位或组合掩码。显示与纯观察
共用解释规则，明确区分未知位和缺少完整标签的已知位；原始数值不会被丢弃。
标志读写、脚本库和断点观察不增加宿主权限，整个脚本应用仍是一笔撤销事务。

## Packed overlapping unions and member layout queries

`union_type NAME` / `member NAME TYPE` / `endunion` declares overlapping views.
Its extent is the maximum member width, not their sum; every direct member is
at offset zero. Aliases, nested records, fixed arrays and library declarations
use the same compiled registry as JSON `{"kind":"union","fields":[...]}`.
This is a packed layout: there is no implicit C ABI alignment or active-member
tag. It does not add `.bt` syntax or unrestricted host access.

```text
record_type Pair
member left u16le
member right u16be
endrecord
union_type Payload
member pair Pair
member bits u32le
member byte u8
endunion
let payload read_typed Payload
let left $payload.pair.left
let shared_offset offsetof("Payload","byte")
publish_value payload $payload
# Optional explicit member write; leaves the other three bytes unchanged:
# write_union Payload byte 0 8 + 1
```

`read_typed` requires the complete storage and returns an owned record of all
views. Nested arrays advance by maximum union width even when the final member
is shorter; subsequent record fields start after that full extent. Reads charge
one source span, while all observed view nodes/container metadata count against
value limits. JSON fields keep overlapping ranges, accurate indexed paths and
editable scalar leaves; each view reports its own truncation. JSON read budgets
include each view's reads. Empty unions have zero extent, but still count nodes.

`write_union TYPE MEMBER OFFSET EXPR` requires a union type and a named direct
member. The complete union storage must fit the source, but only the selected
member's bytes are encoded, charged and modified. Tail bytes are never silently
zero-padded. A selected record/array must have exact shape; float/integer checks,
write grants, immutable planning, stale-result rejection and one-Undo host apply
are unchanged. A write-only grant need not acquire read access for this command.
Ordinary `write_typed` rejects unions (also when nested in another value) because
simultaneously encoding all overlapping observations is ambiguous. Select the
member explicitly rather than assuming that all views can be written together.

Pure `offsetof("TYPE","MEMBER")` accepts a record/union and a direct member name;
aliases preserve the same offset. It neither reads bytes nor grants capabilities.
For nesting, add the direct offsets of each containing type; array indexing and
path-string traversal are not implicit. Catalog scans consume expression work.
Core `member_layout` exposes an owned serializable `NamedTypeMember` with name,
type reference, offset and size for future structured clients; it has no native
handles or commit authority. Layout/cycle/depth/metadata limits cover unused
members too. See the external paired `named-union-record` examples for input
`AA 01 02 03 04 12 34`.

中文：联合体按最大成员宽度占空间，成员从相同偏移读取；数组步长与后续字段
使用完整宽度。写入必须指定成员，只修改该成员字节并保留尾部，不会把全部
重叠视图写回。纯偏移查询和可序列化布局信息不授予宿主读取或写入权限。

## Shared packed records and fixed arrays

`record_type NAME` / `member FIELD TYPE` / `endrecord` declares a packed record.

`bitfield_type NAME UNSIGNED_TYPE` / `slice NAME LSB WIDTH` /
`endbitfield` declares one unsigned storage unit with non-overlapping
bit slices. LSB is counted from the decoded integer's least-significant
bit, independent of byte order. For example:

```text
bitfield_type Status u16be
slice mode 12 3
slice flags 0 4
endbitfield
let status read_typed Status
let mode $status.mode
let raw $status.__raw
```

The type works in records, arrays, and imported script libraries.
Whole-value typed writes to a bitfield (including inside a record)
are rejected; they cannot accidentally clear reserved or padding bits.
`array_type NAME ELEMENT COUNT` declares a fixed array (literal count 0..1024).
`typedef` aliases can target either composite kind, including forward references.
Declarations are top-level metadata and may be exported by static libraries;
they do not execute or create debugger stops. Record field order is declaration
order, not the sorted order of a value's record map. There is no implicit padding.

```text
record_type Entry
member id u16be
member state i8
endrecord
array_type Rows Entry 2
typedef Packet Rows
let rows read_typed Packet
let width sizeof("Packet")
let first $rows[0].id
publish_value rows $rows
# Optional overlay-only edit, subject to host grants:
# write_typed Packet 0 set($rows,0,set($rows[0],"state",1))
```

`read_typed` reads the complete layout and advances the cursor; `read_typed_at`
uses an absolute offset without moving it. Partial layouts fail. Observations
are owned arrays/records with the existing lossless tagged transport and watches.
`write_typed` requires exactly the declared record keys and fixed array length;
each integer must fit its storage and each float must be finite and fit its
storage width. No implicit text/numeric or record/array conversion occurs.
Encoding completes before overlay mutation; the host applies the entire script
as one Undo transaction. Read-only structured analysis still forbids writes.
`sizeof("TYPE")` is a pure fixed-byte-size query, not a read or permission grant.

JSON templates share these same `types` definitions. Use
`{"kind":"record","fields":[{"name":"id","type":"u16be"}]}` or
`{"kind":"array","element":"Entry","count":2}` and a field kind
`{"type":"named","name":"Packet"}`. JSON leaves retain exact ranges,
endianness, enum labels and existing fixed-length field editing. Script
`field` also expands records, unions and fixed arrays into read-only range trees.
`publish_scalar` remains scalar-only; `publish_value` publishes owned collections
without claiming that arbitrary computed values have binary leaf ranges.

Both consumers reject duplicate record fields, unknown references, cycles
(even through zero-length arrays), noninteger enum storage, arithmetic overflow,
more than 128 definitions, 256 fields/members per record/enum, 1024 total
fields/members, 32 reference levels and 64 KiB definition metadata. Empty records
and zero-length arrays have zero extent; arrays of empty records still count
their observation nodes. Script reads additionally enforce 1024 total value
descendants, 32 value levels and 64 KiB value storage including container metadata.
JSON expansion uses its existing parse/read/node/result budgets, not script value
limits. No host filesystem access, native objects, MCP transport or `.bt` syntax
is introduced. See the external `packed-types-record.fobscript` and
`templates/packed-types-record.json` examples (input `12 34 FF AB CD 01`).

中文：命名记录按声明顺序紧密布局，固定数组和别名可前向引用并用于脚本库。
JSON 与脚本共用布局；完整读取生成按值持有的集合，写入严格检查字段、长度、
范围及字节序，仍需宿主权限且整体只形成一个撤销事务。此能力不是内置文件格式
分支，也不代表支持 010 Editor `.bt` 或已经接入 MCP。

## Navigation and reading

### Read-free parser position

Expressions support `tell()`, `remaining()`, `eof()` and `view_end()`. They return
unsigned values: the absolute logical cursor, bytes from that cursor to the
exclusive view end, numeric EOF (0 or 1), and the exclusive end offset. Inputs
refresh before every statement, including repeated conditions, function calls
and returns. They perform no byte IO and do not expose session labels, native
file size, region maps, handles or edit authority. The legacy `tell` statement
and `let saved tell` keep their existing behavior. All four functions take no
arguments and may be used in checked arithmetic and lazy predicates.

For a whole document the end offset equals its logical length. In a JSON
`layout_array` with a reserved span, or a bounded script-local `layout_view`,
the end is the containing window's exclusive absolute offset. It is not the
window's byte count and not necessarily the native file's EOF. A layout at 1
with a five-byte window sees end 6; `remaining()` reaches zero there without
consuming a following trailer. An unbounded array uses its containing source
end, not an inferred end for each record.

`while !eof()` does not pre-validate readable pages: sparse holes, truncated
values and live read failures still fail the actual read. Loops that do not
advance still terminate through the shared statement/cancellation limits.
For length-prefixed fields, check `assert_value $length <= remaining()` before
reading. Position queries are available without `inspect_session`; the older
`session_length` assignment still requires that metadata permission. Byte reads
still require `read_bytes` independently.

Debugger watches use only the suspended snapshot's public cursor and binding
length. Selecting a caller frame changes its locals, not the shared current
position; watches do not replay reads. Value-only carry reducers, including
nested function calls, have no parser-position context and reject evaluated
position queries. Save a needed position in an ordinary owned layout result
if a reducer genuinely needs that value.

See `examples/scripts/bounded-stream.fobscript` and the external JSON example
in `examples/layout-array/bounded-stream/`. No format logic is built into the host.

### Cursor and byte operations

- `seek OFFSET`: set the script cursor (EOF is allowed).
- `skip DELTA`: move forwards or backwards, e.g. `skip -0x10`. Moving outside
  the document is an error. A single optional `+` or `-` is allowed.
- `align BOUNDARY`: advance the cursor to the next absolute byte boundary.
  `BOUNDARY` accepts an expression and must be a power of two from 2 to 4096.
  An already aligned cursor does not move; going past EOF is an error. No
  document bytes are read or changed.
- `tell`: print the current cursor in hexadecimal.
- `publish NAME EXPR`: append a named unsigned value to the structured result
  list without printing it. `EXPR` uses the same bounded integer-expression
  syntax as `let`; repeated names are allowed and retain execution order.
- `publish_text NAME TEXT`: append a named text value. Quoted text supports the
  same escapes as `write_ascii`; the command neither reads nor edits bytes.
- `publish_bytes NAME OFFSET SIZE` and `publish_bytes_next NAME SIZE`: append
  an exact byte range as uppercase, contiguous hexadecimal text. They see
  earlier script writes, require byte-read permission, and charge the normal
  access budget. The `_next` form advances the cursor after a complete read.
  At most 256 published results and 64 KiB of retained result data are allowed;
  a caller's smaller `output_bytes` limit also caps retained results. Result
  accounting is separate from ordinary text-output accounting. Published
  values appear in `ScriptExecution.results` and serialized `ScriptPlan.results`.
- `publish_scalar NAME OFFSET DTYPE` and `publish_scalar_next NAME DTYPE`:
  append a typed scalar value from an absolute offset or the current cursor.
  `DTYPE` accepts the same unsigned, signed, floating-point and endian forms
  as typed reads (for example `u16le`, `i32be`, `f64le`). These results, like
  published bytes, include an `offset` and `size` range. The desktop result
  list can jump to that range only while its source session and revision still
  match; the `_next` form advances after a complete read.
- `publish_ascii NAME OFFSET SIZE`, `publish_utf8 NAME OFFSET SIZE`, and
  `publish_utf16le NAME OFFSET UNITS` publish strictly decoded document text
  as a structured `Text` result with its source range. Each has a `_next`
  form that reads at the cursor and advances after success. ASCII rejects
  non-ASCII bytes; UTF-8 and UTF-16LE reject malformed sequences instead of
  silently replacing characters. Text contains the decoded characters, not
  display escapes. Reads observe earlier script writes and use the normal
  byte-access and published-result budgets.
- `publish_ascii_z`, `publish_utf8_z`, and `publish_utf16le_z` take
  `NAME OFFSET MAX_BYTES` (or `MAX_UNITS` for UTF-16LE). Their `_next` forms
  take `NAME MAX_BYTES`/`NAME MAX_UNITS` and advance past the terminator.
  The range includes the NUL terminator while the published value does not.
  A missing terminator or invalid encoding fails the script; `MAX` must be
  positive. These commands use the same bounded NUL scanner as `read_*_z`.
- `cursor [OFFSET]`: legacy form for setting or printing the cursor.
- `read OFFSET SIZE`: print hexadecimal bytes at an absolute offset; does not
  move the cursor.
- `read_next SIZE`: print hexadecimal bytes from the cursor and advance by
  `SIZE` bytes after a successful complete read.
- `read_ascii OFFSET SIZE`: print an escaped ASCII preview without moving the
  cursor. Non-printable and non-ASCII bytes use `\\xNN` escapes.
- `read_ascii_next SIZE` and `read_utf8_next SIZE`: print text from the cursor
  and advance by the requested byte count. Reads must be complete; unreadable
  regions fail instead of appearing as zero-filled bytes.
- `read_ascii_z OFFSET MAX_BYTES` and `read_utf8_z OFFSET MAX_BYTES`: read a
  NUL-terminated string within an explicit bound, without moving the cursor.
  Missing terminators fail the script; earlier script writes are visible. The
  maximum is a scan bound, not a required readable range: a terminator may
  occur before EOF or an unreadable region. Short strings are read byte by
  byte; longer strings use bounded chunks charged against the access budget.
- `read_ascii_z_next MAX_BYTES` and `read_utf8_z_next MAX_BYTES`: read the same
  bounded string at the current cursor, print it, then advance past its NUL
  terminator. On failure, no edit plan is committed.
- `read_utf16le_z OFFSET MAX_UNITS` and `read_utf16le_z_next MAX_UNITS`:
  read a UTF-16LE string terminated by a zero 16-bit code unit. The bound
  includes the terminator and is counted in code units; the `_next` form reads
  at the cursor and advances past the two-byte terminator. An isolated
  surrogate is displayed with a replacement character, as with fixed-length
  `read_utf16le`. Reads observe prior script writes and obey the same byte
  access budget and unreadable-region checks.
- `read_utf8 OFFSET SIZE`: print UTF-8 text without moving the cursor. Invalid
  byte sequences remain visible as `\\xNN` escapes instead of replacement glyphs.
- `read_utf16le OFFSET UNITS`: read and print an escaped UTF-16LE preview for
  the requested number of code units without moving the cursor.
- `read_utf16le_next UNITS`: read UTF-16LE from the cursor and advance by
  `UNITS * 2` bytes after a complete read.
- `write_ascii OFFSET TEXT`: overwrite an ASCII string at an absolute offset.
  Quoted text may contain spaces and supports `\\n`, `\\r`, `\\t`, `\\\\`, `\\"`
  and `\\xNN` escapes; the encoded byte length must fit the document.
- `write_utf16le OFFSET TEXT`: overwrite UTF-16LE code units for a string at an
  absolute offset. Quoted text uses the same escapes and writes surrogate pairs
  for non-BMP characters; no implicit NUL terminator is added.
- `write_utf8 OFFSET TEXT`: overwrite the UTF-8 bytes of a string at an absolute
  offset. No implicit NUL terminator is added.
- `read_u8`, `read_i8`: read one unsigned/signed byte at the cursor.
- `read_u16le`, `read_u16be` (also `u32`, `u64`, `i16`, `i32`, `i64`,
  `f32`, `f64` with `le`/`be` suffixes): read a scalar at the cursor, print its
  offset, type and value, then advance by the scalar width. A partial value at
  EOF is an error. Typed reads take no arguments.
- `read_u16le_at OFFSET` (and every other typed-read name with `_at` appended):
  print a scalar from an absolute offset without moving the cursor. The offset
  accepts an expression; reads observe earlier script writes and use the same
  bounds, permission and byte-access checks as cursor-based typed reads.
- `find HEX` (or `find_hex HEX`): scan the document for a hexadecimal pattern;
  `??` matches any byte. `find_ascii TEXT` scans for an ASCII literal. Results
  are printed as hexadecimal offsets, and the scan observes the script overlay.
- `find_range OFFSET SIZE HEX` and `find_ascii_range OFFSET SIZE TEXT`:
  scan only the specified absolute range, reporting absolute match offsets.
  These commands allow bounded searches in documents larger than the script's
  total access budget. A match never crosses the range boundary.
- `find_first HEX`, `find_first_ascii TEXT`, `find_first_range OFFSET SIZE HEX`
  and `find_first_ascii_range OFFSET SIZE TEXT`: report only the first match
  and move the script cursor to its start. `let hit tell` can then capture the
  location for later commands. No match is an explicit script error, so prior
  planned writes are not committed.

Search scans in 64 KiB chunks (or a shorter final chunk), including matches
that straddle chunks. Each chunk is charged before it is read; `find_first`
stops after the chunk containing its first match. A full search with no early
stop must still fit the total byte-access budget. This allows early matches in
large documents without copying or charging the entire document.

All reads observe earlier writes made by the same script.

For example, `find_first_range 0x100 0x400 50 45 00 00` locates a PE
signature inside a bounded region, after which `let pe tell` stores its
absolute offset.

## Typed local values

`let NAME EXPR` assigns unsigned `u64`, signed `i64`, floating `f64`, quoted
text or a byte array. Ordinary expressions can contain spaces. Names are
case-sensitive identifiers `[A-Za-z_][A-Za-z0-9_]*`, at most 128 bytes.
`let NAME tell` captures the cursor; `session_length` and `region_count` require
the corresponding host metadata permission. Values exist for one execution.

All scalar reads work in assignments, including signed/float forms, and advance
the cursor. `_at OFFSET` leaves it unchanged. `let NAME read_bytes OFFSET SIZE`
and `read_bytes_next SIZE` retain raw bytes, without hexadecimal expansion.
Text `read_ascii/utf8/utf16le`, `_next`, `_z` and `_z_next` forms retain strictly
decoded text; their arguments match the ordinary read commands. No assignment
prints or publishes results. Invalid encoding, truncation or budget errors fail
the entire execution. Reads see earlier overlay writes, never grant permission.

Integer arithmetic is checked at 64 bits. Existing unsigned subtraction still
rejects underflow; use `i64(0) - 1` for signed arithmetic. Mixed signed/unsigned
integer comparisons are exact, even at `u64::MAX`. Arithmetic involving a signed
integer returns a checked `i64`. Float arithmetic must remain finite. Integer to
float conversion rejects precision loss; float to integer conversion requires
an integral value in range. No implicit text/number conversion is performed.
Matching text or byte arrays support concatenation with `+`.

Pure built-ins (also available in debugger watches):

- `len(VALUE)`: UTF-8 byte length of text, byte length, array item count or record field count.
- `chars(TEXT)`: Unicode scalar count, not grapheme clusters.
- `u64(VALUE)`, `i64(VALUE)`, `f64(VALUE)`: checked conversions; numeric text is
  accepted explicitly. `u64` text can use decimal or `0x` hexadecimal.
- `text(VALUE)`: numeric display, identity text, or strictly decoded UTF-8 bytes.
- `number_text(VALUE, OPTIONS)`: bounded numeric text using an options
  record with required `format` (`signed_decimal`, `unsigned_decimal`,
  `hex_lower`, `hex_upper` or `fixed_float`), optional `width` (0–64),
  `zero_pad` (0 or 1), and float-only `precision` (0–16, default 6).
  For example, `number_text(42, {format:"hex_upper", width:4, zero_pad:1})`
  returns `"002A"`. Integer formatting is exact across the full u64/i64
  range. Floating output requires a finite float, with an explicit
  `f64(...)` conversion when starting from an integer. Width is a
  minimum; it never truncates significant digits. See
  [the external numeric-text example](../examples/scripts/number-text.fobscript).
- `bytes(TEXT_OR_BYTES_OR_ARRAY)`: UTF-8 bytes, a byte-array copy, or checked integer array items in 0..255.
- `hex(BYTES)`, `unhex(TEXT)`: compact uppercase hex / complete hex byte pairs
  (ASCII whitespace allowed when decoding).
- `substr(TEXT, START, COUNT)`: Unicode scalar indexes; `slice(BYTES, START,
  COUNT)` uses byte indexes and also supports array slices. `at(VALUE, KEY)`
  matches indexed access below. All ranges are checked.

One shared 64 KiB retained-value budget includes names, values and charged
metadata across current and suspended caller scopes; reassignment and returning
release the old scope's storage. At most 1,024 names are allowed (the byte budget
may be reached first). Each intermediate expression value is at most 64 KiB,
with 1 MiB cumulative retained-value work per expression, 64 levels of syntax
nesting and 4,096 parser steps. Calls cannot reset any budget.

Float values are serialized as canonical decimal strings in a tagged value;
`f32` reads promote the actual binary value to `f64`. NaN/infinity from binary
reads can be observed, serialized and printed, but not used in numeric
arithmetic/comparisons, converted to another numeric type or written.

The execution/plan/debug `values` map contains all tagged values. The legacy
`variables` map remains unsigned-only; JSON without `values` still loads and
legacy debugger watches fall back to that map. `publish_value NAME EXPR` exports
any typed value without inventing a document byte range.

Hex byte sequences, old text-write literals and `message` remain literal,
without interpolation. Use `write_value_*` and `message_value` explicitly for
computed values. Offsets, counts and byte operands require integers in range;
a float must be explicitly converted first.

## Owned arrays and records

Arrays and records are ordinary values, not native objects or editable binary
layouts. They can contain any other typed value, including nested collections:

```text
let entry {name: "猫", count: -2, slots: [{id: 7, bytes: [1, 2, 255]}]}
let id $entry.slots[0].id
let copy set($entry, "count", 3)
let extended append($entry.slots, {id: 8, bytes: []})
publish_value entry $copy
```

`[EXPR, ...]` and `{key: EXPR, ...}` allow empty collections. Record keys can
be identifiers or quoted text; they must be nonempty, at most 128 UTF-8 bytes,
without controls. Duplicate keys are errors. `array(EXPR, ...)` and
`record("key", EXPR, ...)` are equivalent constructors. Records use deterministic
lexicographic key order, not insertion order. Constructor argument capacity is
bounded by collection limits; user functions still have at most eight parameters.

`$value.member`, `$value[INDEX]`, `$value["key"]` and chained access work over
records/arrays. Dot members use identifiers; quoted/bracket keys support Unicode
and spaces. Text indexing counts Unicode scalars and returns one-character text;
byte indexing returns an unsigned byte. All indices and slices reject negative,
nonintegral or out-of-range values. Qualified enum constants retain their prior
resolution even if a local record shares the enum name: use `$State["Error"]`
or `($State).Error` for that record's field instead of `$State.Error`.

`get(VALUE, KEY)` and `at(VALUE, KEY)` provide equivalent indexed access.
`set(ARRAY, INDEX, VALUE)` replaces an existing item; `set(RECORD, KEY, VALUE)`
adds/replaces a field. `append(ARRAY, VALUE)`, array concatenation with `+`,
`slice(ARRAY, START, COUNT)`, `keys(RECORD)` and `has(RECORD, KEY)` are pure.
Updates return a new owned value and never change caller variables, a document,
or a debugger snapshot. Assign the returned value explicitly. Equality/inequality
is structural, with the existing checked numeric comparisons at leaves; ordering
comparisons on collections are rejected. Non-finite floats remain observation-only.

`json(VALUE)` serializes the existing tagged typed-value representation;
`from_json(TEXT)` decodes that representation, not an untyped JSON object. Tags
preserve u64 precision, signedness, float text (including observations of NaN or
infinity), bytes and heterogeneous collections. Duplicate record fields, invalid
keys/tags/floats and resource violations are rejected. `text` does not implicitly
serialize a collection; use `json`. `message_value` on a collection emits tagged
JSON under the output budget. `publish_value` retains the full typed observation
without inventing a byte range. The public `load_script_value_json` checks a
512 KiB envelope before decoding and then validates the value; pure `from_json`
also remains limited by the 64 KiB text/intermediate-value budget.

Every value has at most 32 levels including leaves and 1,024 descendant items
across its entire tree, not just at each container. Container slots, record keys
and map metadata are charged against the existing 64 KiB retained-value budget.
Expression clones/updates also consume the 1 MiB work budget. Active and suspended
function scopes share storage; reassignment/return releases it. Publications keep
their existing cumulative retained-output budget. Building one new level per
statement or repeatedly copying a collection into calls cannot reset limits.
Observed watch locals are validated before cloning. The desktop displays collections
as read-only trees with 32-item pages so every retained member remains accessible;
compact/long-name layout uses the common wrapping and bounded scrolling controls.

The external [composite-record example](../examples/scripts/composite-records.fobscript)
reads synthetic bytes `02 34 12 FE 78 56 05` into ordinary records, returns a
summary through a function and retains the existing range-bound generated binary
fields. It adds no built-in production format. Named overlapping views use
`union_type`; values remain owned rather than pass-by-reference. 010 Editor
`.bt` syntax is not supported. JSON template unsigned expressions are unchanged.

## Reusable functions

Declare a function at top level with `function NAME [PARAM ...]`, then close it
with `endfunction`. `call RESULT NAME [ARG ...]` evaluates typed argument
expressions in the caller, executes the function and stores its return value in
the caller's RESULT variable. Quote text containing spaces and group each spaced
expression in parentheses (for example `(($count + 1) * 4)`).
`return [EXPR]` may use a spaced expression; empty
return and falling through `endfunction` return 0. Commands are case-insensitive;
function, parameter and variable names are case-sensitive. Function/parameter/
call-result names use the variable-name grammar and are limited to 64 bytes.

Functions have isolated local scopes initialized only with their parameters.
They do not see or change caller variables unless passed as values and returned.
On success the final `values` map contains only main-scope variables. In
contrast, all calls share the cursor, overlay, output, published results, host
permissions and cumulative execution budgets. Writes still only plan changes;
a failure in any function discards the whole execution. Early return unwinds
only that function's conditionals/loops, not the caller's blocks. `break` and
`continue` must have an enclosing loop inside the same function.

Definitions may precede or follow calls. Duplicate/nested definitions, unresolved
calls and wrong argument counts are rejected before execution, including in
untaken branches. Argument values in untaken branches are not evaluated.
Declarations and uncalled bodies are skipped at main scope. Calls and executed
body statements count toward the shared budget; implicit `endfunction` returns
also count. At most 64 functions, 8 distinct parameters per function and 32
simultaneous function calls are allowed. Bounded recursion is supported; no
function can reset budgets or grant permissions. Static host-provided libraries
are supported as described below; arbitrary native callbacks, pass-by-reference
and closures are not. Scalars, text, bytes, arrays and records are ordinary
by-value arguments and return values.

```text
function read_record address
  seek $address
  let code read_u16le
  publish_scalar code $address u16le
  return $code
endfunction

let total 0
let count read_u8
repeat $count index
  call code read_record 1+$index*2
  let total $total+$code
endrepeat
publish total $total
```

The external [counted-record example](../examples/scripts/reusable-records.fobscript)
parses bytes `02 64 00 C8 00`, publishes values 100 and 200 with their byte ranges,
and totals 300 without editing bytes. Its logic is not registered as an application
format handler. These are FreeOrBit DSL semantics, not syntax compatibility with
[010 Editor functions](https://www.sweetscape.com/010editor/manual/Functions.htm).

## Parameterized programmable layouts

`layout NAME [PARAMETERS...]` / `endlayout` defines a reusable, executable binary
layout. Instantiate it with `field_layout NAME LAYOUT [ARGUMENT_EXPRESSIONS...]`.
Unlike a fixed packed `record_type`, a layout may read length prefixes, branch,
repeat, invoke ordinary functions and instantiate other layouts. Each instance
gets isolated locals and the interpreter's ordinary cursor/overlay. Declaration
bodies do not execute on import or while being skipped at the root.

```text
layout Entry version
  field length u8
  field_utf8 name $length
  if_ge $version 2
    field flags u8
  endif
endlayout
layout Packet version
  field count u8
  array entries
    repeat $count index
      field_layout entry Entry $version
    endrepeat
  endarray
endlayout
field_layout packet Packet 2
publish_value entries $packet.entries
```

An instance opens an implicitly named structure with the qualified layout name
as its type. On `endlayout` (or bare `return`) it assigns an owned record containing
only its observed fields/groups. Parameters, `let` variables, ordinary function
return destinations and published results are not members. Unvisited conditional
members are absent. Function-emitted fields attach to the active layout/group;
nested `struct` groups become records. Record keys are sorted for value access,
but the range tree retains declaration order and exact observed ranges.

`array NAME` / `endarray` groups direct observations into an ordered array member
when used in a layout. Every direct field, struct or nested-layout instance adds
one element. Empty/one-element arrays keep the same array value shape, and
variable-size items retain independent ranges: no first-item stride is inferred.
Outside a layout these commands only group range observations, like `struct`;
they do not assign a local named after the group. Within a layout, grouped values
are members of the returned instance, not additional implicit local variables.

Repeated names in an ordinary captured record retain every observation: the
first occurrence is a value; two or more become an array of those values without
flattening an already-array value. Use an explicit array group for a stable
zero/one/many shape. Locals named after repeated scalar fields still hold their
latest value, as before. A bare `return`, `break` or `continue` completes open
groups inside the exited scope; it never discards enclosing groups. Layouts
cannot return an arbitrary expression. Ordinary functions keep their existing
explicit return-value semantics; `call` cannot instantiate a layout and
`field_layout` cannot call an ordinary function.

Functions and layouts share the 64-definition, eight-parameter and 32-frame
limits. Calls, bodies and group close/unwind work through the same interpreter
and Into/Over/Out/breakpoint debugger. Captured fields use budgeted value scopes
sharing the caller/callee 64 KiB retained-value and 1024-variable meters, rather
than a per-instance cache. The additional copy can exhaust that budget sooner
than a noncapturing script. The owned result also enforces 32 value levels and
1024 descendants. Implicit roots/groups share the 256-node/64 KiB result budget.
Existing source/statement/access limits, permissions, cancellation and stale
binding checks apply; even an empty `field_layout` needs `read_bytes`. Writes
inside a layout still require the separate `edit_overlay` grant and commit only
through the host's normal preview/apply or Run transaction.

Layouts may be forward-referenced and imported with lexical aliases. File/line
diagnostics and breakpoints retain original module locations; frame watches
resolve the selected layout's namespace. Existing tagged values, range trees and
structured read-only request/results carry the output without a new transport
schema or edit authority. Layouts are not fixed entries in `types`; `sizeof`,
`offsetof`, `read_typed` and `write_typed` still require a fixed packed type.

The external [layout example](../examples/scripts/layouts/README.md) parses two
records of different sizes, with versioned/conditional fields. It is opt-in and
registers no built-in format. Parameterized/control-flow structures are a
functional benchmark from the [010 Editor struct manual](https://www.sweetscape.com/010editor/manual/Structs.htm),
not its syntax: `.bt` is not implemented. For indexed reads in scripts, use
the separate [on-demand array view commands](#script-local-array-views).

中文：`layout` / `endlayout` 定义带参数的可编程布局，`field_layout` 实例化并返回
实际字段组成的记录。条件和长度可改变实例大小；`array` 分组可收集不同大小的
记录，零/一/多项保持数组形状。参数、计算局部变量和普通发布结果不混入布局值。
调用、捕获内存、读写权限及调试共用原有执行边界；不属于 `.bt` 兼容层。

### Parameterized overlapping layouts

`union_layout NAME [PARAMETERS...]` declares a programmable union. Its body
contains one or more `view NAME LAYOUT [ARGUMENT_EXPRESSIONS...]` declarations
with distinct view names, followed by `endunion_layout`. Instantiate it using
the same `field_layout` command as a sequential layout:

```text
layout Raw width
  field_bytes bytes $width
endlayout
layout Label width
  field_utf8 name $width
endlayout
union_layout Payload width
  view raw Raw $width
  view text Label $width
endunion_layout
field_layout payload Payload 3
field trailer u8
publish_value label $payload.text.name
```

Each view invokes its layout at the union's origin, with separately scoped
locals and explicit arguments. Its layout may contain conditions, loops,
functions and nested unions. All views execute in declaration order; this is
not a tagged branch selector. The union returns a record keyed by view name
and a read-only tree with overlapping ranges. It advances to the largest
observed extent, including forward cursor movement within each view even if
the view rewinds before returning. A view cannot move its cursor before its
origin. Absolute probes that do not move the cursor or declare fields are not
storage; indexed records additionally enforce their existing read fences.

Repeated reads of overlapping bytes still consume the shared access budget.
Declarations, frames, values, results, cancellation and permissions use the
ordinary runtime. No packed-type registration, implicit padding, edit grant
or transport operation is added. Library breakpoints and watches work in a
view's original module. JSON `layout_array` can use a union as its entry layout
or nest one inside an item. See the [external example](../examples/scripts/unions/README.md).

中文：`union_layout` 定义带参数的重叠布局；`view` 从同一偏移调用各成员布局。
所有成员均按声明顺序执行，联合体按最大实际范围推进，结果仍为只读观察。

## Programmable field declarations

The script runtime can generate a read-only structure tree using the same cursor,
overlay, functions, conditions and repeats as ordinary scripts:

```text
struct header
  field count u8
  repeat $count index
    struct record
      field code u16le
      field name_bytes u8
      field_utf8 name $name_bytes
    endstruct
  endrepeat
endstruct
```

`field NAME TYPE` reads a scalar or a complete shared packed record/union/array
and advances the cursor. All fields also assign a typed local value with the same name,
usable by expressions and functions; unsigned fields can control loop lengths.
`field_bytes NAME LENGTH` displays hexadecimal bytes and assigns raw bytes.
`field_ascii` and `field_utf8` take byte lengths;
`field_utf16le` takes 16-bit unit counts. Their `_z` variants take a positive
maximum and include the NUL terminator in the consumed range. Text decoding is
strict, including malformed UTF-8/UTF-16LE and non-ASCII data.

### Composite fields and runtime-sized arrays

`field_array NAME ELEMENT COUNT_EXPRESSION` reads a homogeneous array whose count
is evaluated once from the current typed locals. The complete trailing expression
may contain whitespace, arithmetic, member/index access and pure built-ins. For example:

```text
record_type Entry
member code u16le
member state i8
endrecord
field count u8
field_array entries Entry $count + 0
let last $entries[$count - 1].code
```

Each array item/record member has its exact byte range, declared order, qualified
type name and enum/flag label. Unions retain all overlapping views, use the largest
member's extent and read their physical storage only once. Their hover behavior
continues to select the first declared matching view; explicit tree navigation
can select any view. Scalar/record/array aliases retain their declared display name.
The assigned value is owned, usable in functions and pure frame watches, not an
editable reference. Zero counts produce an empty array node/value at the current
cursor without reading bytes; unknown element types are still rejected.

Count/extent arithmetic is checked, complete storage is required and declared
layouts stay immutable. Runtime arrays share the 1024-descendant/32-level/64 KiB
value limits, including one outer array node. Expanded generated nodes also share
the existing 256-node result budget with previous publications and open groups;
this stricter node cap is checked before IO. Tree paths/labels and values retain
their independent cumulative byte budgets. Composite containers share the 32-level
structure limit with surrounding script groups. A field/array executes atomically
as one debugger statement; its children are observations, not separate breakpoints.
`read_bytes` permission is required even for a zero-count field declaration.

See the external [dynamic record-array script](../examples/scripts/dynamic-record-array.fobscript)
and [paired JSON template](../templates/dynamic-record-array.json), using input
`02 64 00 01 0A 00 C8 00 03 14 00`. The JSON `counted_repeat` wrapper includes
the count prefix; its item layouts/ranges match the script. Neither is built-in
format logic. The example's two fixed-size records are not a claim of variable-size
named records or lazy million-item arrays. Variable-length records still use
functions, `repeat`, `struct` and length-dependent fields.

Expression-sized template arrays are a functional benchmark from the
[010 Editor array manual](https://www.sweetscape.com/010editor/manual/ArraysDuplicates.htm),
not syntax compatibility: this command does not parse `.bt`, implement duplicate
declaration arrays, or change the existing no-native-IO capability boundary.

`struct NAME` / `endstruct` group fields. Names use identifiers of at most 128
bytes. Groups must be lexically balanced, including inactive branches; function
definitions remain top-level. `return`, `break` and `continue` automatically close
groups opened inside the exited function/loop, preserving enclosing groups.
Function-produced fields attach to the caller's current group. Ranges enclose
children and the entry/exit cursor, including backward seeks and consumed gaps;
they are address envelopes, not a claim that every enclosed byte was read.
Canonical paths include sibling indexes, e.g. `script.fields.header[0].record[1]`.

Flat published results and generated nodes share one cumulative 256-node / 64 KiB
retained-data budget, capped further by `output_bytes`. Groups count as nodes;
path/metadata storage counts toward retained bytes. Runtime structure depth is
limited to 32, including recursion. Existing byte-access, statement, permission,
cancellation and freshness rules apply unchanged. Failed/cancelled executions
do not yield a completed tree or commit planned edits.

Preview and paused debugging show bounded, navigable observations. Open groups
are marked `open` in pause snapshots and include only observed children. These
snapshots grant no apply authority. Successful Run/Apply preview makes the
completed tree available in the Structure panel's script-results view; it does
not replace the active JSON template. Both scalar and text script fields remain
read-only. Values describe the overlay at the time each declaration ran, which
need not equal later script writes or the currently committed document.

The opt-in [structured-record example](../examples/scripts/structured-records.fobscript)
uses reusable functions and dynamic UTF-8 lengths against synthetic bytes. No
file-format-specific logic is registered in the application. `ScriptPlan` and
debug states expose an optional `structure` array; older JSON without it still
loads. The read-only structured-analysis boundary also returns these fields.

## Bounded conditional blocks

The optional [typed-record example](../examples/scripts/typed-record.fobscript)
parses synthetic bytes `FF CD CC CC 3D 03 E7 8C AB 00`, declares signed/float/text/
byte fields and computes a text result through a reusable function. It is not a
built-in format handler and does not edit bytes.

`if_eq/ne/lt/le/gt/ge LEFT RIGHT` compare numeric values, matching text or
matching byte arrays. Integer comparisons are exact; floats require finite,
precision-safe operands. Text/bytes use lexicographic order. Quote text and group
spaced operands in parentheses; mismatched kinds fail rather than coerce.
An optional `else` selects the opposite branch, and `endif` closes the block.
Blocks can nest up to 32 levels. Skipped lines still count toward the statement
limit, but do not read bytes, change variables, or plan edits. Unmatched or
duplicate delimiters fail the entire script. There are no unbounded loops.

```text
seek 0
let size read_u16le
let payload read_u16le
if_eq $size 0
  message empty payload
else
  read $payload $size
endif
```

## Bounded repetition

`if EXPR` / optional `else` / `endif` accepts a complete pure typed expression,
including whitespace, member/index access, comparisons and guarded operators.
Numeric zero is false; any nonzero signed/unsigned integer or finite float is
true. Text/bytes/arrays/records are not implicit conditions. Existing two-operand
`if_eq` / `if_ne` / `if_lt` / `if_le` / `if_gt` / `if_ge` forms are unchanged.
An inactive parent skips evaluation of its nested predicates and operations.

`while EXPR` / `endwhile` re-evaluates the predicate before every iteration,
including the terminating test. The source expression is limited to 1 KiB;
structural expression grammar/grouping is checked before any execution, including
in untaken branches. Literal values, built-in availability, variable resolution
and value/type faults are checked when reached. Predicates use
the same pure evaluator as typed values and cannot read bytes or assign locals.
Use explicit field/read/let commands in the body to update inputs. A false
initial predicate skips the entire body and its end command.

Every visited predicate, executed body command and `endwhile` consumes the same
cumulative statement budget as the rest of the script; there is no independent
unbounded iteration grant. Cancellation is checked at each boundary. Debugging
visits the actual while-header source line on each test. The construct works in
functions and executable JSON layouts without adding `.bt` syntax support.
See [the generic guarded-flow script](../examples/scripts/guarded-flow.fobscript)
and [the indexed JSON example](../examples/layout-array/guarded/template.json).

`repeat COUNT [INDEX]` repeats the enclosed commands through `endrepeat`.
`COUNT` is an unsigned expression evaluated when the block is entered. The
optional `INDEX` is a local variable set to `0`, `1`, and so on before each
iteration; after the loop it retains the last value. Zero iterations skip the
body without creating the index variable. Repeats and conditionals may nest,
but the combined block depth is at most 32. Crossed or missing delimiters are
rejected before execution.

Every executed line, including each `endrepeat`, counts against the cumulative
statement limit. Reads, writes and output inside the body also use the same
per-execution budgets. Cancellation is checked on every iteration, and any
failure discards the entire edit plan.

`break` exits the innermost active `repeat` or `while`; `continue` skips to its
end boundary and next iteration/test (or exits when no iterations remain).
They accept no arguments and must appear inside a loop, including when nested
in an `if` block. Skipped
conditional branches do not execute them. Both unwind conditionals opened
within that loop, while preserving outer loops and conditions. A loop index
retains the last iteration reached. These commands are still charged against
the cumulative statement budget; they cannot create an unbounded loop. Transfers
and returns close inner field groups while retaining their observed ranges.

```text
repeat 4 index
  read_u8
  message record
endrepeat
```

For a bounded sentinel scan, read and branch explicitly:

```text
repeat 256 index
  let marker read_u8
  if_eq $marker 0
    break
  endif
  publish byte $marker
endrepeat
```

## Editing and output

- `assert_value EXPR`: require a pure numeric condition. False returns a typed
  `ConditionFailed` error with its original source location, discarding the
  entire edit plan. It performs no byte reads, consumes one statement, and uses
  the same 1-KiB predicate syntax/type rules as `if`/`while`. This is separate
  from byte assertions; it does not grant read or edit permission.
- `assert OFFSET HEX`: require exact byte pairs at an absolute offset. Checks
  earlier writes in this script, consumes the byte access budget and leaves
  the cursor unchanged. On the first mismatch, reports the line, offset,
  expected byte and actual byte, and discards all planned edits.
- `write OFFSET HEX`: overwrite complete hexadecimal byte pairs.
- `write_u8 OFFSET VALUE`, `write_i8 OFFSET VALUE`: write a checked integer
  value at an absolute offset.
- `write_u16le/be`, `write_i16le/be`, `write_u32le/be`, `write_i32le/be`,
  `write_u64le/be`, `write_i64le/be`: write a checked little- or big-endian
  integer value. Unsigned values use the normal expression grammar; signed
  values may use a leading `-` (including `-$NAME`).
- `copy DEST SOURCE SIZE`: copy bytes from an absolute source range to a
  destination range. The source observes earlier writes in this script, and
  both the read and write sides consume the access budget.
- `fill OFFSET SIZE BYTE`: fill an existing range with a decimal/hex byte.
- `xor OFFSET SIZE BYTE`: XOR an existing range with a decimal/hex byte.
- `message TEXT`: append text to output.
- `message_value EXPR`: append a computed value (text as-is, numbers in decimal,
  bytes as spaced hex), using the existing output budget.
- `write_value_ascii/utf8/utf16le OFFSET EXPR`: encode computed text only.
  `write_value_bytes OFFSET EXPR` writes raw bytes only. These do not move the
  cursor; empty values are allowed and do not create edits.
- `write_f32le/be`, `write_f64le/be OFFSET EXPR`: finite floating writes.
  Integer operands must be exactly representable as `f64`; `f32` then rounds to
  the nearest representable value, rejecting overflow and underflow to zero.

Default limits: 64 KiB source, 1,000 statements, 1 MiB total byte access and
64 KiB output. These are cumulative per execution. Cancellation is checked
between statements.

## Structured integrations

### On-demand fixed-layout array pages

`PackedArrayView::open(view, layout)` compiles the shared named type catalog and
checks the complete array range without source IO or element allocation. A
`PackedArrayLayout` contains `types`, `element`, `offset` and a u64 `count`;
the total count is not restricted to the owned/static array element limit.
Each `read_page(view, start, page_size, cancellation)` reads only that page.
See the runnable [external example](../examples/packed-array/README.md).

The read-only structured endpoint additionally accepts operation kind
`read_packed_array_page`, whose request is `PackedArrayPageRequest`: a host-view
`binding`, `layout`, `start` and `page_size`. Its response kind is
`packed_array_page`, with `array` (binding, element, offset, count, stride,
byte_len), `start`, tagged `values`, `next_start` and `bytes_read`. Value index
`start + i` has byte offset `offset + (start + i) * stride` and size `stride`. Clients keep the
request's type catalog for member order and enum/flag labels. This adds a new
operation without changing version-1 existing script/template wire shapes.

Page size is 1..128, the requested page may contain at most 256 value nodes
including its root, and source bytes may not exceed 64 KiB. The shared decoder
also enforces the existing 64 KiB retained metadata/value and 32-level depth
limits. Excessive pages fail with an explicit error; they are not silently
truncated to a hidden limit. Only the final page is shorter than requested;
`start == count` is an empty terminal page, and zero-byte pages perform no read.
All extent/index arithmetic is checked. Reads reject incomplete bytes, sparse
holes, cancellation and source changes before/after IO. The structured operation
requires the host's READ capability. A supplied fingerprint never selects a
source or grants permission to edit it.

This API reuses packed aliases/records/unions/arrays and scalar value decoding;
it does not raise `field_array`'s budgets, infer a stride for variable-size
`layout` instances or add MCP transport. Installed JSON templates now have a
desktop `paged_array` tree/controller using this boundary, also reused by the
JSON editor's read-only draft result tree. Owned script arrays do not become
script-local views. See the
[template guide](../templates/README.md#on-demand-fixed-layout-arrays).

### Indexed variable-size layout arrays

`LayoutArrayView` now indexes independent programmable layout instances using
their actual final cursor/field ranges, not an inferred packed stride. A
`LayoutArrayDefinition` supplies declaration-only source/module text, a qualified
layout name, fixed typed arguments, an optional original-index first argument,
offset and u64 count. Optional `byte_len` supplies a checked storage window
for record reads and cursor movement. Metadata-only open validates declarations/arity; it does
not claim that unread records are valid.

The host retains the view and its private, bounded checkpoint map.
`execute_layout_array_read(view, session, index, request, cancellation)` requires
the host's READ capability. `LayoutArrayReadRequest` contains the process-local
index lifetime ID, original binding, start, page size and work budget, never a
caller-selected resume offset. Even an identical reopened definition has a new
index ID and rejects old requests before IO.
Returned checkpoints/positions are observations, not tokens that can restore or
authorize an index. Source/instance/version changes reject the view.

`seeking` responses have no page items and require repeating the same request;
the target boundary can already have been reached on the last scan record.
`budget_exhausted` explicitly returns a partial page with `next_start`, while
`page_full` and `array_end` distinguish a full page from the actual declared end.
Each item contains a complete tagged value plus a read-only `items[INDEX]` field
tree. The end byte offset/total extent is known only after real indexing.

Per-operation caps are 256 record attempts, 1,000 cumulative statements, 1 MiB
source reads, 128 requested items, 256 returned field nodes and a 64 KiB serialized
response. The checkpoint cache holds at most 256 boundaries. Interrupted records
restart at their start; failures/cancellation publish neither partial items nor
cache mutations. Sparse availability is checked before decoding. Layout reads
and fields must stay within their sequential extent. Locals remain isolated;
only the explicit carried value can cross records. The original DSL
call/local/capture/type limits remain enforced as well.

The desktop connects this index to JSON `layout_array` fields:
`program` contains declaration-only `source`, optional `modules`, `layout`,
typed `arguments` and `index_argument`; `count` is a hard maximum with optional
`count_from`. The enclosing field supplies `at`/`at_from`. Compilation validates
programs without executing records. Expand the installed/draft array to load
pages; Pages supports exact decimal/hex indexes. Cold seeks run in bounded
background batches with progress and Pause/Resume. Partial pages advance by the
actual returned count, not the requested page size. Each tree owns at most eight
private index handles and eight loaded array pages. Document/template/draft
changes invalidate them. All executable-layout leaves remain read-only.

Nested arrays can specify a reserved `span`. With `span_from`, that span is
the hard maximum and a checked scalar source supplies the actual length.
This length positions following fields without decoding the records, and
resolves to `byte_len` in the host definition. Explicitly sized ancestor
structs and switch cases constrain that window as well. Page reads report
the actual indexed extent separately; unused reserved bytes are not decoded.
See the [nested packet example](../examples/layout-array/nested/README.md).

Without a span, a containing sequence or packed repeat waits for the bound
array index to reach the verified end. `LayoutArrayView::open_declaration`
honors the enclosing read fence; `TemplateExtents` accepts only a completed
index for that declaration and document. `continue_document_template` then
replays bounded metadata, so dependent fields can appear without re-decoding
the indexed records. See the [deferred example](../examples/layout-array/deferred/README.md).
This template feature does not add MCP transport or `.bt` syntax. See the runnable
[external indexing and desktop example](../examples/layout-array/README.md).

#### Explicit state between records

An optional `carry` object on the host definition or JSON `program` contains
`initial` (a tagged `ScriptValue`) and `reducer` (a qualified function name).
Without it, existing stateless calls are unchanged. With it, the entry layout
receives arguments in this order: optional original index, incoming state,
then fixed arguments. Together they must fit the eight-parameter limit.

After parsing each record, the reducer is called with exactly three values:
`(state, item, index)`. Its return becomes the next record's state. It can use
pure assignments, conditionals, bounded loops and calls to helpers, but it
cannot read or write bytes, inspect the host, move the cursor, emit structures
or publish output. These restrictions apply transitively to helpers, including
imported code. Reducer statements count against the same batch budget as reads
and layout execution.

State may be any valid tagged value up to 8 KiB of retained value data.
Checkpoints retain at most 128 KiB of state charges in aggregate and never
serialize computed state. Each accepted record commits the next offset/state
pair together; an interrupted or rejected candidate cannot advance either.
Older intermediate checkpoints may be evicted and replayed from an earlier
pair. The seed is part of the template, not a client-supplied resume token.
See the [stateful fixture](../examples/layout-array/carry/README.md).

### Owned script values and plans

Tagged `ScriptValue` results preserve u64/i64 precision, canonical float text,
Unicode strings and byte arrays in JSON without requiring output-text parsing.
The read-only structured-analysis endpoint uses the same value model and denies
all typed write families just as it denies legacy writes. This prepares an
adapter boundary; it does not add an MCP server or a JSON-plan commit endpoint.

The core crate exposes `ScriptRequest` and `ScriptPlan` as transport-safe
shapes. Requests are capped at the same safe defaults, and plans contain named
overwrite ranges, output, cursor, variables and a process-local snapshot
binding (document instance, source identity and generation, length, revision).
The binding is a stale-plan check, not a secret or authorization token.
`ScriptPlan` is an informational transport response: the host must retain the
trusted `ScriptExecution` and call `apply_script_execution` against the original
document after its own authorization check, never treat a deserialized plan as
permission to write. The core commit checks the complete binding before any
edit; even two documents sharing a source and revision are distinct. The
legacy `execute_script_request` shortcut checks resource limits but not host
permissions; it is only for trusted local callers and must not be exposed
directly by an MCP adapter.
For untrusted JSON, call `load_script_request_json` before execution. It caps
the serialized request at 512 KiB before parsing, checks the bounded source
length, and rejects unknown fields even inside `limits`. Directly
deserializing an arbitrarily large request bypasses that parse-time bound.

The host can additionally capture a `ScriptEnvironment` bound to the same
document instance, revision, source, generation and length, then call
`execute_script_request_in_environment`. The environment is supplied by the
host, not embedded in `ScriptRequest`, so a client cannot grant itself access.
Its independent permissions cover document-byte reads, session inspection,
region inspection and overlay edit planning. Search, assertions, typed reads,
and read-modify-write commands require byte-read permission. A stale
environment or denied operation fails before
any edit plan can be committed. Region data is capped at 4,096 entries and
names at 256 characters. No native source handle crosses this boundary.

With permission, `session` emits JSON containing session metadata and document
length. `region_count` emits JSON with `count` and `truncated`. `region INDEX`
and `region_at OFFSET` emit a JSON region (offsets relative to the document),
or `null` when no region contains the requested offset. These queries do not
read document bytes; output still obeys the script's output limit.

Structure integrations expose the same boundary through
`TemplateParseRequest` and `parse_document_with_template_request`: a JSON-safe
template document plus bounded `ParseLimits` produces a serializable structure
tree and diagnostics against a caller-owned document snapshot.
`load_template_parse_request_json` applies a 2 MiB serialized-request cap
before parsing and validates the embedded template; callers then pass the
loaded request to the parse entry point. These helpers do not grant document
access or implement an MCP transport.

For a single external read-only entry point, use
`load_structured_analysis_request_json` followed by
`execute_structured_analysis` with a host-selected immutable byte view and
`SessionMetadata`. The version-1 envelope selects either `parse_template` or
`run_script`:

```json
{"version":1,"operation":{"kind":"run_script","request":{"source":"read 0 4"}}}
```

The loader limits the whole JSON envelope before parsing and rejects unknown
fields. Execution revalidates typed requests, clamps the existing script and
template budgets, and grants scripts byte/session/region inspection but never
overlay editing. A script write command fails with `edit_overlay` permission
denied; no write plan is returned. The result is a serializable tagged
`Template` analysis or `Script` plan. The cancellation flag applies to both scripts
and templates. Cancellation or a changed source discards the analysis rather than
returning a partial result. Functions obey the same read-only permissions. The host
still owns authorization, document selection and any eventual mutation workflow. This is
an MCP-ready core boundary, not an MCP server or a permission to access native
files, processes or devices. Format examples such as Terraria PLR remain
external templates and are not registered as built-in application features.

## Static script libraries

`import "lib/record.fobscript"` links a UTF-8 library at compile time. Imports
are top-level metadata, not executable statements. Libraries may declare other
imports, functions, packed types, aliases, integer enums and flags; top-level reads, writes,
messages, variables and branches are rejected even when never called. Operations
inside library functions run only when explicitly called by the main script.
Plain imports share their containing namespace; duplicate exports there are
errors, not overrides. `import "lib.fobscript" as Wire` creates a child namespace.
Main-source references include `call result Wire::decode`, `read_typed Wire::Header`
and `$Wire::Mode.Ready`. Aliases are case-sensitive ASCII identifiers of at most
64 bytes; the import/as keywords are case-insensitive.

Inside a library, short names resolve locally. A nested aliased import creates
`Wire::Child`, while a plain import contributes declarations to `Wire`. There is
no fallback to unrelated globals. `::helper`, `$::Mode.Ready` and
`sizeof("::Other::Header")` explicitly select root references. Type strings in
`sizeof`/`offsetof`/`flag_info` use the same lexical rules as typed IO. Variables,
parameters, enum members, record keys and string literals are not renamed.
Source declarations still have simple names; imports create the namespaces.

The [namespaced example](../examples/scripts/namespaces/record-inspector.fobscript)
loads two libraries with identical Header/read_record names. Both import the
same physical common file under independent Shared scopes. Synthetic bytes
`01 02 03` yield codes 513 and 258. Its paired
[JSON template](../templates/namespaced-record.json) has the same qualified type
catalog. This is static library linking, not `.bt` compatibility, a package
download mechanism or additional filesystem authority.

Open a `.fobscript` file in the desktop script workspace to load its libraries
in a background job. Nested paths are relative to the importing file. The selected
main script's directory is the root; absolute/device paths, `..`, alternate slash
spellings and library symlinks/reparse points are rejected. **Reload libraries**
refreshes dependencies while retaining edits to the main source. Loaded sources
are immutable snapshots. External file changes do not silently replace an
existing preview; reload and preview again to use them. Editing the source or
replacing library snapshots invalidates previews and suspended/completed jobs.
Applying a preview remains one host-authorized Undo transaction.

The [modular record example](../examples/scripts/modules/record-inspector.fobscript)
imports parsing functions, which themselves import shared enum/type declarations.
It expects the synthetic bytes `FF FF 00 03` and does not register a production
file format or write any bytes.

Structured clients supply source strings explicitly:

```json
{"source":"import \"lib.fobscript\"\ncall n increment 4", "modules":{"lib.fobscript":"function increment x\nreturn $x+1\nendfunction"}}
```

`ScriptRequest.modules` defaults to empty for old JSON. Core code never opens
these paths. `validate_imports` checks the dependency graph without execution;
it is not a full command/type validator. Execution and debug requests use the
same linker/interpreter. Results/plans expose linked module names in deterministic
dependency-first order. The read-only structured-analysis service accepts these
bundles but still denies overlay writes, including writes inside imported functions.
No filesystem permission or MCP transport is implied by an import.

All supplied sources and module-path bytes, including unused supplied modules,
share the existing 64 KiB source budget. At most 32 modules, 16 import levels
and 128 expanded graph edges are allowed. Namespace nesting is limited to 16.
Diamond/repeated imports link one copy per (path, namespace); distinct aliases
instantiate distinct symbols. One namespace cannot bind to two different modules.
Expanded linked text uses the requested source budget; source/namespace mapping
metadata has an independent 64 KiB cap. Aliases cannot turn a small supplied
bundle into an unbounded program. Instructions borrow their namespace metadata
rather than cloning a potentially long prefix for every source line.
Cached dependencies cannot bypass the depth limit. Functions/types, statement
visits, access/output, retained locals, call depth and published structures keep
their existing cumulative budgets across all modules. Cycles fail before byte
execution. UTF-8 BOM/CRLF input keeps original one-based line numbering.

Root breakpoints remain plain line numbers. Use `lib/record.fobscript:13` for
library breakpoints in the desktop comma-separated list, or
`ScriptDebugOptions.module_breakpoints` for structured callers. The total limit
is 64 across root/library locations; metadata/comment lines cannot hold breakpoints.
Into/Over/Out and watches retain existing semantics. Pause/frame DTOs add optional
`source`/`definition_source`; suspended states include linked `sources` for display.
Pause/frame DTOs also carry an optional `namespace` (empty/omitted for the root).
Frame watches use that frame's scope, which the desktop displays. One physical
file/line breakpoint applies to all alias instances; the 64-location input limit
counts logical locations, not their bounded internal expansion. Result/plan
module lists deduplicate physical paths, while type catalogs retain qualified names.
Root locations use null/omitted source. Errors retain the importing/executing
library path and original line, not the flattened compiler line.

### Script-local array views

Use these when `field_array` would materialize more items than you need:

```text
packed_view NAME TYPE OFFSET COUNT
layout_view NAME LAYOUT OFFSET COUNT SPAN [ARGS...]
layout_view_indexed NAME LAYOUT OFFSET COUNT SPAN [ARGS...]
let N array_count NAME
let SIZE array_extent NAME
let VALUE read_item NAME INDEX
field_item FIELD NAME INDEX
close_view NAME
```

Opening a view validates its metadata and ranges without reading any items.
Offsets, counts, spans and indexes are checked `u64` expressions. Use `*` as
the span to read up to the end of the source. A packed view jumps directly to
the selected element. An executable view runs an already compiled layout or
union layout and retains at most 256 verified boundaries. The `_indexed`
form supplies the original index as the first parameter; remaining typed
arguments are captured at declaration. `array_extent` reports the packed
size immediately and the actual executable extent only after reaching the end
(read the final record); empty views have extent zero.

`read_item` returns an ordinary owned value. `field_item` also publishes its
exact byte ranges, including overlapping union members. Neither moves the
calling cursor. Reads see the current planned overlay. A successful edit
invalidates executable checkpoints before the next read, since a length field
may have changed. Packed element offsets do not depend on overlay contents.

Both commands consume the same cumulative statement/access limits as the rest
of the script. Cold variable-record seeks can hit those limits even when just
one record is requested. One record runs in an isolated read-only scope and
cannot create nested views, inspect host metadata or write. Up to eight live
views share the ordinary retained-value budget across active/suspended scopes.
Views cannot be passed as values, used in pure debugger watches, serialized in
results or kept across runs. The selected record can be used normally.
An indexed read is atomic in the debugger; inner record statements are metered
but are not separate stepping locations. Template `program.carry` is not part
of the script-local view syntax.

See the [runnable example](../examples/scripts/lazy-arrays/README.md).
The versioned read-only `run_script` request supports the same commands when
the host grants READ; its result contains values/ranges, never view handles.

### Comparison expressions

Comparisons `==`, `!=`, `<`, `<=`, `>` and `>=` are also available inside
value expressions and pure watches. They return unsigned `0` or `1` and
reuse the same typed comparison semantics as `if_eq` / `if_lt` and related
commands. Equality accepts compatible composite values; ordering does not.
As in C, relational comparisons bind more tightly than equality, and both
bind more tightly than bitwise operators. Use `($flags & 1) != 0` to test a
mask. In JSON template source expressions the same operators compare unsigned
integers.

### Short-circuit and conditional expressions

Numeric `!`, `&&` and `||` return unsigned 0 or 1. Zero is false; a nonzero
signed integer, unsigned integer or finite float is true. Text, bytes, arrays
and records are not implicit conditions. `&&` skips its right side when the
left is false; `||` skips it when the left is true. Thus
`$divisor != 0 && 100 / $divisor > 2` safely guards division by zero.

`condition ? yes : no` evaluates only one value and preserves its type:
`$available ? {kind:"accepted"} : {kind:"fallback"}` returns a record, and
`1 ? "selected" : bytes(999)` does not execute the invalid conversion.
The unselected side does not resolve variables, call pure built-ins, index
values or consume retained-value work. Every side is still parsed, so malformed
dead syntax fails. Expression built-ins remain pure; this adds no IO, host
callbacks, assignments or native-call access.

Precedence is arithmetic, shifts, relational comparisons, equality, bitwise
`&`/`^`/`|`, `&&`, `||`, then right-associative `?:`. Parentheses override it.
The shared parser compiles a bounded arena (64 syntax levels, 4,096 work/nodes)
before an iterative evaluator runs; flat operator chains do not recurse on the
evaluation or drop stack. Existing 64-KiB values and 1-MiB expression-value work
limits still apply to selected operations. See the external
[guarded expression script](../examples/scripts/short-circuit.fobscript), which
can run read-only on any source. JSON integer-source expressions use the same
grammar and lazy input resolution, but their compiler validates all branches
against declared numeric sources before runtime.

## Example: inspect a PE signature

On a PE file, this checks the DOS signature, follows the stored PE header
offset, verifies the PE signature, then restores the cursor to `0x40`:

```text
assert 0 4D 5A
seek 0
read_u16le
seek 0x3c
let header read_u32le
let saved tell
seek $header
assert $header 50 45 00 00
seek $saved
tell
```

This DSL is intentionally bounded and is not a compatibility layer for `.bt`
files. It supports its own conditions, loops, typed-value functions and typed
field declarations, packed record/union/array types, aliases, integer enums and flags, not
010 Editor's syntax, dynamic imports or package downloads. No MCP
transport is implemented by these commands.
