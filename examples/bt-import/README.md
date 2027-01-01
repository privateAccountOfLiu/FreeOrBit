# Import a bounded Binary Template

Open `data.txt` in FreeOrBit. In the Structure pane, choose **Load template…**
and select `packet.bt`. FreeOrBit opens the generated JSON in an unapplied
draft and previews it. Use **Apply** to install it for the current document,
or **Save as…** to save a normal JSON template. A failed import leaves the
installed template and any previous draft unchanged.

This synthetic example uses the same `Row` declaration in both byte orders.
The little-endian header's overlapping word view reads `16961` at `0x0`.
The array's 32 big-endian records start at `0x4`; the last one occupies
`0x61–0x63`, with a word value of `17220`. The trailer is `8511` at `0x64`.
Array bodies are read on demand, not when the template is declared.
The imported tree preserves the literal `Packet header` and `Row tag`
display names; their paths still use the original identifiers.

The importer supports a bounded template-language subset:

- Integer and 32/64-bit floating-point types, common 010 Editor aliases,
  `typedef`, and packed `struct`/`union` types, including anonymous nested
  composites and earlier top-level tags. A previously defined tag can be
  used with its matching keyword or directly as a type name.
- Top-level integer enums, including anonymous `typedef enum`, explicit
  storage such as `enum <ubyte>`, and automatic increment. Initializers
  accept signed literals or earlier enum constants. The importer preserves
  numeric storage and labels in the shared named-type registry, including
  packed members and paged array items.
- Comma-separated declarations, fixed literal arrays, and arrays sized by
  an earlier visible 8/16/32/64-bit integer field or integer local. Inside a structure, the
  count can come from a preceding member or an already mapped enclosing
  declaration at the instance site. Counts can
  traverse records with dot notation, for example `header.core.count`,
  and can use a named unsigned bit slice up to 32 bits inside a record.
  Variable structures
  lower to reusable sequential definitions, including nested single
  instances. A record array whose extent depends on its own mapped bytes
  requires literal `optimize=false` on its declaration or typedef. A
  separate uniformity proof also accepts default/`optimize=true` arrays
  when all branch selectors and member counts depend only on immutable
  outer declarations or `FileSize()`, including through nested records.
  Local shadowing and bit-slice dependencies participate in the proof.
  No stride is guessed from a first element. Proven uniform arrays now lower
  to ordinary JSON `record_array` pages, including direct last-row seeks and
  lazy nested member arrays. They do not use the 1,024-row sequential cap.
  Explicit `optimize=false` walks remain bounded sequential imports.
  See [uniform template arrays](../template-array/README.md).
  Variable-size unions are not imported. Negative counts and ranges that
  do not fit the source stop the containing sequence.
- Array sizes can also use checked arithmetic over integer literals,
  `sizeof(PreviouslyDefinedFixedType)`, `FileSize()` and up to 16 distinct
  previously mapped integer references (including member paths/bit slices).
  Repeated references share an input. Operators are `+`, `-`, `*`, `/`, `%`,
  `&`, `|`, `^`, `~`, `<<` and `>>`, with parentheses. This is checked
  nonnegative u64 size arithmetic, not C integer-promotion/wrapping semantics.
  Negative signed inputs/intermediate values, overflow, zero divisors and
  shifts outside 0..63 fail rather than producing guessed geometry.
  Field inputs reuse typed observations in their original byte order;
  `FileSize()` is read-free. Expressions participate in lexical capture,
  shadowing and uniformity analysis like simple counts.
  Fixed-stride arrays stay paged. Typedef arrays and union members require
  constant counts. `FTell()` supplies the current logical position without
  reading bytes. General calls, casts and assignments inside expressions remain unsupported.
- Initialized/default-zero integer `local` declarations (including comma
  declarators), checked integer expressions and lexical shadowing. These do
  not consume file bytes or become editable rows. `FSeek(expr)` changes the
  sequence's absolute position; `FSkip(expr)` uses a signed relative delta.
  Both support saved locals, mapped integer inputs, `sizeof`, `FileSize()`
  and `FTell()`. Out-of-window/overflowing targets stop the sequence with a
  diagnostic. Arithmetic uses checked wide intermediates and checked local
  assignment ranges, not C casts/promotion/wrapping. Unrestricted execution,
  string/float/array locals and arbitrary calls are still unsupported.
- Integer-local reassignment with `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`,
  `|=`, `^=`, `<<=`, `>>=` and standalone prefix/postfix `++`/`--` statements.
  Assignment updates the nearest visible local, including an outer local
  from a branch or ordered record body. A mapped scalar/member cannot be a
  target: parsing does not write the source. Overflow and invalid arithmetic
  stop the sequence before following IO. Assignments inside expressions and
  assignment chains are rejected. Records containing assignments currently
  require `optimize=false`; random-access pages do not execute stateful outer
  mutations. Existing readers freeze their captured values before later
  assignments, so browsing an earlier array cannot see a newer local value.
- Ordered `while(condition)` and `for(initializer; condition; step)` loops,
  nested loops and computation-only/empty bodies. Conditions use the checked
  integer expression grammar, including comparisons, unary `!`, `FileSize()`,
  `FTell()` and read-free `FEof()`. `for` accepts local integer declarations or
  assignment initializers, omitted sections and comma-separated assignments in
  its initializer/step. As documented by 010 Editor, initializer declarations
  remain visible after the loop; body-local scopes remain separate from the
  step. Imports use a 1,024-iteration ceiling, additionally capped by caller
  budgets. Loop-local `break` skips the step and the next condition; `continue`
  skips the rest of the body but still runs a `for` step. Nested loops consume
  only their own transfer. `do ... while(condition);` runs its body before its
  first test. Regular switch-arm endings remain switch exits, not loop exits.
  Struct-specific exits and conditional/block-nested switch breaks are rejected
  rather than silently retargeted. Assignment expressions and arbitrary calls
  are not approximated. A simple
  one-declaration top-level EOF loop retains its existing record-walk lowering.
  General loops lower to ordinary JSON `loop` nodes, including inside records
  using `optimize=false`; no format-specific parser branch is added.
- Checked numeric `!`, short-circuit `&&`/`||`, right-associative `?:`, and
  compound `if` predicates. Untaken expressions perform no arithmetic or
  input lookup. The entire integer grammar and its declared operands are
  validated, even in dead branches. Simple legacy branch shapes retain their
  paths; richer predicates lower to the normal JSON `if` node. Conditional
  values are checked integers, not C's implicit promotion/wrapping rules.
  General enum expressions, arbitrary calls and expression assignments remain
  outside the importer subset.
- Top-level `LittleEndian()` and `BigEndian()`. Without one, the desktop
  uses the current byte-order setting; the CLI uses its argument.
- Default padded unsigned bitfields (including unsigned enums), at the top
  level or in records. Adjacent slices of the same storage width share a
  unit until it is full or the next slice would cross it. Unnamed slices
  reserve space. The default is least-significant first for little endian
  and most-significant first for big endian. See the
  [010 Editor bitfield rules](https://www.sweetscape.com/010editor/manual/Bitfields.htm)
  and the `padded-bits.bt` fixture. Signed and unpadded bitfields, explicit
  direction overrides and ambiguous packing across control flow are rejected.
- Literal `name="…"` and `comment="…"` on fields and typedefs. Typedefs
  supply defaults; an instance can override them. Packed fields keep the
  same names and comments when their array page is loaded. Quoted text
  accepts UTF-8 and the escapes `\\`, `\"`, `\n`, `\r`, and `\t`.
- Record or scalar `read="…"` text and read/comment callbacks with a pure formatter
  body: a literal string or bounded ASCII member return, or one `SPrintf` into a function-local
  `string` followed by returning that string. Supported formats are
  `%d`, `%i`, `%u`, `%x`, `%X`, `%f`, `%lf`, `%s` and `%%`.
  Arguments can traverse record members and named bit slices with dot
  notation. Integer arguments must fit 32 bits,
  unless the format uses `L` (`%Ld`, `%Lu`, `%Lx`, `%LX`) for 64 bits.
  Numeric minimum width is at most 64, optional `0` pads after the sign,
  and fixed float precision is at most 16 (default 6). Float formats
  require a float member; no implicit cross-type cast is performed.
  For `%s`, use a fixed 1–256-byte character
  array or an equality chain like `r.kind == 1 ? "known" : "other"`.
  Choices reuse decoded integers and are evaluated in source order.
  The generated JSON holds bounded text parts, not source code.
  Return-only `switch` callbacks support grouped case labels, integer/enum
  constants and optional default/trailing returns. Return-only `if` /
  `else if` chains use an integer member path with zero/nonzero tests or
  one comparison. At most 16 arms are imported. Missing return paths
  remain unavailable text and warn at analysis time; no value is guessed.
  Dynamic widths, integer precision, scientific/general float formats,
  string width and alignment flags remain unsupported.
  Scalar parameters accept ordinary by-value or reference declarations and
  use their decoded raw value. Integer formatter arguments additionally accept
  bounded checked arithmetic and short-circuit/conditional expressions over
  that one parameter. Direct finite float formatting is supported, not floating
  arithmetic or implicit conversions. Return-only switch/if callbacks also work
  with scalar and enum parameters. Raw scalar values are never overwritten:
  the JSON `scalar:true` recipe produces a separate `display_value`, while
  offsets, count bindings, page values and raw editing retain the original.
  Raw editing is an explicit FreeOrBit workflow, not a synthesized inverse
  formatter; imported `write` callbacks remain unsupported.
- Static format, 24-bit numeric color, style, open and hidden hints are
  preserved in the description as **not applied**. They do not affect
  FreeOrBit's appearance, visibility, extent or read/write behavior.
- Unconditional top-level `SetBackColor`, `SetForeColor` and `SetColor`
  calls accept standard color constants or literal BGR values. Source
  lines/calls are retained on the root layout as **not applied** provenance.
  The importer neither executes these calls nor changes the current theme.
  Dynamic arguments, shadowed color constants, calls in branches/records
  and excessive metadata fail import.
- `if` / `else if` / `else` and `switch` among top-level declarations
  and inside struct bodies (not unions).
  A selector must name a previously parsed integer or a named bit slice
  through a preceding record. Its position may
  depend on earlier arrays or branches. Conditions accept a zero/nonzero test,
  `!field`, or one comparison
  with an integer literal or earlier enum constant that fits the field.
  `switch` accepts the same constant operands and an optional default;
  arms require `break;`
  before the next label. Nested branches and count-driven arrays in selected
  arms work; branch-local names cannot be referenced after the branch.
  Top-level byte-order changes are allowed if all paths leave the same
  active order. Record declarations inherit the instance's byte order;
  endian changes and EOF loops inside records are rejected. Previously
  mapped local bit slices can select arms. Only unconditional members are
  visible through a record path.
- `while (!FEof())` with exactly one mapped declaration, optionally in
  braces. The importer groups the repeated declarations under indexed
  paths. Loops and unoptimized variable arrays are capped at 1,024 records;
  the record headers are parsed in order, but supported payload arrays
  remain on demand. A partial last record is not treated as a clean EOF.

Unsupported code fails with a line and column. This includes control flow
outside the supported subset, general functions, unsupported IO calls,
richer noninteger locals, general enum expressions,
mapped string types, macros and includes. Unsupported
callback bodies, inline attribute expressions, `write` callbacks, and
attributes such as `pos`, `size` and `edit` are rejected rather than
ignored. Supported record text on nested packed members and fixed-stride
paged items is retained through a data-only named-type wrapper. A `.bt` file is
never executed or auto-registered. Arrays of primitive bytes/characters are
numeric pages. The UTF-8 input
cap is 256 KiB; existing JSON, packed-type and page limits still apply.

For the branch example, open `conditional-data.txt` and load `conditional.bt`.
The ASCII version byte `2` selects two big-endian words and the one-byte
`flag` arm. The trailer appears at `0x6`. The `legacy` array and other switch
arms are not parsed or listed as available pages. Only the selected arm's
actual length advances the cursor; there is no padding to the largest arm.

`uniform-records.bt` demonstrates the outer-driven proof: its five-byte
header selects either a word row or a three-byte pixel row, with the same
column count for every row. The smoke script verifies both branches and
on-demand pixel text without reading pixel bodies during layout parsing.
The `bt-uniform-preview` desktop scenario opens its generated unapplied
JSON draft. The original TGA template can be passed separately as
`-UpstreamTgaTemplate` to `scripts/smoke-bt-import.ps1`; it is not bundled.
Acceptance covers true-color and indexed data with an image ID/color map.
Import preserves that source's declared row grouping and bit storage; it
does not correct format assumptions or become a built-in image parser.

`cursor-locals.bt` is a generic indirect-inspection example. For bytes
`08 02 10 11 12 00 00 00 34 12 EE`, it reads the remote little-endian
word 4660 at 8, restores the position to read count 2 at 1, declares three
lazy payload bytes at 2 and observes the final marker at 10. Its final
logical cursor is 5, independent of the full observed range 0..11. The
`bt-cursor-preview` desktop scenario uses the normal unapplied draft flow.
Integer locals are visible as zero-storage debugger observations; they never
become byte-edit authorities. Uniform proofs can evaluate metadata-derived
locals, but reject item-byte/cursor-dependent sizes and cursor statements.
Explicit `optimize=false` record walks support saved/restored cursors with
checked forward progress. This follows the documented
[local-variable and positioning model](https://www.sweetscape.com/010editor/manual/TemplateVariables.htm)
and [seek/skip semantics](https://www.sweetscape.com/support/kb/kb1014.html),
subject to FreeOrBit's explicit storage windows and execution budgets.

`computed-counts.bt` combines a big-endian header's width, nonnegative
signed height and three-bit channel count. Its little-endian pixels use
`(width * height * channels + 7) >> 3`; the remaining byte range combines
these same cached inputs with `FileSize()` and `sizeof`. The smoke checks
four pixel records, a four-byte remainder and a trailer at 21. A desktop
regression edits width from 3 to 2, verifies three pixels/seven remaining
bytes with stale pages removed, and restores everything with one Undo.

For a selector whose position is not fixed, open `dynamic-selector-data.txt`
and load `dynamic-selector.bt`. The first byte sets a 32-byte prefix, so the
selector is at `0x21`. Its decoded enum label is `Primary`, and the matching
arm leads to a payload count of 33 at
`0x23` and a trailer at `0x45`. The template reuses the decoded integers
without rereading them or scanning the paged array bodies.

Load `nested-count.bt` against the same data to parse two instances of one
reusable variable structure. The first is 33 bytes; the second is 34 bytes.
Their array pages keep distinct paths, and the trailer remains at `0x45`.

`records-to-end.bt` and `counted-records.bt` exercise the same record walk:
one ends at EOF, while the other uses a preceding count and reaches the
trailer at `0x6`. The smoke script creates their small binary inputs.

`glb-layout.bt` is an independently written layout example based on the
[glTF 2.0 container specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#glb-file-format-specification).
Open a local [Khronos Box.glb sample](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/Box/glTF-Binary)
and load the template to inspect the header and paged JSON/BIN chunk ranges.
It is not a format validator or GLB decoder. The repository's original
[`GLB.bt`](https://www.sweetscape.com/010editor/repository/files/GLB.bt)
can now be imported unchanged, including its header and chunk text.
Neither third-party file is bundled. Pass `-GlbBoxSample <local-path>` to
`scripts/smoke-bt-import.ps1` to verify the layout example, and add
`-UpstreamGlbTemplate <local-GLB.bt>` to also verify the original.

`sized-payload.bt` shows a payload whose length is the document size minus
the packed prefix and suffix. It also shows conditional header text. The
original [QOI.bt](https://www.sweetscape.com/010editor/repository/templates/file_info.php?file=QOI.bt&sort=&type=0)
uses both features and converts without modification. Pass
`-UpstreamQoiTemplate <local-QOI.bt>` to the smoke script to verify its
summary and offsets against a synthetic one-pixel QOI. This checks the
original template's structure, not pixel decoding.

`nested-members.bt` uses a count, signed mode and packed bit slice from
the same nested record. A variable prefix moves the record; the importer
uses its original byte order even after an endian switch. The fixture
checks exact layout and lazy payload paging. Member paths do not
index arrays.

`record-branches.bt` parses two consecutive records with different
sizes. A packed flag selects the first arm, which uses the preceding
header's count to declare a paged payload. The second record uses a
nested switch. Both publish their own summary and tail, and the
file trailer starts at `0x12`. Use `optimize=false` for arrays of
conditional records; no fixed stride is inferred.

`paged-display.bt` demonstrates record summaries and computed comments
on both an ordinary nested record and on-demand fixed-stride rows.
Paged text uses only that page's decoded values, including bounded ASCII
arrays, and does not trigger another source read. Invalid display values
produce page warnings without changing item sizes or leaf edit ranges.

`display-returns.bt` demonstrates grouped switch returns and signed
conditional comment text, including an unrecognized kind that retains
its complete four-byte record geometry but produces a display warning.
Assignments, IO calls, loops and nonliteral returns inside these control
bodies are not imported. Scalar counterparts share the same bounded renderer.

`scalar-display.bt` uses bytes
`02 00 00 00 00 00 00 00 01 00 00 00 3F FD FF FF FF 04 00 00 00 EE`.
Length 2 displays as `4 bytes`, divisor zero safely displays `0`, state 1
displays `ready`, and ratio 0.5 displays `0.50`. Two lazy signed rows at 13
retain raw -3/4 while displaying `-6 bytes`/`8 bytes`; marker 238 stays at 21.
Recipes are shared data, not host format branches. JSON clients can choose
between `value` and `display_value` without losing editable scalar metadata.
The paired [scalar-display JSON](scalar-display.json) was generated by the
release converter and can be loaded directly.

`member-text.bt` combines nested ASCII, signed integer, float and
unsigned bit-slice text. It uses one little-endian record and two
big-endian paged records, with default packing from the
[010 Editor bitfield rules](https://www.sweetscape.com/010editor/manual/Bitfields.htm).
Display paths use the same AST member resolver as layout operands.
Page text uses decoded values, and editable bit slices retain their
original storage ranges even when an enclosing record has custom text.

`mutable-locals.bt` uses bytes `02 10 11 00 EE`: a branch changes a local
width to two, the lazy payload occupies offsets 1..3, and reassignment plus
increment/compound subtraction computes a one-byte skip. The trailer is 238
at offset 4. Locals and assignments are not byte rows. Editing count to one
recomputes a one-byte payload and a zero skip; one Undo restores the original.
The paired [mutable-local JSON](mutable-locals.json) and
[cursor/local JSON](cursor-locals.json) were generated by the release converter
and validated independently against schema-v1; either can be loaded directly.

`ordered-loops.bt` uses `02 01 0A 02 14 15 EE 1E 1F 20`. Its `for` reads
two length-prefixed records, accumulating three payload bytes without loading
their arrays. The marker is 238 at offset 6. A computation-only `while` keeps
the cursor at 7, and the final array has three bytes. Editing count to one
retires the second iteration's pages and relocates the marker to offset 3.
The sample is external and uses the same JSON execution model as other formats.
The paired [ordered-loop JSON](ordered-loops.json) was generated with the release
converter and independently validated against schema-v1.

`controlled-loops.bt` uses `05 00 02 FF EE 0A 0B 0C 0D 0E 0F 10`.
The zero tag continues through the for-step; tag 255 stops without stepping.
A do-while increments a local twice, continuing once. The marker is 238 at 4,
and seven lazy payload bytes start at 5. Count two moves marker/payload to 3/4;
the desktop retires old pages and one Undo restores the original bytes.
Loop display names preserve source kind/line, and iteration rows show indices.
The paired [controlled-loop JSON](controlled-loops.json) is release-generated
and schema-validated; the ordered-loop JSON has also been refreshed with these
display labels, without changing IDs or geometry.

`short-circuit.bt` uses `00 05 0A 0B EE`. A zero divisor skips division,
selects `fallback` at 1, declares two lazy payload bytes at 2, and reads marker
238 at 4. Editing divisor to ten selects `accepted`, reduces the payload to
one byte and moves the marker to 3 (value 11). The desktop invalidates loaded
pages on edit; one Undo restores the original. The external
[pure script counterpart](../scripts/short-circuit.fobscript) demonstrates
typed conditional values without reading or editing a file.
The paired [guarded-expression JSON](short-circuit.json) was generated by the
release converter and independently validated against schema-v1.

Offline conversion writes JSON to stdout and reports errors on stderr:

```powershell
cargo run -p freeorbit-core --example import_bt_template -- examples/bt-import/packet.bt little
```

To measure conversion against your own template directory without executing
the templates or installing them, run:

```powershell
./scripts/probe-bt-corpus.ps1 -CorpusDirectory 'C:/path/to/bt-files' -Converter target/debug/examples/import_bt_template.exe
```

The probe reports the hash, schema validation status and first diagnostic
for each source. `converted` means the generated JSON conforms to schema-v1;
parsing a representative binary is a separate check.

The scope follows the declaration, byte-order and overlap behavior in the
[010 Editor variable guide](https://www.sweetscape.com/010editor/manual/TemplateVariables.htm),
[data-type reference](https://www.sweetscape.com/010editor/manual/DataTypes.htm),
and [struct/union reference](https://www.sweetscape.com/010editor/manual/Structs.htm).
The supported branch syntax follows the [control-statement reference](https://www.sweetscape.com/010editor/manual/ControlStatements.htm),
and the supported operator subset is tracked against the
[expression reference](https://www.sweetscape.com/010editor/manual/Expressions.htm).
The scalar/record read-parameter distinction is tracked against the
[custom-variable reference](https://www.sweetscape.com/010editor/manual/CustomVariables.htm);
general callback execution and custom write functions are not implemented.
This is a migration path to FreeOrBit JSON, not a `.bt` runtime.
