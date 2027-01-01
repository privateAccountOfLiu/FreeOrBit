# FreeOrBit JSON Structure Templates

FreeOrBit loads bounded JSON template plans, not unrestricted Python/native code. Use `schema_version: 1` and load a template from the Structure panel.

Type catalogs also accept qualified names such as `Little::Shared::Access`.
Each component remains an ASCII identifier of at most 128 bytes; at most 16
namespace components precede a type name. Member/field identifiers stay simple.
JSON catalogs use canonical names (without a leading `::`); they do not load
script modules or execute namespace code. See `namespaced-record.json` and the
paired `examples/scripts/namespaces/record-inspector.fobscript` for two independent
library views of synthetic bytes `01 02 03`, using the exact same shared registry.

The Structure panel's **Edit JSON…** action opens a generic schema-v1 draft
when no external template is active, or a pretty-printed copy of the current
template. **Validate** checks the definition without replacing the active
template; **Preview** parses the current document without replacing the active
template, with tighter limits of 256 nodes, 64 KiB per field, 256 KiB total
read and 256 repeated items. Preview diagnostics may therefore reflect these
preview-only limits. Clicking a preview field or diagnostic locates its bytes
without applying the draft or changing the active template; stale previews
cannot navigate a changed or different document. **Apply** installs the
validated draft only in the current document;
**Save as…** atomically writes a validated `.json` file and installs it from
that path. An invalid draft leaves both the current template and any existing
destination file untouched.

Template definitions are limited to 1 MiB at the core JSON entry point as
well as in the desktop library scanner. Programmatic `TemplateDocument` and
transport-neutral `TemplateParseRequest` inputs are also checked against the
same serialized-size bound before the request template is cloned. Runtime
depth, expanded-node, read and field-size limits still apply independently.
Integrations should use `load_template_parse_request_json`, which caps raw
request JSON at 2 MiB before deserialization; direct deserialization does not
enforce this network message-size limit.
`parse_document_with_template_request` accepts a read-only `ByteView`, including
an immutable `DocumentSnapshot`, rather than requiring a mutable document
owner. Sparse views should report per-byte availability through
`ByteView::read_with_availability` so NUL-terminated strings distinguish holes
from real zero bytes. A short read produces a truncated field, not zero-filled
data. This keeps the request/response boundary usable by future isolated or
MCP-facing adapters without exposing native handles.
Template magic matching accepts the same view abstraction and never matches a
partially read signature.
Field and bit-slice IDs are capped at 128 bytes and names at 256 bytes to
keep repeated result paths bounded. The transport-neutral parse request also
stops expansion when retained nodes reach an estimated 16 MiB memory budget,
then checks that the serialized JSON is at most 16 MiB. This request-only
limit is distinct from the desktop structure tree. A host should paginate or
request a smaller analysis rather than transmitting an oversized response.

Supported field kinds:

- `use`: instantiate a named layout from the top-level `definitions` map. A
  definition is a non-empty array of fields. The default `layout: "struct"`
  uses child offsets relative to that instance; optional `size` fixes its
  extent. Set `layout: "sequence"` when each child must start after the
  previous child's actual parsed extent, for example a bounded C string
  followed by a scalar. A sequence use cannot set `size`. Each use site has
  its own field `id`, `name`, `at` and optional condition. This avoids copying
  a record layout into every branch or repeat item. Definitions may reference
  other definitions, but unknown names and cycles are rejected at compile time.
  Every definition is validated, even if currently unused. Expansion is
  bounded by the normal depth and node limits plus a 16 MiB retained-layout
  size cap, and the original JSON remains available in the editor. See
  `reusable-record.json` and `reusable-sequence.json`. This is declarative
  type reuse, not execution of 010 Editor `.bt` code.
- `scalar`: `u8`, `i8`, `u16le`, `u16be`, `i16le`, `i16be`, `u32le`, `u32be`, `i32le`, `i32be`, `u64le`, `u64be`, `i64le`, `i64be`, `f32le`, `f32be`, `f64le`, `f64be`
- Unions are shared packed types: `{"kind":"union","fields":[{"name":"bits","type":"u32le"},{"name":"byte","type":"u8"}]}`.
  Named record and union members may also have `label` (up to 256 UTF-8
  bytes) and `description` (up to 4096 bytes). These are presentation only:
  `name` remains the unique member ID and value/path key. The label and
  description appear in structure trees and paged projections and count
  toward the existing metadata and result budgets.
  Instantiate with `named`. Members overlap at offset zero, and the extent is
  the largest member width; records and arrays use that complete extent.
  Scalar leaves remain independently editable, and reparsing updates every
  overlapping view. Truncation is reported per member. Every view consumes
  normal node/read/result budgets; aliases/cycles/metadata limits are shared.
  Empty unions have zero extent. No ABI alignment, active-member tag, native
  capability or format-specific code is implied. See `named-union-record.json`
  and the matching external script example.
- `named`: instantiate a shared packed type from top-level `types`. Records use
  `{"kind":"record","fields":[{"name":"id","type":"u16be"}]}`;
  fixed arrays use `{"kind":"array","element":"Entry","count":2}`.
  Aliases may target records/arrays or scalars. Fields are tightly packed in
  declared order; arrays keep indexed paths and exact element strides. Empty
  records and count-zero arrays have zero extent. The compiler validates even
  unused references/cycles and checks layout arithmetic before expansion.
  Composite field nodes show their declared type; scalar leaves remain editable
  with precise ranges, endian/range validation and enum labels. Compiler caches
  cannot be supplied in JSON and are never serialized. Records allow at most
  256 distinct ASCII-identifier fields, arrays at most 1024 elements; fields and
  enum members share the registry's 1024 total member and 64 KiB metadata limits.
  Expansion remains bounded by existing template depth/node/read/result budgets.
  See `packed-types-record.json` and the matching external script example;
  these reuse one generic layout engine, not format-specific application code.
- Flags are shared scalar types: `{"kind":"flags","storage":"u16le","members":{"None":"0","Read":"1","Write":"2"}}`.
  Storage must resolve to a plain unsigned integer. Both `named` and
  `named_scalar` fields display exact named masks or a deterministic combination
  of members. Unknown bits and known-but-unlabeled bits are shown separately;
  raw numeric values, precise ranges and editable storage are retained. Ordinary
  enums keep their original exact-equality display. The compiler owns the flag
  presentation cache: it cannot be supplied in JSON and is recalculated even
  for programmatically constructed templates. Definitions share the existing
  type/member/metadata limits. See `named-flags-record.json` and its paired
  external script example; flags add no built-in format or host capability.
- `named_scalar`: `name` references a scalar top-level `types` entry. An alias uses
  `{"kind":"alias","target":"u16be"}`. An integer enum uses
  `{"kind":"enum","storage":"i16le","members":{"Error":"-1","Ready":"1"}}`.
  Member values are strings, preserving full u64/i64 precision; decimal and
  signed hexadecimal literals are accepted. Aliases can refer forward to other
  aliases or enums; enum storage can use aliases of plain integers, not floats
  or another enum. All definitions, including unused ones, are validated.
  Names are case-sensitive ASCII identifiers of at most 128 bytes and cannot
  shadow case-insensitive primitive names. The shared registry caps definitions
  at 128 types, 256 members per enum, 1024 members overall, 32 references per
  chain and 64 KiB estimated metadata (record fields share the member budget).
  Alias instances preserve the original
  enum's member identity. Equal numeric members are allowed; the first
  lexicographic member supplies the displayed label. Unknown numeric values
  remain ordinary complete fields. The tree shows the declared type, numeric
  value and matched member; fixed-length editing uses the underlying storage.
  An author description is retained with declared-type/storage information.
  Named enum labels cannot be overridden with a field-local `enum` object.
  Repeated and reusable layouts use the same resolved types. Expansion also
  charges copied labels against the shared 16 MiB retained-layout budget before
  materializing the whole tree. The editor/serialization preserve source names,
  not compiler caches. See `named-types-record.json` and the equivalent
  external `examples/scripts/named-types-record.fobscript`; bytes are
  `FF FF 00 03`. This adds scalar type reuse, not general struct aliases or
  `.bt` syntax compatibility.
- `assert`: check an integer condition at the current cursor. Use `at: 0`
  and omit `at_from`. The `condition` is a statement value source, with
  the same scoped bindings and checked expressions as `if`. A nonzero
  result continues without advancing the cursor or emitting a byte field.
  Zero stops the enclosing sequence and emits a diagnostic at the assertion.
  Optional `message` must be a nonempty single line of up to 512 UTF-8 bytes.
  For example, load [checked-packet.json](checked-packet.json) on
  `82 41 42 00 21`. The payload has length two, followed by padding and a
  trailer at byte four. Remove the trailer to exercise the guard.
- `assert_bytes`: require exact bytes at the field's resolved offset, using
  `"hex": "ABCD"`. Unlike a file-level magic matcher, an assertion works
  inside a nested `struct` or `sequence`; mismatch reports the first differing
  byte offset and stops a surrounding sequence before later fields are
  misinterpreted. It consumes its byte width, counts against parse read and
  field-size limits, and is not editable. See `asserted-record.json`.
- `assert_scalar`: require an unsigned integer at the field's resolved offset
  to satisfy `equals` with optional `op` (`eq`, `ne`, `lt`, `le`, `gt`, `ge`)
  and optional nonzero `mask`. It consumes the scalar's byte width, uses the
  normal read budget, and is not editable. A mismatch records the raw value
  and a diagnostic at the offending offset; a surrounding sequence stops
  before interpreting later fields. `equals` and `mask` must fit the declared
  unsigned dtype, and a masked expected value must lie within the mask. See
  `asserted-scalar.json`.
- `bitfield`: subdivide one unsigned `u8`/`u16`/`u32`/`u64` storage scalar
  into named `slices`. Each slice has explicit `lsb` (zero-based from the
  decoded integer's least-significant bit) and `width` (1–64). Slices must be
  non-overlapping and stay within the storage width; gaps are allowed.
  `dtype` controls byte order. A slice may have a description and numeric
  `enum` labels. Both the parent storage scalar and individual bit slices can
  be edited as one undoable operation. Slice edits preserve neighboring bits
  in the current document bytes. See
  `bitfield-header.json`.
  For use in named records, unions or paged arrays, define a named type
  with `"kind":"bitfield"`, an unsigned scalar `storage`, and the same
  `slices`. Named slice IDs use identifiers and reserve `__raw` for the
  original storage value in typed scripts. The same slice ranges are
  published in ordinary and paged structure trees.
- `bytes`: fixed length with `hex`, lossy `ascii`, strict `utf8`, or strict
  `utf16le` display. Valid UTF text is escaped for single-line editing
  (`\\n`, `\\r`, `\\t`, `\\\\`, `\\u{HEX}`); encoded replacements must occupy
  exactly the same byte length. Invalid UTF data is shown as a hex preview
  with a diagnostic and cannot be edited as text. A fixed UTF-16LE field must
  have an even length; dynamic lengths are checked when parsed. See
  `text-header.json`.
- `dotnet_string`: UTF-8 with a .NET 7-bit encoded byte-length prefix.
  `max_bytes` caps the payload, malformed prefixes and invalid UTF-8 produce
  diagnostics, and the displayed field includes both prefix and payload.
- `cstring`: NUL-terminated text with `display: "ascii"`, `"utf8"`, or
  `"utf16le"` and a mandatory `max_bytes` payload bound. UTF-16LE uses a zero
  16-bit code unit as its terminator, requires an even byte bound, and supports
  surrogate pairs. The terminator counts toward the field extent, so the next
  `sequence` child starts immediately afterward. An empty string is allowed.
  Missing NUL, invalid UTF-8/UTF-16LE, or a value longer than the
  declared maximum produces a diagnostic; parsing stops before following
  sequence fields. The payload is previewed, and variable-length string
  editing is not currently available. Scanning grows bounded chunks and
  charges successful chunks against `max_total_read`; an unreadable byte after
  the NUL does not invalidate the string. See `c-string-record.json`.
- `align`: move a `sequence` cursor to the next absolute byte boundary after
  preceding fields. Set `boundary` to a power of two from 2 to 4096. Padding
  bytes are represented by the field's extent but are neither read nor
  validated; an already aligned cursor consumes zero bytes. An alignment past
  EOF is truncated. Use this after variable-length fields when subsequent
  scalars must start on a fixed boundary. See `aligned-record.json`.
- `struct`: nested fields at offsets relative to the struct
- `sequence`: nested fields laid out in order. Each child's `at` is relative
  to the cursor after the previous child's actual parsed length, so a
  variable-length string can be followed by further fields. A false `when`
  condition consumes no bytes. Parsing stops on an invalid or truncated child;
  `at_from` is not permitted on direct sequence children.
- `switch`: a bounded tagged layout. `selector: { "at": 0, "dtype": "u8" }`
  reads an unsigned tag relative to the switch base; each case supplies a
  numeric `value` and its own `fields`. An optional `default` field list is
  used when no case matches, and optional `size` fixes the displayed extent.
  At most 256 distinct cases are allowed. Only the selected branch is parsed
  and charged against the read/node limits. Set `strict: true` to reject an
  unlisted selector rather than choosing an empty branch. See
  `tagged-record.json`.
- `repeat`: a bounded number of items with an optional stride. Set
  `count_from: { "at": 0, "dtype": "u16le" }` to read the runtime count
  relative to the repeat base; `count` remains the hard maximum and protects
  parsing from hostile input.
- `repeat_until`: consecutive variable-sized items until exact bytes in
  `sentinel_hex` are encountered. `max_count` is mandatory; the sentinel is
  consumed and included in the field extent. Missing sentinels fail closed.
- `counted_repeat`: an integer `count_dtype` prefix followed by consecutive
  variable-sized items, bounded by `max_count`. Negative and oversized counts
  fail closed.
- `bitmask_repeat`: an unsigned `mask_dtype` prefix followed by one item for
  each set bit selected by `mask`. Child indexes are bit positions. All three
  packed-repeat kinds require an unconditional item at offset zero and stop
  if an item is invalid or makes no forward progress.

For a variable-sized byte field, set
`"length_from": { "at": 0, "dtype": "u16le" }` inside its `kind`.
The unsigned length is read relative to the containing struct or repeat item;
`length` remains the hard maximum. A zero runtime length is allowed. An
unreadable length produces a diagnostic, while a value above the maximum is
clamped and marked invalid. Only the resolved byte length is shown or edited.
See `variable-payload.json` for a header with a pointer and bounded length.
Dynamic `length_from`, `count_from`, and `switch.selector` values may include
`"scale"` and `"add"`; `at_from` supports the same pair. The resolved value is
`raw * scale + add`, where omitted values default to 1 and 0. For example,
`"length_from": { "at": 0, "dtype": "u8", "scale": 2 }` treats a stored word
count as a byte length. `scale` must be positive, arithmetic overflow is
diagnosed, and `length`/`count` remain hard maxima after transformation.
Switch case values refer to transformed selector values. See
`scaled-layout.json` for a complete example.

A length, count, layout-array span or switch selector can reuse an already
parsed integer: `{"field":"count","at":0,"dtype":"u16be"}`. The ID is looked up
among previous declarations in the current container and then its enclosing
containers. Use the exact field ID, not its display name or a tree path.
Only a completed integer scalar (including a named integer scalar) can supply
the value. A nearer skipped, failed or non-integer declaration shadows the same
ID; inner declarations are not visible outside their container. Missing or
incompatible fields are diagnosed without reading the input again. With
`field`, use `at: 0` and omit `base` or set it to `parent`. The `dtype` must
match the scalar's unsigned representation, including width and byte order:
for example, an `i16be` supplies its raw bits as `u16be`. This form does not
apply to `when` or `at_from`.

To traverse a completed record, add `members` to the field source:
`{"field":"header","members":["core","count"],"at":0,"dtype":"u16be"}`.
Each segment is an exact ID (periods inside an ID are literal), with at
most 16 members. Intermediate nodes must be completed struct/sequence
records or bitfield storage. A bit slice uses its unsigned storage
`dtype` and contributes only its extracted value. A missing, skipped,
incomplete or mismatched node fails without rereading bytes or falling
back to another root. Arrays are not traversable by this syntax.

A value source can instead set `"view_length": true` to use the bound
logical document length as `$raw` without reading any bytes. Use
`"at": 0`, `"dtype": "u64le"`, no `field`, and omit `base` or set
it to `parent`. For example, a paged payload with a reserved four-byte
trailer can use `"count_from": { "at": 0, "dtype": "u64le", "view_length": true, "expr": "$raw - 4" }`.
This is the whole logical document length, not the current cursor or
enclosing record's length. Field and page bounds still apply.

`repeat_records` walks consecutive items at their **actual** ends. Set
`max_count` and an unconditional `item` at offset zero, and optionally
choose one of `count` or `count_from` for an exact count. With neither,
it stops at the document end or the nearest enclosing storage boundary.
There is no prefix, terminator read, implicit padding or inferred stride.
An incomplete item, exhausted record cap or zero-byte advance stops the
walk with a diagnostic. Items are materialized under the normal budgets;
any paged payload inside an item still opens without reading its body.

Records (`struct` and `sequence`, including expanded named layouts) may
define `presentation.value` or `presentation.comment`. Each is a list of
up to 32 text parts, for example:

```json
{
  "value": [
    { "kind": "ascii", "field": "tag" },
    { "kind": "literal", "text": " — " },
    { "kind": "unsigned_decimal", "field": "length" }
  ]
}
```

Use exact field IDs. Optional `members` traverses up to 16 exact child
IDs below `field`, for example `{"kind":"unsigned_decimal","field":"info","members":["flags","mode"]}`.
Intermediate nodes must be records; a bitfield can supply a terminal
named slice. Periods inside IDs are literal, and arrays cannot be indexed
by this syntax. `signed_decimal` and `unsigned_decimal` reuse
decoded integer scalars and require values representable as i32/u32
respectively. `ascii` reads a fixed 1–256-byte field or byte array's known
range, ends at the first NUL, and accepts printable ASCII. Each output
has a 1,024-byte maximum. Presentation is evaluated only for a complete
record, under the normal read and result budgets; an unavailable value
does not change the record's extent, identity or edit permissions.

A `number` part shares the script's bounded numeric formatter, for
example `{"kind":"number","field":"code","options":{"format":"hex_upper","width":4,"zero_pad":true}}`.
Options use the same format names, a minimum width up to 64, and
float-only precision up to 16. `integer_bits` is 32 or 64 (default 64);
out-of-range values are unavailable, not wrapped. Floating formatting
requires a finite decoded float and `integer_bits:64`. Numeric text
reuses typed observations without additional reads. The record's
1,024-byte combined output limit remains unchanged.

Integer `number` parts may add `expr`, evaluated with this decoded integer as
`$raw`, for example `"expr":"2 * $raw"`. The shared checked i128 grammar supports
arithmetic, comparisons, bitwise operations and guarded `&&`/`||`/`?:`; there
are no byte reads, assignments, callbacks or new variables. Source is capped
at 512 bytes and all syntax/variable names are validated before execution.
The final value must fit the selected 32/64-bit numeric format. Floating
number expressions are not accepted; direct finite float formatting is unchanged.

Scalar fields and scalar `presented` named types use `presentation.scalar:true`.
Their recipes see exactly one immutable virtual member named `raw`, with no
`members` path. The normal number/choice/literal parts then apply, for example
`{"scalar":true,"value":[{"kind":"number","field":"raw","expr":"2*$raw","options":{"format":"signed_decimal"}}]}`.
This virtual member is not a byte child, local variable or layout binding.
Results retain the original scalar in `value` and optionally publish formatted
text separately as `display_value`. The desktop displays the latter, exposes
the raw value in a bounded tooltip, offers separate copy actions, and always
edits the raw numeric value. This is not an inverse formatter or a `.bt` write
callback. Array page values, field offsets/types, cached counts and script
values remain raw. Unavailable arithmetic/non-finite display text produces a
warning and falls back to the raw value without failing physical parsing.
Existing typed-decoder rejection rules still apply before page presentation.

Packed types can retain record text across nesting and on-demand paging:
`{"kind":"presented","target":"RawRecord","presentation":{"value":[{"kind":"unsigned_decimal","field":"n"}]}}`.
The target must resolve to a packed record, or a scalar with `scalar:true`;
aliases retain the recipe.
The wrapper does not add storage, nodes or edit authority. A field's
explicit `presentation` overrides the type's default recipe. Ordinary
parsing and paged field trees share formatting rules; page formatting
reads from the decoded page rather than the source. Unavailable page
text reports warning-severity diagnostics, leaving geometry complete.
The full rendered field page, including diagnostics, is capped at 64 KiB.

A `choice` text part uses 1–16 ordered cases with an integer
reference (`field` and optional `members`), signed 64-bit comparison literal (`equals`), and
`text`. Optional `op` is `eq` (the default), `ne`, `lt`, `le`,
`gt` or `ge`. Comparisons preserve the member's signed or unsigned
numeric value, without floating-point conversion. It emits the first
matching text or an optional `fallback` string. If nothing matches and
there is no fallback, text is unavailable and reports a warning; the
field geometry is unchanged. It does not reread members.

`length_from`, `count_from`, and `switch.selector` also accept a checked
`expr` using `$raw` for their main unsigned value and up to 16 named unsigned
`sources`. For example,
`"expr": "($raw & 15) * $width", "sources": { "width": { "at": 1, "dtype": "u8" } }`
combines two fields relative to the same containing base. A named source may
instead specify `"base": "document"` to read at an absolute document offset;
omitting `base` retains parent-relative behavior. This is useful when a nested
record depends on a file-level header. Document-relative named reads do not
inflate the containing record's declared span. The expression is
evaluated before optional `scale` and `add`, and supports parentheses,
unsigned arithmetic, bitwise operators, and shifts. Each source read counts
toward the total-read budget; missing bytes, overflow, division by zero, or
an unknown variable produces a diagnostic. Expressions are limited to 512
bytes and use the same bounded syntax evaluator as scripts. See
`expression-source.json`. The same `expr`/`sources` form also works in
`at_from` and `when`: offsets apply `scale`/`add` after expression evaluation,
while conditions apply their optional mask and comparison afterward. See
`expression-layout.json`.

Within integer expressions write decimal, hexadecimal (`0xFF`), binary
(`0b1111_0000`) or octal (`0o17`) literals. Prefixes are case insensitive.
A single underscore may separate two digits valid for that radix. Ordinary
JSON number fields still follow JSON syntax.

| Expression | Result and constraints |
| --- | --- |
| `min(a,b)`, `max(a,b)` | Smaller or larger integer |
| `clamp(n,lo,hi)` | Inclusive bounds, requiring `lo <= hi` |
| `ceil_div(n,d)` | Rounded-up quotient for `n >= 0`, `d > 0` |
| `align_up(n,a)` | Next multiple at or above `n >= 0`, positive power-of-two alignment |
| `bits(n,start,width)` | Unsigned 64-bit slice, bit 0 is the least significant. Width must be positive and the slice must fit. |

The compiler checks names and argument counts even in unreachable template
branches. Runtime checks on the actual numbers apply only to evaluated calls.

Expressions also support numeric `!`, short-circuit `&&` / `||` and
right-associative `condition ? yes : no`. Logical results are 0 or 1.
Comparisons bind before bitwise operators, followed by `&&`, `||`, then `?:`.
An expression containing `&&`, `||` or `?` resolves only selected inputs:
an unused `$raw`, named byte source or cached binding performs no read or
lookup, and division by zero in an untaken branch is not evaluated. Selected
inputs are cached once per expression. Compilation still validates the entire
integer expression, variable names and source descriptors, including dead
branches. Existing expressions without these operators retain their original
eager source-read order and span contract. Lazy source descriptions do not
reserve storage for untaken reads; actual selected reads remain fenced by the
containing byte window and cumulative read/cancellation budgets.

Named expression sources can also reuse an earlier integer observation:
`"width": { "at": 0, "dtype": "u16be", "field": "header", "members": ["width"] }`.
IDs are exact lexical keys; periods inside IDs do not split paths. A
missing/shadowed/incompatible observation fails and never falls back to a
byte read. Binding sources require zero `at` and parent `base`. Signed
integer `dtype` is allowed only for bindings and rejects negative values;
unsigned `dtype` retains raw-bit semantics. A named source can instead use
`{ "at": 0, "dtype": "u64le", "view_length": true }` for read-free document
length. These modes exclude each other and follow the primary value-source
rules. Neither binding nor length metadata adds IO or local source span.
Legacy positional sources keep their existing reads, bases and budgets.

Independent dynamic array maxima may exceed u64 when added even though an
actual document fits. Dynamic sequence upper bounds saturate at u64::MAX;
fixed geometry overflow still fails compilation. Resolved offsets, array
ranges, storage windows and read budgets are checked exactly at runtime.
For large byte fields, structure results format only the first 512 source
bytes as a preview while retaining the full offset and size. The Structure
panel offers direct field editing only up to that preview size; use the hex
editor for larger ranges.

Scalar fields can add an optional `enum` object whose numeric keys map to
labels. For example, `{ "0": "None", "1": "Ready" }` is shown as an
annotation in the structure table while the editable value remains the raw
number. Enum labels are limited to integer scalar fields and at most 256
entries.

Every field may also provide an optional `description` (up to 4096 bytes).
The description is preserved in structured analysis responses and appears in
the Structure panel field tooltip, which makes larger templates easier to
navigate without changing the compact table layout.

Every field can also use `when` to conditionally appear based on an unsigned
scalar relative to its containing struct or repeat item. For example,
`"when": { "at": 0, "dtype": "u8", "mask": 1, "equals": 1 }` includes
the field only when bit 0 of the byte at the containing base is set. Without
`mask`, the entire value must equal `equals`. Conditional reads count toward
the template's read budget; an unreadable condition produces a diagnostic and
a truncated/invalid field rather than silently hiding it. Conditions on
repeated items are evaluated separately for every item. See
`conditional-header.json` for a complete example.
Set `"op"` to `"eq"`, `"ne"`, `"lt"`, `"le"`, `"gt"`, or `"ge"` to compare
the unsigned source (after the optional mask) against `equals`. The default
is `"eq"`, so existing templates keep their behavior. For example,
`"when": { "at": 0, "dtype": "u8", "op": "ge", "equals": 3 }` selects
a field for format versions 3 and newer. The threshold must fit the source
scalar type, and masked thresholds must fit inside the mask. See
`versioned-header.json` for a complete v1/v2 versus v3+ payload layout.

Use `at_from` for pointer-based layouts. The unsigned pointer is read at
`at_from.at` relative to the containing struct or repeat item. The field's
final offset is the transformed pointer value plus its static `at` displacement, relative
to either the containing base (`"base": "parent"`, the default) or the whole
document (`"base": "document"`). For example,
`"at_from": { "at": 0, "dtype": "u32le", "base": "document" }` follows
a little-endian absolute offset stored at the containing base. For
sector-indexed data, `"scale": 512` converts a stored LBA to a byte
offset before the base and static displacement are added. Pointer reads
count toward the read budget; overflow and missing bytes produce diagnostics.
The compiled template's `span` describes the statically declared layout and
pointer sources, not the possible runtime extent of pointer targets. See
`pointer-header.json` for an example.

Matchers are optional. Extension matching is case-insensitive. Magic matching uses an absolute offset and an even-length hexadecimal string. Manual loading remains allowed when matchers do not match, with a warning.

Offsets are relative to the containing struct, repeat item, or sequence cursor. Templates are validated before execution and are subject to depth, node, repeat, field-size, and total-read limits. Python `.py` templates are not executed by the Rust application.

Unlike 010 Editor's automatic padded/unpadded bitfield packing, this JSON
kind requires explicit bit positions and currently covers one storage scalar
per field. It does not infer ABI packing or execute `.bt` expressions.

See `example-header.json` for a complete nested and repeated template.

An optional, format-specific acceptance example lives outside this template
library at [`examples/terraria-plr-v319`](../examples/terraria-plr-v319/README.md).
It exercises sequential fields and packed repeats but is not built into the
application or scanned unless its directory is explicitly registered.

Built-in detection currently covers PE DOS, PNG IHDR, JPEG, GIF, WebP, ZIP local headers, PDF headers, ISO BMFF/MP4 `ftyp`, and ID3/MPEG Audio headers. Content signatures outrank filename extensions.

The external [dynamic record-array script](../examples/scripts/dynamic-record-array.fobscript)
uses the same four packed type definitions as `dynamic-record-array.json`. The
script's `field` accepts full packed composites; `field_array` takes a runtime
count and returns owned values plus exact, read-only range trees. JSON continues
to use bounded `counted_repeat` (this example's cap is two records). A JSON counted
wrapper includes its prefix, unlike the script's array-only range. These are
opt-in examples, not additional built-in format detection or `.bt` compatibility.

## On-demand fixed-layout arrays

`paged_array` declares a large homogeneous fixed-layout array without expanding
its elements during template parsing. For example:

```json
{"id":"words","name":"Words","at":0,"kind":{"type":"paged_array","element":"u16le","count":4096}}
```

`element` is a primitive or a type from the shared `types` catalog, including
packed records, aliases, unions, enums, flags and nested fixed arrays. Its stride
is computed by the compiler; input cannot supply a stride/cache. `count` is a u64
maximum; optional `count_from` uses the same checked unsigned/expression source
as byte lengths, relative to the containing struct or sequence cursor. The full
range must fit the selected view. Count zero and zero-byte element layouts are
valid. Range overflow, unknown types and ambiguous field paths are rejected or
diagnosed rather than redirected to another field.

Parsing emits one field plus a `StructureAnalysis.paged_arrays` descriptor keyed
by its path. It reads only the optional count/condition/offset sources, not the
array data, and does not consume a repeat/node budget per unexpanded item.
`Complete` on this field means the declaration/range is valid; it does not claim
that every element has been read or validated. The original request/template
retains the shared type catalog; descriptors never copy that catalog per item.

Load [paged-word-array.json](paged-word-array.json) in the desktop Structure pane
against a source at least 8192 bytes long. Expand the array to load it; use the
compact previous/next arrows, or open **Pages… / 分页…** for First, Last, Load,
decimal/hex indexes and page size. Advanced controls float above the tree rather
than displacing its rows. Pages run through the shared
background job manager. A document keeps at most eight loaded array pages; moving
to another page replaces that array's old children. Filtering searches loaded
pages only. Scalar leaves use the normal version-checked, one-Undo editing path;
after an edit the same page anchor can reload under the new document binding.

The core cap is 128 requested items, 256 value nodes and 64 KiB source bytes per
page, plus the existing value/field metadata and depth budgets. The desktop
reduces its displayed page size to fit the node budget for complex elements;
the Last command calculates its index after fitting that size, including before
the first page has been loaded. Collapsing a pending array remains respected
when its data arrives.
Other exhausted budgets report an error and allow smaller pages. An individual
element still has to fit these bounded value/tree budgets. Pending results bind
to session, document instance/revision/source generation, template generation and
request ticket. Changing sources/templates or closing a tab cannot install a
stale page in another view.

The JSON editor also supports these pages without applying the draft. Preview
and completed debug runs retain their own compiled catalog and read-only tree,
with the same paging controls/cache bounds. The first array's first page opens
automatically unless it needs a deferred extent; other arrays load when
expanded. Source JSON folds away after a
successful preview and can be reopened for editing. Fields and diagnostics are
scrollable, not limited to the first 20/8 entries. Field clicks locate bytes;
preview context menus only copy values/paths and never offer edits.

Each preview has a distinct identity, even when reopening identical JSON. Editing
the draft, changing/replacing the document, applying the template or closing its
editor invalidates pending page results; no fallback installs them into the
active Structure tree. Script-local array views are a separate
[script feature](../docs/script-reference.md#script-local-array-views).
Template pages do not change `field_array` limits, implement `.bt`
syntax or grant MCP/native write authority. Paused debugger watches still show
declarations; page browsing is available in the completed result, not a new
debugger stepping protocol.

## On-demand executable variable records

Load [layout-record-array.json](layout-record-array.json) against
[the external data fixture](../examples/layout-array/data.txt). `layout_array`
uses a `program` object (declaration-only `source`/`modules`, `layout`, typed
`arguments`, optional original-index argument), a maximum `count` and optional
`count_from`. The enclosing field supplies `at` or `at_from` as usual. Unlike
`paged_array`, there is no stride and the full extent is unknown until indexed.

Expand the tree or use Pages to load/seek. Cold seeks run in bounded background
batches, showing progress and Pause/Resume. A partial page reports its actual
next index. Installed and draft trees each own at most eight private index
handles and eight loaded pages; an index retains at most 256 verified boundaries.
Source/version/template/draft fences are shared with fixed arrays. Executable
record leaves are read-only, not ordinary scalar-edit declarations.

Nested arrays can declare `span` to reserve a byte length. Optional
`span_from` resolves the actual length, with `span` as its maximum. Its
source is relative to the containing base, as for `count_from`.
The reserved length advances a sequence and fences record IO; it remains
unchanged even if indexed records use less space. Explicitly sized ancestor
structs and switches also bound deferred array storage. See the
[nested packet example](../examples/layout-array/nested/README.md).
Without a span, a nested array's end is initially **pending**, not zero.
Sequences and packed repeats stop before dependent fields/items; siblings
with independent offsets can still be read. Use **Resolve layout** or browse
through the final record to resume parsing. A fixed-stride `repeat` with
unknown item extents requires an explicit stride and fixed item offsets;
each slot bounds its item reads, and the final extent is inferred from the
resolved children. A zero-record array consumes no bytes and need not wait.
See the [deferred packet example](../examples/layout-array/deferred/README.md).

Programs reuse the bounded script interpreter with read-only record-local
access, not native/Python execution or file/network access. `.bt` compatibility and MCP
transport remain separate work. See the [host/API guide](../examples/layout-array/README.md).

[layout-union-array.json](layout-union-array.json) uses parameterized
`union_layout` members in each item. The raw, text and leading-byte views
overlap; the next record starts after the maximum extent, not their sum.

[`layout-carry-array.json`](layout-carry-array.json) shows the optional
`program.carry` contract: a tagged initial value and a value-only reducer.
Each record receives the prior state as an explicit parameter; checkpoints
store verified offset/state pairs privately. See the
[stateful example](../examples/layout-array/carry/README.md).

## Legacy Python migration

For a separate 010 Editor migration path, [import supported `.bt`
declarations](../examples/bt-import/README.md) into an editable JSON draft.
The importer never executes the source or resolves its includes. To locate a
count or length at an absolute document offset, a value source can now use
`"base": "document"`; the default is still `"parent"`, and named expression
sources retain their individual bases.

The JSON editor now runs draft Preview in the background and offers field-path
breakpoints, Into/Over/Out, Pause/Continue/Stop and pure watch expressions.
Neither preview nor debugging installs a template or edits bytes. See
[JSON template debugger](../docs/template-debugger.md) for limits, ownership and
integration APIs. Format-specific examples remain external opt-in templates.

The offline migration example recognizes static literal calls such as `u16_le(...)`, `u32_be(...)` and `bytes_hex(...)` without importing or executing the Python file:

```powershell
cargo run -p freeorbit-core --example migrate_python_template -- legacy.py migrated.json
```

Input is limited to a regular UTF-8 file of at most 1 MiB. Dynamic expressions, multiline calls and control flow are deliberately not evaluated; the tool emits warnings so those portions can be recreated as bounded `struct`/`repeat` declarations manually. Output is compiled through the same strict template validator before it is written.

## Uniform record paging

Schema-v1 also supports typed integer `local` statements and checked `seek`
statements inside sequential layouts. Local values live only in lexical/debug
observations, not editable byte rows. A seek's `value` uses `statementSource`;
`relative: true` allows signed backward/forward moves. `scalarRead.cursor: true`
provides the current logical layout position without IO. Signed statement
expressions use checked wide intermediates and assignment-range validation;
length/count expressions retain their existing unsigned semantics. The parser
tracks final position separately from a group's observed byte envelope, so a
saved-position restore does not erase distant fields or advance to their end.
Existing read windows, cancellation, node/read/result budgets and source fences
still apply. See the [generic cursor/locals example](../examples/bt-import/cursor-locals.bt).

`assign` has a lexical `target` ID and a signed `statementSource` value. It
updates only an earlier integer `local`, range-checking the original declared
type before committing the new value. The statement has its own unique ID,
does not introduce a binding, consume bytes or publish an editable row. It is
allowed in a sequential layout; nested branches can update an enclosing local,
while nearer declarations shadow outer names. Failed assignment stops that
sequence. Mapped fields are never writable targets, even if they shadow a
local. Stateful assignment-bearing records use ordered execution rather than
uniform `record_array` paging; existing readers retain immutable captures.
See [mutable locals](../examples/bt-import/mutable-locals.bt).

`if` uses a checked signed `condition` (`statementSource`), one `then` field,
and an optional `otherwise` field. Zero is false. Only the selected branch
executes; its fields have their own lexical scope and normal debug paths.
Use a `sequence` for a multi-statement branch. The branch header requires
unconditional `at: 0` without `at_from` (put offsets on fields inside the
sequence). Cursor restoration and the observed storage envelope stay separate,
as for loops and sequences. The
normal loop-transfer/storage-boundary validator also walks these branches.
This general node supports compound imported predicates without coupling
templates to the desktop or to a particular file format. See
[guarded arithmetic](../examples/bt-import/short-circuit.bt).

`loop` is an ordered pre-test node with `condition` (`statementSource`),
`max_iterations`, `item`, and optional `step`. The condition is evaluated at the
current logical cursor before every iteration, including the terminating test;
zero is false and any other checked integer is true. Each item has an indexed
path and its own scope; a separate step executes after the item's scope ends.
Use sequences for multi-statement items/steps. Computation-only loops need not
advance bytes, but every condition and executed node shares the cumulative
node/read/result/cancellation meters. Reaching the iteration limit with a true
condition is an explicit error, not silent successful truncation. Actual reads
and seeks remain inside their containing storage window. Loop-bearing records
are ordered, not uniform `record_array` items. See
[ordered loops](../examples/bt-import/ordered-loops.bt).

With `post_test: true`, a loop executes its first item before evaluating the
condition, supporting `do-while`. Zero-storage `break` and `continue` nodes may
appear in loop body/step sequences and dynamic switch arms. `break` completes
the nearest loop immediately; `continue` advances to its separate step, then
the next condition. Skipped nodes perform no IO. Control transfers cannot cross
positional structs, fixed-size switches or repeated/stride storage boundaries;
the compiler checks this after named-layout expansion. A nested loop can still
own its own control inside such a container. Events are budgeted/debuggable but
not editable byte rows. Loop display names include source lines, and result
items show their indices without changing stable paths or edit ranges.

The schema-v1 `record_array` kind pages executable template records whose
stride is proven from cached outer fields, without reading a first item.
It works in installed/draft desktop trees and the read-only analysis host.
See [the synthetic example and limits](../examples/template-array/README.md).
Standalone `--array` exports use a separate configuration, not this schema.
