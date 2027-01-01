# Resolve a trailer after variable records

Open `data.txt` in FreeOrBit and load
[`layout-deferred-array.json`](../../../templates/layout-deferred-array.json)
in the Structure panel. This synthetic format is an external, opt-in template.
It does not install a format parser or a file-extension matcher.

The frame occupies bytes `[0, 7)`. Its packet contains two records, but the
first record determines how much text the second contains, so the array has
neither `span` nor `span_from`. The independent `Z` marker at offset `0x7`
is visible immediately; the packet's `!` trailer is not.

Choose **Resolve layout** in the array pager, or browse through the final
record. The index can pause or resume between work batches. Once the end is
verified, the array has size six and the trailer appears at offset `0x6`.
The two records are `A3` at `0x0` (two bytes) and `BCD0` at `0x2` (four bytes).
An end-only seek preserves an existing record page. The same workflow runs
in a JSON draft preview without installing the template or editing data.

Hosts can open the parser's declaration with `LayoutArrayView::open_declaration`,
seek to its `count` in bounded batches and record the result in a private
`TemplateExtents`. `continue_document_template` replays bounded metadata
parsing; it does not decode those records again. A failed, canceled or partial
index does not give the parser an end. The host must discard the extents when
the document binding changes. No serialized checkpoint or client-provided end
can stand in for a verified index.
