use freeorbit_core::*;
use std::sync::Mutex;

const SOURCE: &str = include_str!("../../../examples/bt-import/packet.bt");
const DATA: &[u8] = include_bytes!("../../../examples/bt-import/data.txt");
#[path = "bt_import/assignments.rs"]
mod assignments;
#[path = "bt_import/count_expressions.rs"]
mod count_expressions;
#[path = "bt_import/loop_control.rs"]
mod loop_control;
#[path = "bt_import/loops.rs"]
mod loops;
#[path = "bt_import/scalar_display.rs"]
mod scalar_display;
#[path = "bt_import/short_circuit.rs"]
mod short_circuit;
#[path = "bt_import/statements.rs"]
mod statements;

struct Trace<'a> {
    bytes: &'a [u8],
    len: u64,
    id: SourceId,
    reads: Mutex<Vec<(u64, usize)>>,
}
impl<'a> Trace<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            len: bytes.len() as u64,
            id: SourceId::new(),
            reads: Mutex::new(Vec::new()),
        }
    }
    fn reads(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut self.reads.lock().unwrap())
    }
}
impl ByteView for Trace<'_> {
    fn len(&self) -> u64 {
        self.len
    }
    fn revision(&self) -> u64 {
        0
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        0
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((offset, output.len()));
        let start = usize::try_from(offset).map_err(|_| DocumentError::OutOfBounds)?;
        let end = start
            .checked_add(output.len())
            .ok_or(DocumentError::OutOfBounds)?;
        let data = self
            .bytes
            .get(start..end)
            .ok_or(DocumentError::OutOfBounds)?;
        output.copy_from_slice(data);
        Ok(data.len())
    }
}

fn parse(
    view: &impl ByteView,
    source: &str,
    order: ByteOrder,
) -> (TemplateDocument, StructureAnalysis) {
    let definition = import_bt_template(source, "fixture", order).unwrap();
    let json = serde_json::to_string(&definition).unwrap();
    let compiled = load_template_json(&json).unwrap();
    let analysis = parse_document_with_template(view, &compiled, ParseLimits::default());
    (definition, analysis)
}

#[test]
fn mixed_endian_instances_share_layout_semantics_and_page_only_requested_rows() {
    let view = Trace::new(DATA);
    let (template, analysis) = parse(&view, SOURCE, ByteOrder::Big);
    assert!(template.matchers.is_empty());
    assert_eq!(analysis.status, FieldStatus::Complete);
    let fields = &analysis.fields[0].children;
    let header = &fields[0];
    let overlap = &header.children[0];
    assert_eq!(
        (header.offset, header.size, overlap.offset, overlap.size),
        (0, 3, 0, 2)
    );
    assert_eq!(overlap.children[0].value, "16961");
    assert_eq!(overlap.children[0].offset, overlap.children[1].offset);
    assert_eq!(header.children[1].offset, 2);
    assert_eq!((fields[2].offset, fields[2].size), (4, 96));
    assert_eq!((fields[3].offset, fields[3].value.as_str()), (100, "8511"));
    assert!(
        view.reads()
            .iter()
            .all(|(offset, _)| *offset < 4 || *offset >= 100)
    );
    let rows = &analysis.paged_arrays["layout.rows"];
    assert_eq!((rows.offset, rows.stride, rows.count), (4, 3, 32));
    let request = PackedArrayPageRequest {
        binding: rows.binding,
        layout: PackedArrayLayout {
            types: template.types,
            element: rows.element.clone(),
            offset: rows.offset,
            count: rows.count,
        },
        start: 31,
        page_size: 1,
    };
    let page = read_packed_array_field_page(&view, &request, "layout.rows", None).unwrap();
    assert_eq!(view.reads(), [(97, 3)]);
    let row = &page.fields[0];
    assert_eq!(
        (row.path.as_str(), row.offset, row.size),
        ("layout.rows[31]", 97, 3)
    );
    assert_eq!(row.children[0].children[0].value, "17220");
    assert_eq!(row.children[0].children[1].offset, 97);
    assert_eq!(row.children[1].offset, 99);
}

#[test]
fn multiple_runtime_arrays_reuse_the_count_and_stop_on_bad_extents() {
    let source = "short n; ushort a[n]; uchar middle; uchar b[n]; ushort trailer;";
    let view = Trace::new(&[1, 0, 2, 3, 4, 5, 6, 7]);
    let (_, analysis) = parse(&view, source, ByteOrder::Little);
    let fields = &analysis.fields[0].children;
    assert_eq!(
        fields
            .iter()
            .map(|f| (f.offset, f.size))
            .collect::<Vec<_>>(),
        [(0, 2), (2, 2), (4, 1), (5, 1), (6, 2)]
    );
    assert_eq!(view.reads(), [(0, 2), (4, 1), (6, 2)]);
    assert_eq!(analysis.paged_arrays.len(), 2);
    for (bytes, status) in [
        (&[0xff, 0xff, 0, 0][..], FieldStatus::Invalid),
        (&[1, 0, 0][..], FieldStatus::Truncated),
    ] {
        let view = Trace::new(bytes);
        let (_, parsed) = parse(&view, source, ByteOrder::Little);
        assert_eq!(parsed.status, status);
        assert_eq!(parsed.fields[0].children.len(), 2);
        assert!(parsed.paged_arrays.is_empty());
        assert_eq!(view.reads(), [(0, 2)]);
    }
    let view = Trace::new(&[0]);
    let (_, zero) = parse(&view, "uchar n; ushort words[n];", ByteOrder::Little);
    assert_eq!(zero.status, FieldStatus::Complete);
    assert_eq!(zero.paged_arrays["layout.words"].byte_len, 0);
}

#[test]
fn numeric_literals_large_root_arrays_and_initial_order_remain_exact() {
    let view = Trace::new(&[]);
    let mut view = Trace {
        len: 1_000_017,
        ..view
    };
    let source = "uchar huge[1000000], octal[010], binary[0b11], hex[6h];";
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].size, 1_000_017);
    assert_eq!(parsed.paged_arrays["layout.hex"].offset, 1_000_011);
    assert!(view.reads().is_empty());
    view.bytes = &[0x12, 0x34, 0x56, 0x78];
    view.len = 4;
    let (_, parsed) = parse(
        &view,
        "\u{feff}/* 中文 */\r\nWORD w;\nLittleEndian(); SHORT s;",
        ByteOrder::Big,
    );
    let fields = &parsed.fields[0].children;
    assert_eq!(fields[0].value, "4660");
    assert_eq!(fields[1].value, "30806");
}

#[test]
fn tag_alias_nested_anonymous_and_typedef_array_use_packed_extents() {
    let source = "typedef unsigned short W; typedef uchar Pair[2]; struct Header { W a; union { Pair raw; W value; } both; }; struct Header h;";
    let view = Trace::new(&[1, 2, 3, 4]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    let h = &parsed.fields[0].children[0];
    assert_eq!(h.size, 4);
    let u = &h.children[1];
    assert_eq!((u.offset, u.size), (2, 2));
    assert_eq!(u.children[0].offset, u.children[1].offset);
}

#[test]
fn integer_enums_preserve_labels_endian_constants_and_lazy_pages() {
    let source = r#"
        typedef short Storage;
        typedef enum <Storage> {
            Fault = -2, Waiting, Ready = 0x10, ReadyAgain = Ready, Next
        } State;
        enum <ubyte> Kind { Empty, Full = 2, Final, };
        struct Packet { Kind kind; State state; };

        BigEndian();
        Packet packet;
        State status;
        switch (status) {
            case Fault: enum Kind kinds[2]; break;
            default: uchar skipped;
        }
        LittleEndian();
        State tail;
        if (tail == Next) uchar marker;
    "#;
    let view = Trace::new(&[2, 0, 0x10, 0xff, 0xfe, 0, 3, 0x11, 0, 0xA5]);
    let (definition, result) = parse(&view, source, ByteOrder::Little);
    assert_eq!(result.status, FieldStatus::Complete);
    let fields = &result.fields[0].children;
    assert!(fields[0].children[0].r#type.ends_with(".Full)"));
    assert!(fields[0].children[1].r#type.ends_with(".Ready)"));
    assert_eq!(fields[0].children[1].value, "16");
    assert_eq!(fields[1].value, "-2");
    assert!(fields[1].r#type.ends_with(".Fault)"));
    assert_eq!(fields[2].children[0].name, "case Fault");
    assert_eq!((fields[3].offset, fields[3].value.as_str()), (7, "17"));
    assert!(fields[3].r#type.ends_with(".Next)"));
    assert_eq!(fields[4].children[0].children[0].offset, 9);
    assert_eq!(view.reads(), [(0, 1), (1, 2), (3, 2), (7, 2), (9, 1)]);
    let path = "layout.bt-switch-0.case_0.kinds";
    let array = &result.paged_arrays[path];
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: array.binding,
            layout: PackedArrayLayout {
                types: definition.types,
                element: array.element.clone(),
                offset: array.offset,
                count: array.count,
            },
            start: 1,
            page_size: 1,
        },
        path,
        None,
    )
    .unwrap();
    assert!(page.fields[0].value.ends_with(".Final)"));
    assert_eq!(page.fields[0].dtype, Some(ScalarType::U8));
    assert_eq!(view.reads(), [(6, 1)]);
}

#[test]
fn enum_subset_rejects_ambiguous_invalid_or_executable_syntax() {
    for (source, expected) in [
        ("enum <float> Bad { A }; Bad value;", "integer type"),
        (
            "enum <ubyte> Bad { A = 255, B }; Bad value;",
            "storage range",
        ),
        ("enum <ubyte> Bad { A = -1 }; Bad value;", "storage range"),
        (
            "enum Bad { A = Later, Later }; Bad value;",
            "earlier enum constant",
        ),
        ("enum Bad { A, A }; Bad value;", "duplicate enum constant"),
        ("enum Bad { A = 1 + 2 }; Bad value;", "expected `}`"),
        ("enum Bad { A }; struct Bad value;", "same keyword"),
        (
            "enum Bad { A }; uchar A;",
            "conflicts with an enum constant",
        ),
        (
            "enum E { A }; E tag; if (tag) { uchar A[1]; if (tag == A) uchar value; }",
            "shadowing an enum constant",
        ),
        (
            "enum E { A }; E tag; switch (tag) { case A: break; case 0: break; }",
            "duplicate switch case",
        ),
    ] {
        let message = import_bt_template(source, "bad", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn literal_presentation_preserves_ids_extents_and_paged_members() {
    let source = r#"
        typedef ushort Word <name="默认字", comment="line one\nline two", format=hex>;
        typedef struct {
            Word word <name="字, > \"A\"", fgcolor=0x123456>;
            uchar flag;
        } Row <name="Default row", style=sHeading1>;
        Row header <name="Packet header", open=false>;
        Row rows[1] <comment="Lazy rows">;
        uchar tail <name="Tail">, last <name="Last">;
    "#;
    let view = Trace::new(&[0x34, 0x12, 1, 0x78, 0x56, 2, 3, 4]);
    let (template, result) = parse(&view, source, ByteOrder::Little);
    assert_eq!(result.status, FieldStatus::Complete);
    let fields = &result.fields[0].children;
    assert_eq!(
        (fields[0].name.as_str(), fields[0].path.as_str()),
        ("Packet header", "layout.header")
    );
    assert_eq!(fields[0].size, 3);
    assert!(
        fields[0]
            .description
            .as_deref()
            .unwrap()
            .contains("open=false, style=sHeading1")
    );
    let word = &fields[0].children[0];
    assert_eq!(
        (word.name.as_str(), word.path.as_str(), word.value.as_str()),
        ("字, > \"A\"", "layout.header.word", "4660")
    );
    let description = word.description.as_deref().unwrap();
    assert!(description.starts_with("line one\nline two"));
    assert!(description.contains("display hints (not applied): fgcolor=0x123456, format=hex"));
    assert_eq!(fields[1].name, "Default row");
    assert!(
        fields[1]
            .description
            .as_deref()
            .unwrap()
            .starts_with("Lazy rows")
    );
    assert_eq!(
        (fields[2].name.as_str(), fields[3].name.as_str()),
        ("Tail", "Last")
    );
    assert_eq!(view.reads(), [(0, 2), (2, 1), (6, 1), (7, 1)]);

    let array = &result.paged_arrays["layout.rows"];
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: array.binding,
            layout: PackedArrayLayout {
                types: template.types,
                element: array.element.clone(),
                offset: array.offset,
                count: array.count,
            },
            start: 0,
            page_size: 1,
        },
        "layout.rows",
        None,
    )
    .unwrap();
    let paged_word = &page.fields[0].children[0];
    assert_eq!(paged_word.name, word.name);
    assert_eq!(paged_word.path, "layout.rows[0].word[0]");
    assert!(description.starts_with(paged_word.description.as_deref().unwrap()));
    assert_eq!(paged_word.dtype, Some(ScalarType::U16le));
    assert_eq!(view.reads(), [(3, 3)]);
}

#[test]
fn unsafe_attributes_report_the_earlier_attribute_not_later_callback_tokens() {
    for (attribute, reason) in [
        ("read=(Reader)", "requires a quoted literal"),
        ("write=Writer", "custom read/write callbacks"),
        ("name=Reader", "requires a quoted literal"),
        ("comment=(reader & 1)", "requires a quoted literal"),
        ("bgcolor=Reader", "requires a supported literal"),
        ("size=4", "changes layout"),
        ("edit=color", "changes layout"),
        ("pos=4", "changes layout"),
        ("optimize=false", "changes layout"),
        ("future=42", "unknown template attribute"),
        (
            r#"name="first", name="second""#,
            "duplicate template attribute",
        ),
        (r#"name="line\nbreak""#, "one non-empty line"),
    ] {
        let source = format!(
            "uchar stable;\nuchar field <{attribute}>;\nstring Reader(uchar &v) {{ return \"%d\"; }}"
        );
        let error = import_bt_template(&source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 2, column ") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn padded_unsigned_bitfields_keep_exact_layout_in_records_and_pages() {
    let source = r#"
        enum <uchar> Mode { Off, On, Busy = 5 };
        typedef struct {
            uchar lead;
            Mode mode:3 <name="Mode">;
            uchar :2;
            uchar marker:3;
            ushort low:10, more:7;
            uchar tail;
        } R;
        LittleEndian(); R header;
        BigEndian(); R entries[2];
    "#;
    let data = [
        9, 0xd1, 0x55, 1, 0x55, 0, 0xaa, 9, 0xa3, 0x55, 0x40, 0xaa, 0, 0xcc, 0, 0, 0, 0, 0, 0, 0,
    ];
    let view = Trace::new(&data);
    let (template, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    let header = &parsed.fields[0].children[0];
    assert_eq!(header.size, 7);
    assert_eq!(header.children[1].children[0].value, "1");
    assert!(header.children[1].children[0].r#type.ends_with("(On)"));
    assert_eq!(header.children[1].children[1].value, "6");
    assert_eq!(header.children[2].children[0].value, "341");
    assert_eq!(header.children[3].children[0].value, "85");
    assert_eq!(header.children[4].offset, 6);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 2), (4, 2), (6, 1)]);
    let descriptor = &parsed.paged_arrays["layout.entries"];
    assert_eq!(
        (descriptor.offset, descriptor.stride, descriptor.count),
        (7, 7, 2)
    );
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: descriptor.binding,
            layout: PackedArrayLayout {
                types: template.types,
                element: descriptor.element.clone(),
                offset: descriptor.offset,
                count: descriptor.count,
            },
            start: 0,
            page_size: 1,
        },
        "layout.entries",
        None,
    )
    .unwrap();
    assert_eq!(view.reads(), [(7, 7)]);
    let row = &page.fields[0];
    let bits = &row.children[1].children;
    assert!(bits[0].r#type.ends_with("(Busy)"));
    assert_eq!(bits[1].value, "3");
    let range = bits[0].bit_slice.unwrap();
    assert_eq!((bits[0].offset, range.lsb, range.width), (8, 5, 3));
    assert_eq!(encode_bit_slice_value(range, &[0xa3], "1").unwrap(), [0x23]);
    assert_eq!(row.children[2].children[0].value, "341");
    assert_eq!(row.children[3].children[0].value, "85");
}

#[test]
fn padded_bitfields_reserve_anonymous_units_and_reject_ambiguous_storage() {
    let view = Trace::new(&[0xaa, 0x05, 0x91, 0, 9]);
    let (_, parsed) = parse(
        &view,
        "uchar :8; uchar a:2; ushort b:1; uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(parsed.status, FieldStatus::Complete);
    let fields = &parsed.fields[0].children;
    assert_eq!(
        fields
            .iter()
            .map(|field| (field.offset, field.size))
            .collect::<Vec<_>>(),
        [(0, 1), (1, 1), (2, 2), (4, 1)]
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 2), (4, 1)]);
    for (source, reason) in [
        ("uchar b:9;", "exceeds its storage unit"),
        ("uchar b:0;", "width must be"),
        ("uchar b:1; uchar b:2;", "duplicate"),
        ("union U { uchar b:1; }; U u;", "union bitfields"),
        ("BitfieldDisablePadding(); uchar b:1;", "unpadded bitfields"),
        ("BitfieldLeftToRight(); uchar b:1;", "direction overrides"),
        (
            "uchar a:1; BigEndian(); uchar b:1;",
            "between adjacent bitfield",
        ),
        (
            "uchar flag; if(flag) uchar b:1;",
            "wrap conditional bitfields",
        ),
        ("uchar b:1; uchar body[b];", "previous 8/16/32-bit integer"),
    ] {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn unsupported_syntax_has_source_location_and_never_yields_partial_template() {
    for (suffix, error) in [
        ("#include \"never-open.bt\"", "includes"),
        (
            "uint after <read=Reader>;",
            "display callback `Reader` is not defined",
        ),
        ("char flags:3;", "bitfield"),
        ("uint after = 3;", "initializers"),
        ("int Func() {}", "functions"),
        ("FOpen(1);", "FOpen"),
        ("uchar after[2][3];", "multidimensional"),
        ("int floatCount; uchar bytes[missing];", "previous"),
        ("union Cell { uchar n; uchar payload[n]; } row;", "constant"),
        (
            "struct Node { struct Node recursive; } root;",
            "defined before use",
        ),
        ("uint before; /* 中文", "unterminated"),
    ] {
        let message = import_bt_template(
            &format!("uint valid;\r\n{suffix}"),
            "invalid",
            ByteOrder::Little,
        )
        .unwrap_err()
        .to_string();
        assert!(
            message.contains("line 2, column ") && message.contains(error),
            "{message}"
        );
    }
    assert!(matches!(
        import_bt_template(
            &" ".repeat(MAX_BT_SOURCE_BYTES + 1),
            "huge",
            ByteOrder::Little
        ),
        Err(BtImportError::SourceLimit { .. })
    ));
}

#[test]
fn pure_callbacks_translate_to_bounded_record_text_without_rereading_integers() {
    let source = r#"
        typedef struct {
            ushort n;
            char code[4];
            char bytes[n];
        } Frame <read=Label, comment=Note>;
        string Label(Frame &record) {
            local string result;
            SPrintf(result, "%s/%u%%", record.code, record.n);
            return result;
        }
        string Note(Frame &record) { return "Read-only summary"; }
        while (!FEof()) Frame frame;
    "#;
    let view = Trace::new(&[2, 0, b'A', b'B', 0, b'Z', b'x', b'y']);
    let (document, analysis) = parse(&view, source, ByteOrder::Little);
    assert_eq!(analysis.status, FieldStatus::Complete);
    let frame = &analysis.fields[0].children[0].children[0];
    assert_eq!(
        (frame.path.as_str(), frame.value.as_str()),
        ("layout.frame[0]", "AB/2%")
    );
    assert_eq!(frame.description.as_deref(), Some("Read-only summary"));
    assert_eq!(frame.size, 8);
    assert_eq!(analysis.paged_arrays["layout.frame[0].bytes"].offset, 6);
    assert_eq!(view.reads(), [(0, 2), (2, 4)]);
    let json = serde_json::to_string(&document).unwrap();
    assert!(json.contains("\"kind\":\"ascii\""));
    assert!(!json.contains("SPrintf"));
    assert!(!json.contains("Label"));
}

#[test]
fn formatter_grammar_rejects_side_effects_other_calls_and_unsafe_member_formats() {
    for (body, reason) in [
        (
            r#"uint s; SPrintf(s, "%d", v.count); return s;"#,
            "must be a local string",
        ),
        (r#"local string s; FSeek(0); return s;"#, "single SPrintf"),
        (
            r#"local string s; SPrintf(s, "%n", v.count); return s;"#,
            "unsupported callback format",
        ),
        (
            r#"local string s; SPrintf(s, "%d", v.count++); return s;"#,
            "expected `)`",
        ),
        (
            r#"local string s; SPrintf(s, "%s", v.bytes); return s;"#,
            "fixed 1..256-byte",
        ),
        (
            r#"local string s; SPrintf(s, "%d", v.missing); return s;"#,
            "direct record member",
        ),
        (r#"return Other(v);"#, "requires a quoted literal"),
        (r#"return "ok"; FSeek(0);"#, "expected `}`"),
        (
            r#"string s; SPrintf(s, "%s", v.count == 1 ? "on" : Other(v)); return s;"#,
            "expected `v`",
        ),
        (
            r#"string s; SPrintf(s, "%d", v.count == 1 ? "on" : "off"); return s;"#,
            "display choices require %s",
        ),
        (
            r#"string s; SPrintf(s, "%s", v.count == 1 ? "on" : v.count == 1 ? "off" : "?"); return s;"#,
            "duplicate display choice case",
        ),
        (
            r#"string s; SPrintf(s, "%s", v.count == -1 ? "on" : "off"); return s;"#,
            "outside the member type range",
        ),
    ] {
        let source = format!(
            "typedef struct {{ uchar count; uchar bytes[count]; }} R <read=Show>; string Show(R &v) {{ {body} }} R value;"
        );
        let error = import_bt_template(&source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
    let wrong_type = r#"
        struct Other { uchar n; };
        struct Record { uchar n; };
        string Show(Other &v) { return "Wrong record"; }
        Record value <read=Show>;
    "#;
    let error = import_bt_template(wrong_type, "invalid", ByteOrder::Little)
        .unwrap_err()
        .to_string();
    assert!(error.contains("expects a different record type"), "{error}");
}

#[test]
fn view_sized_payload_keeps_exact_geometry_and_bounded_display_text() {
    let source = include_str!("../../../examples/bt-import/sized-payload.bt");
    for (tag, mode, expected) in [
        (4660_u16, 255, "unset"),
        (4660, 1, "recognized"),
        (0, 7, "other"),
    ] {
        let [high, low] = tag.to_be_bytes();
        let bytes = [high, low, mode, b'X', b'Y', 0xAB, 0xCD];
        let view = Trace::new(&bytes);
        let (document, analysis) = parse(&view, source, ByteOrder::Little);
        assert_eq!(
            analysis.status,
            FieldStatus::Complete,
            "{:?}",
            analysis.diagnostics
        );
        let fields = &analysis.fields[0].children;
        assert_eq!(fields[0].value, format!("{tag}: {expected}"));
        assert_eq!((fields[2].offset, fields[2].value.as_str()), (5, "43981"));
        let payload = &analysis.paged_arrays["layout.payload"];
        assert_eq!((payload.offset, payload.count, payload.byte_len), (3, 2, 2));
        assert!(fields[1].children.is_empty());
        assert_eq!(view.reads(), [(0, 2), (2, 1), (5, 2)]);
        let json = serde_json::to_string(&document).unwrap();
        assert!(json.contains("\"view_length\":true"));
        assert!(!json.contains("SPrintf"));
    }
    let (_, zero) = parse(&Trace::new(&[0, 0, 1, 0, 0]), source, ByteOrder::Big);
    assert_eq!(zero.status, FieldStatus::Complete);
    assert_eq!(zero.fields[0].children[2].offset, 3);
    let (_, short) = parse(&Trace::new(&[0, 0, 1, 0]), source, ByteOrder::Big);
    assert_eq!(short.status, FieldStatus::Invalid);
    assert!(short.paged_arrays.is_empty());
    assert_eq!(short.fields[0].children.len(), 2);
}

#[test]
fn size_arithmetic_reuses_packed_types_and_never_materializes_large_arrays() {
    let source = r#"
        typedef union { ushort words[2]; uint other; } U;
        typedef struct { U u; uchar a:3; uchar b:5; uchar trailing[1+2]; } R;
        uchar payload[(FileSize() - sizeof(R)) / sizeof(uchar)];
        uchar footer[sizeof(R)];
    "#;
    let length = (1_u64 << 53) + 11;
    let mut view = Trace::new(&[]);
    view.len = length;
    let (_, analysis) = parse(&view, source, ByteOrder::Little);
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let payload = &analysis.paged_arrays["layout.payload"];
    let footer = &analysis.paged_arrays["layout.footer"];
    assert_eq!(
        (payload.count, footer.offset, footer.count),
        (length - 8, length - 8, 8)
    );
    assert!(view.reads().is_empty());
}

#[test]
fn size_arithmetic_rejects_unsafe_and_nonconstant_operands() {
    for (source, reason) in [
        ("uchar data[FileSize() - ReadUByte()];", "arbitrary calls"),
        ("typedef uchar A[FileSize()]; A x;", "constant count"),
        (
            "union U { uchar a[FileSize()]; }; U x;",
            "constant array counts",
        ),
        (
            "typedef struct { uchar n; uchar a[n]; } V; uchar data[sizeof(V)];",
            "fixed-size type",
        ),
        (
            "uchar data[sizeof(NotDefined)];",
            "previously defined fixed-size type",
        ),
        ("uchar data[1 - 2];", "underflow"),
        ("uchar data[1 2];", "integer expression"),
    ] {
        let err = import_bt_template(source, "invalid", ByteOrder::Little).unwrap_err();
        assert!(err.to_string().contains(reason), "{err}");
    }
}

#[test]
fn nested_member_operands_follow_dynamic_offsets_original_endianness_and_bit_slices() {
    let bytes = [
        2, b'a', b'b', 0, 2, 0xff, 0xfe, 0x80, b'X', b'Y', 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    ];
    let view = Trace::new(&bytes);
    let (document, analysis) = parse(
        &view,
        include_str!("../../../examples/bt-import/nested-members.bt"),
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let fields = &analysis.fields[0].children;
    let arrays = &analysis.paged_arrays;
    assert_eq!((fields[0].size, fields[0].children[2].offset), (8, 3));
    assert_eq!(
        (arrays["layout.body"].offset, arrays["layout.body"].count),
        (8, 2)
    );
    assert_eq!(fields[2].children[0].children[0].value, "17475");
    assert_eq!(fields[3].children[0].children[0].value, "17989");
    assert_eq!((fields[4].offset, fields[4].value.as_str()), (14, "18503"));
    assert_eq!(
        view.reads(),
        [(0, 1), (3, 2), (5, 2), (7, 1), (10, 2), (12, 2), (14, 2)]
    );
    let json = serde_json::to_value(document).unwrap();
    let kind = &json["fields"][0]["kind"]["fields"][1]["kind"];
    assert_eq!(kind["count_from"]["field"], "header");
    assert_eq!(
        kind["count_from"]["members"],
        serde_json::json!(["core", "count"])
    );
    assert_eq!(kind["count_from"]["dtype"], "u16be");
}

#[test]
fn invalid_bt_member_paths_do_not_guess_a_layout() {
    for (source, reason) in [
        ("uchar body[missing.count];", "previous 8/16/32-bit"),
        (
            "uchar head; if(head.count) uchar body;",
            "requires a record",
        ),
        (
            "struct H { uchar data[2]; }; H head; uchar a[head.data];",
            "array member",
        ),
        (
            "struct H { uchar n; }; H head; switch(head.missing) { default: uchar a; break; }",
            "unknown record member",
        ),
        (
            "struct H { uchar n; }; H head; uchar a[head.n.value];",
            "requires a record",
        ),
        (
            "struct H { uchar n; }; H head; if (head.n) { uchar head; uchar a[head.n]; }",
            "requires a record",
        ),
    ] {
        let err = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("line 1, column") && err.contains(reason),
            "{err}"
        );
    }
}

#[test]
fn json_nested_sources_are_exact_ids_and_respect_incomplete_and_shadowing_records() {
    use serde_json::json;
    let source = json!({
        "schema_version":1,"id":"member-ids","name":"Member IDs",
        "fields":[
            {"id":"head","name":"head","at":0,"kind":{"type":"struct","fields":[
                {"id":"n.value","name":"nested count","at":0,"kind":{"type":"scalar","dtype":"u8"}}
            ]}},
            {"id":"head.n.value","name":"flat count","at":1,"kind":{"type":"scalar","dtype":"u8"}},
            {"id":"nested","name":"nested","at":2,"kind":{"type":"paged_array","element":"u8",
                "count":10,"count_from":{"field":"head","members":["n.value"],"at":0,"dtype":"u8"}}},
            {"id":"flat","name":"flat","at":2,"kind":{"type":"paged_array","element":"u8",
                "count":10,"count_from":{"field":"head.n.value","at":0,"dtype":"u8"}}}
        ]
    });
    let bytes = [2, 3, 4, 5, 6];
    let view = Trace::new(&bytes);
    let run = |value: &serde_json::Value| {
        parse_document_with_template(
            &view,
            &load_template_json(&value.to_string()).unwrap(),
            ParseLimits::default(),
        )
    };
    let analysis = run(&source);
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.paged_arrays["nested"].count, 2);
    assert_eq!(analysis.paged_arrays["flat"].count, 3);
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);

    // A nearer skipped root must not fall through to the complete outer root.
    let mut skipped = source.clone();
    let mut inner_head = skipped["fields"][0].clone();
    inner_head["when"] = json!({"at":0,"dtype":"u8","equals":0});
    skipped["fields"][2] = json!({"id":"inner","name":"inner","at":0,"kind":{
        "type":"struct","fields":[inner_head, source["fields"][2].clone()]
    }});
    let analysis = run(&skipped);
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(!analysis.paged_arrays.contains_key("inner.nested"));
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("`head` → `n.value`"))
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (0, 1)]);

    // An otherwise decoded child of an incomplete record isn't a value source.
    let mut partial = source.clone();
    partial["fields"][0]["kind"]["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"bad","name":"bad","at":4,"kind":{"type":"scalar","dtype":"u16le"}}));
    let analysis = run(&partial);
    assert!(!analysis.paged_arrays.contains_key("nested"));
    assert_eq!(analysis.paged_arrays["flat"].count, 3);

    let mut no_root = source;
    no_root["fields"][2]["kind"]["count_from"]
        .as_object_mut()
        .unwrap()
        .remove("field");
    assert!(
        load_template_json(&no_root.to_string())
            .unwrap_err()
            .to_string()
            .contains("requires a root field")
    );
}

#[test]
fn json_view_length_and_choices_enforce_their_own_constraints() {
    use serde_json::json;
    let template = import_bt_template(
        include_str!("../../../examples/bt-import/sized-payload.bt"),
        "sized",
        ByteOrder::Little,
    )
    .unwrap();
    let json = serde_json::to_value(template).unwrap();
    for (key, value) in [
        ("field", json!("prefix")),
        ("at", json!(1)),
        ("base", json!("document")),
        ("dtype", json!("u8")),
    ] {
        let mut invalid = json.clone();
        invalid["fields"][0]["kind"]["fields"][1]["kind"]["count_from"][key] = value;
        let error = load_template_json(&invalid.to_string()).unwrap_err();
        assert!(
            error.to_string().contains("view_length requires"),
            "{error}"
        );
    }
    for (cases, reason) in [
        (json!([]), "1..16 cases"),
        (
            json!([{"field":"missing","equals":1,"text":"bad"}]),
            "unknown direct member",
        ),
        (
            json!([{"field":"tag","equals":1,"text":"a"},{"field":"tag","equals":1,"text":"b"}]),
            "duplicate presentation choice",
        ),
        (
            json!([{"field":"tag","equals":1,"text":"λ".repeat(512)}]),
            "exceeds 1024 output bytes",
        ),
    ] {
        let mut invalid = json.clone();
        let parts = invalid["fields"][0]["kind"]["fields"][0]["presentation"]["value"]
            .as_array_mut()
            .unwrap();
        parts
            .iter_mut()
            .find(|part| part["kind"] == "choice")
            .unwrap()["cases"] = cases;
        let error = load_template_json(&invalid.to_string()).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn portable_text_fallback_keeps_layout_when_a_value_is_outside_its_display_range() {
    let source = r#"{
        "schema_version":1,"id":"text","name":"Text",
        "fields":[{"id":"r","name":"R","at":0,
            "presentation":{"value":[{"kind":"signed_decimal","field":"n"}]},
            "kind":{"type":"sequence","fields":[
                {"id":"n","name":"Number","at":0,"kind":{"type":"scalar","dtype":"u64le"}}
            ]}
        }]
    }"#;
    let view = Trace::new(&[255; 8]);
    let template = load_template_json(source).unwrap();
    let parsed = parse_document_with_template(&view, &template, ParseLimits::default());
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].size, 8);
    assert!(parsed.fields[0].value.is_empty());
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(
                |diagnostic| diagnostic.severity == DiagnosticSeverity::Warning
                    && diagnostic.message.contains("value text is unavailable")
            )
    );
    assert_eq!(view.reads(), [(0, 8)]);
    assert!(
        load_template_json(&source.replace("\"field\":\"n\"", "\"field\":\"other.n\"")).is_err()
    );
}

#[test]
fn variable_structs_share_definitions_and_use_their_actual_nested_extents() {
    let source = r#"
        typedef struct {
            ushort length;
            uchar body[length] <name="Payload">;
            uchar marker;
        } Unit <comment="Variable-length unit">;
        struct Envelope { uchar prefix; Unit first; };
        LittleEndian(); Envelope outer;
        BigEndian(); Unit second;
        uchar end;
    "#;
    let view = Trace::new(&[0xa0, 2, 0, 0x11, 0x22, 0xb0, 0, 1, 0x33, 0xc0, 0xd0]);
    let (template, result) = parse(&view, source, ByteOrder::Little);
    assert_eq!(result.status, FieldStatus::Complete);
    assert_eq!(template.definitions.len(), 3); // Envelope LE, Unit LE, Unit BE.
    let fields = &result.fields[0].children;
    let first = &fields[0].children[1];
    assert_eq!((first.offset, first.size), (1, 5));
    assert_eq!((fields[1].offset, fields[1].size), (6, 4));
    assert_eq!((fields[2].offset, fields[2].value.as_str()), (10, "208"));
    assert_eq!(first.children[1].name, "Payload");
    assert_eq!(first.description.as_deref(), Some("Variable-length unit"));
    for (path, offset, count) in [
        ("layout.outer.first.body", 3, 2),
        ("layout.second.body", 8, 1),
    ] {
        let page = &result.paged_arrays[path];
        assert_eq!((page.offset, page.count), (offset, count));
    }
    assert_eq!(
        view.reads(),
        [(0, 1), (1, 2), (5, 1), (6, 2), (9, 1), (10, 1)]
    );

    let view = Trace::new(&[0xa0, 0xff, 0x7f, 0x11]);
    let (_, result) = parse(&view, source, ByteOrder::Little);
    assert_eq!(result.status, FieldStatus::Truncated);
    assert_eq!(result.fields[0].children.len(), 1);
    assert!(result.paged_arrays.is_empty());
    assert_eq!(view.reads(), [(0, 1), (1, 2)]);
}

#[test]
fn variable_structs_do_not_guess_counts_or_strides() {
    for (source, reason) in [
        ("struct R { uchar data[n]; uchar n; }; R item;", "previous"),
        (
            "struct R { uchar n; uchar data[n]; }; R items[2];",
            "arrays of variable-size records",
        ),
        (
            "struct R { uchar n; uchar data[n]; }; typedef R Pair[2]; Pair item;",
            "arrays of variable-size records",
        ),
        (
            "struct R { uchar n; uchar data[n]; }; union U { R record; }; U item;",
            "variable-size union",
        ),
    ] {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn record_control_flow_uses_actual_extents_captured_counts_and_local_bits() {
    let bytes = [
        3, 3, 0x80, b'X', b'Y', b'Z', 0x12, 0x34, 0x56, 0x78, 7, 0, 1, 2, 3, 4, 0x9a, 0xbc, 0xde,
        0xf0,
    ];
    let view = Trace::new(&bytes);
    let (definition, parsed) = parse(
        &view,
        include_str!("../../../examples/bt-import/record-branches.bt"),
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(definition.definitions.len(), 1);
    let fields = &parsed.fields[0].children;
    let records = &fields[1].children;
    assert_eq!(
        (
            records[0].offset,
            records[0].size,
            records[0].value.as_str()
        ),
        (1, 9, "3/22136")
    );
    assert_eq!(
        (
            records[1].offset,
            records[1].size,
            records[1].value.as_str()
        ),
        (10, 8, "7/39612")
    );
    let payload = parsed
        .paged_arrays
        .iter()
        .find(|(path, _)| path.ends_with(".then.body"))
        .unwrap()
        .1;
    assert_eq!((payload.offset, payload.count), (3, 3));
    assert_eq!((fields[2].offset, fields[2].value.as_str()), (18, "57072"));
    assert_eq!(
        view.reads(),
        [
            (0, 1),
            (1, 1),
            (2, 1),
            (6, 2),
            (8, 2),
            (10, 1),
            (11, 1),
            (12, 4),
            (16, 2),
            (18, 2)
        ]
    );

    let partial = Trace::new(&bytes[..14]);
    let (_, parsed) = parse(
        &partial,
        include_str!("../../../examples/bt-import/record-branches.bt"),
        ByteOrder::Little,
    );
    assert_eq!(parsed.status, FieldStatus::Truncated);
    assert_eq!(parsed.fields[0].children.len(), 2); // Trailer never guessed.
}

#[test]
fn record_specializations_reuse_compatible_bindings_but_not_shadowed_types() {
    let source = r#"
        struct R { if (n != 0) uchar payload[n]; uchar tail; };
        uchar mode;
        if (mode) { uchar n; R first; R second; }
        else { ushort n; R third; }
        uchar end;
    "#;
    let short = Trace::new(&[1, 1, b'A', 9, b'B', 8, 7]);
    let (doc, parsed) = parse(&short, source, ByteOrder::Little);
    assert_eq!(doc.definitions.len(), 2);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.paged_arrays.len(), 2);
    assert_eq!(parsed.fields[0].children[2].offset, 6);
    assert_eq!(short.reads(), [(0, 1), (1, 1), (3, 1), (5, 1), (6, 1)]);
    let wide = Trace::new(&[0, 2, 0, b'A', b'B', 8, 7]);
    let (_, parsed) = parse(&wide, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.paged_arrays.values().next().unwrap().count, 2);
    assert_eq!(parsed.fields[0].children[2].offset, 6);
    assert_eq!(wide.reads(), [(0, 1), (1, 2), (5, 1), (6, 1)]);
}

#[test]
fn nested_record_capture_propagates_through_parent_types() {
    let source = r#"
        struct Inner { uchar payload[n]; };
        struct Outer { Inner nested; };
        ushort n;
        Outer root;
        uchar end;
    "#;
    let view = Trace::new(&[2, 0, b'A', b'B', 9]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.paged_arrays["layout.root.nested.payload"].count, 2);
    assert_eq!(view.reads(), [(0, 2), (4, 1)]);
}

#[test]
fn numeric_callback_formats_reuse_exact_values_and_only_reread_bounded_ascii() {
    let mut bytes = vec![0xaf];
    bytes.extend_from_slice(&(-12_i16).to_be_bytes());
    bytes.extend_from_slice(&u64::MAX.to_be_bytes());
    bytes.extend_from_slice(&1.25_f32.to_be_bytes());
    bytes.extend_from_slice(&(-2.5_f64).to_be_bytes());
    let mut caption = [0; 80];
    caption[..5].copy_from_slice(b"Hello");
    bytes.extend_from_slice(&caption);
    let source = include_str!("../../../examples/bt-import/numeric-text.bt");
    let view = Trace::new(&bytes);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    let record = &parsed.fields[0].children[0];
    assert_eq!(
        record.value,
        "AF/-0012/18446744073709551615/  1.25/-2.500/Hello"
    );
    assert_eq!(record.size, 103);
    let mut expected = vec![(0, 1), (1, 2), (3, 8), (11, 4), (15, 8)];
    // Packed fixed arrays retain their ordinary scalar expansion. Only the
    // bounded ASCII presentation rereads; numeric text uses typed bindings.
    expected.extend((23..103).map(|offset| (offset, 1)));
    expected.push((23, 80));
    assert_eq!(view.reads(), expected);

    bytes[15..23].copy_from_slice(&f64::NAN.to_be_bytes());
    let (_, parsed) = parse(&Trace::new(&bytes), source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].children[0].size, 103);
    assert!(parsed.diagnostics.iter().any(|d| d.severity == DiagnosticSeverity::Warning && d.message.contains("unavailable")));
}

#[test]
fn direct_ascii_returns_and_numeric_format_options_are_bounded() {
    let view = Trace::new(b"AB\0Z");
    let (_, parsed) = parse(
        &view,
        r#"
        struct R { char tag[4]; };
        string Show(R &r) { return r.tag; }
        R value <read=Show>;
    "#,
        ByteOrder::Little,
    );
    assert_eq!(parsed.fields[0].children[0].value, "AB");
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 1), (3, 1), (0, 4)]);
    for (format, reason) in [
        ("%999X", "exceeds 64"),
        ("%.17f", "exceeds 16"),
        ("%*d", "unsupported callback format"),
        ("%2s", "string width"),
        ("%.2d", "does not support precision"),
        ("%llf", "length modifier"),
    ] {
        let source = format!(
            r#"struct R {{ uint n; }}; string Show(R &r) {{ string s; SPrintf(s, "{format}", r.n); return s; }} R value <read=Show>;"#
        );
        let err = import_bt_template(&source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(err.contains(reason), "{err}");
    }
}

#[test]
fn named_record_text_survives_nested_fields_aliases_and_on_demand_pages() {
    let mut bytes = Vec::new();
    for tag in 7..=9 {
        bytes.extend_from_slice(&1.25_f32.to_be_bytes());
        bytes.extend_from_slice(&(-2.5_f32).to_be_bytes());
        bytes.push(tag);
    }
    let source = include_str!("../../../examples/bt-import/paged-display.bt");
    let view = Trace::new(&bytes);
    let (document, analysis) = parse(&view, source, ByteOrder::Little);
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let single = &analysis.fields[0].children[0];
    assert_eq!(single.value, "row 7");
    assert_eq!(single.children[0].value, "1.25/-2.50");
    assert_eq!(single.children[0].description.as_deref(), Some("Position"));
    assert_eq!(view.reads(), [(0, 4), (4, 4), (8, 1)]);
    let rows = &analysis.paged_arrays["layout.rows"];
    assert_eq!((rows.offset, rows.stride, rows.count), (9, 9, 2));
    let request = PackedArrayPageRequest {
        binding: rows.binding,
        layout: PackedArrayLayout {
            types: document.types,
            element: rows.element.clone(),
            offset: rows.offset,
            count: rows.count,
        },
        start: 1,
        page_size: 1,
    };
    let page = read_packed_array_field_page(&view, &request, "layout.rows", None).unwrap();
    assert_eq!(view.reads(), [(18, 9)]);
    assert!(page.diagnostics.is_empty());
    let record = &page.fields[0];
    assert_eq!(
        (record.offset, record.size, record.value.as_str()),
        (18, 9, "row 9")
    );
    assert_eq!(record.children[0].value, "1.25/-2.50");
    assert_eq!(record.children[0].description.as_deref(), Some("Position"));
    assert_eq!(
        record.children[0].children[0].dtype,
        Some(ScalarType::F32be)
    );

    bytes[18..22].copy_from_slice(&f32::NAN.to_be_bytes());
    let bad = Trace::new(&bytes);
    let (_, analysis) = parse(&bad, source, ByteOrder::Little);
    let mut request = request;
    request.binding = AnalysisDocumentBinding::capture(&bad);
    let page = read_packed_array_field_page(&bad, &request, "layout.rows", None).unwrap();
    assert_eq!(page.fields[0].status, FieldStatus::Complete);
    assert_eq!(page.fields[0].value, "row 9");
    assert_eq!(page.fields[0].children[0].size, 8);
    assert_eq!(page.diagnostics.len(), 1);
    assert_eq!(page.diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert!(analysis.diagnostics.is_empty()); // Undecoded rows do not warn yet.
}

#[test]
fn presented_type_validation_rejects_bad_targets_and_bounds_page_output() {
    use serde_json::json;
    let raw = json!({"kind":"record","fields":[{"name":"n","type":"u8"}]});
    let mut definitions = std::collections::BTreeMap::from([
        (
            "Raw".to_owned(),
            serde_json::from_value::<NamedTypeDefinition>(raw).unwrap(),
        ),
        (
            "Shown".to_owned(),
            NamedTypeDefinition::Presented {
                target: "Raw".into(),
                presentation: TemplatePresentation {
                    scalar: false,
                    value: vec![TemplateTextPart::Literal {
                        text: "x".repeat(1024),
                    }],
                    comment: vec![],
                },
            },
        ),
        (
            "Alias".to_owned(),
            NamedTypeDefinition::Alias {
                target: "Shown".into(),
            },
        ),
    ]);
    let registry = NamedTypeRegistry::compile(&definitions).unwrap();
    assert_eq!(registry.byte_size("Alias").unwrap(), 1);
    assert!(registry.presentation("Alias").is_some());
    let view = Trace::new(&[0; 64]);
    let request = PackedArrayPageRequest {
        binding: AnalysisDocumentBinding::capture(&view),
        layout: PackedArrayLayout {
            types: definitions.clone(),
            element: "Alias".into(),
            offset: 0,
            count: 64,
        },
        start: 0,
        page_size: 64,
    };
    assert!(read_packed_array_field_page(&view, &request, "rows", None).is_err());
    let small = PackedArrayPageRequest {
        page_size: 1,
        ..request
    };
    let page = read_packed_array_field_page(&view, &small, "rows", None).unwrap();
    assert_eq!(page.fields[0].value.len(), 1024);
    for (target, part, reason) in [
        (
            "u8",
            TemplateTextPart::Literal { text: "ok".into() },
            "requires a record",
        ),
        (
            "Raw",
            TemplateTextPart::UnsignedDecimal {
                field: "missing".into(),
                members: Vec::new(),
            },
            "unknown direct member",
        ),
        (
            "Raw",
            TemplateTextPart::Literal {
                text: "x".repeat(1025),
            },
            "1024",
        ),
    ] {
        definitions.insert(
            "Shown".into(),
            NamedTypeDefinition::Presented {
                target: target.into(),
                presentation: TemplatePresentation {
                    scalar: false,
                    value: vec![part],
                    comment: vec![],
                },
            },
        );
        let error = NamedTypeRegistry::compile(&definitions)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn return_only_callbacks_share_signed_predicates_and_explicit_unavailable_fallbacks() {
    let bytes = [1, 255, 254, 0, 2, 0, 3, 1, 7, 0, 0, 0, 1, 255, 255, 0];
    let view = Trace::new(&bytes);
    let (document, analysis) = parse(
        &view,
        include_str!("../../../examples/bt-import/display-returns.bt"),
        ByteOrder::Little,
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    let single = &analysis.fields[0].children[0];
    assert_eq!(single.value, "known");
    assert_eq!(single.description.as_deref(), Some("negative"));
    assert_eq!(view.reads(), [(0, 1), (1, 2), (3, 1)]);
    let array = &analysis.paged_arrays["layout.rows"];
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: array.binding,
            layout: PackedArrayLayout {
                types: document.types,
                element: array.element.clone(),
                offset: array.offset,
                count: array.count,
            },
            start: 0,
            page_size: 3,
        },
        "layout.rows",
        None,
    )
    .unwrap();
    assert_eq!(
        page.fields
            .iter()
            .map(|row| row.value.as_str())
            .collect::<Vec<_>>(),
        ["known", "", "known"]
    );
    assert_eq!(
        page.fields
            .iter()
            .map(|row| row.description.as_deref())
            .collect::<Vec<_>>(),
        [Some("flagged"), Some("plain"), Some("negative")]
    );
    assert_eq!(page.diagnostics.len(), 1);
    assert_eq!(page.diagnostics[0].path, "layout.rows[1]");
    assert_eq!(page.diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(page.fields[2].children[1].dtype, Some(ScalarType::I16be));
    assert_eq!(page.fields[2].children[1].value, "-1");
    assert_eq!((page.fields[2].offset, page.fields[2].size), (12, 4));
    assert_eq!(view.reads(), [(4, 12)]);
}

#[test]
fn callback_switch_defaults_grouped_labels_and_ordered_return_chains_are_exact() {
    for (body, entries) in [
        (
            r#"switch(v.n) { default: case 1: return "group"; case 2: { return "two"; } break; }"#,
            [(1, "group"), (2, "two"), (3, "group")],
        ),
        (
            r#"switch(v.n) { case 1: return "one"; } return "other";"#,
            [(1, "one"), (2, "other"), (3, "other")],
        ),
        (
            r#"if(v.n >= 2) return "large"; if (!v.flag) return "unset"; return "set";"#,
            [(1, "unset"), (2, "large"), (3, "large")],
        ),
    ] {
        let source = format!(
            "struct R {{ uchar n; uchar flag; }}; string Show(R &v) {{ {body} }} R value <read=Show>;"
        );
        for (n, text) in entries {
            let bytes = [n, 0];
            let (_, parsed) = parse(&Trace::new(&bytes), &source, ByteOrder::Little);
            assert_eq!(parsed.fields[0].children[0].value, text);
            assert!(parsed.diagnostics.is_empty());
        }
    }
}

#[test]
fn display_control_flow_never_imports_assignments_calls_or_ambiguous_arms() {
    for (body, reason) in [
        (
            r#"switch(v.n) { case 1: FSeek(0); return "bad"; }"#,
            "expected `return`",
        ),
        (
            r#"switch(v.n) { case 1: return "a"; case 1: return "b"; }"#,
            "duplicate display switch case",
        ),
        (
            r#"switch(v.n) { default: return "a"; default: return "b"; }"#,
            "duplicate display switch default",
        ),
        (
            r#"switch(v.missing) { default: return "a"; }"#,
            "direct record member",
        ),
        (
            r#"if(v.n > 256) return "bad";"#,
            "outside the member type range",
        ),
        (r#"if(v.n) return Other(v);"#, "quoted literal"),
        (r#"if(v.n) { v.n = 0; return "bad"; }"#, "expected `return`"),
        (r#"if(v.n & 1) return "bad";"#, "expected `)`"),
    ] {
        let source =
            format!("struct R {{ uchar n; }}; string Show(R &v) {{ {body} }} R value <read=Show>;");
        let error = import_bt_template(&source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 1, column ") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn member_text_shares_nested_ascii_signed_float_and_bit_slice_values() {
    let bytes = [
        1, b'A', b'b', 0, b'!', 0xfd, 0xff, 0, 0, 0xc0, 0x3f, 0x23, 0xaa, 2, b'C', b'd', 0, b'?',
        0, 4, 0xbf, 0, 0, 0, 0x1c, 0x6a, 3, b'E', b'f', 0, b'?', 0xff, 0xfb, 0x40, 0x20, 0, 0,
        0x20, 0x87,
    ];
    let view = Trace::new(&bytes);
    let (document, parsed) = parse(
        &view,
        include_str!("../../../examples/bt-import/member-text.bt"),
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    let single = &parsed.fields[0].children[0];
    assert_eq!(single.value, "Ab/-3/1.50/017");
    assert_eq!(single.description.as_deref(), Some("high"));
    assert_eq!(single.children[1].children[3].value, "03:11:2A");
    assert_eq!(
        view.reads(),
        [
            (0, 1),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 2),
            (7, 4),
            (11, 2),
            (1, 4)
        ]
    );
    let rows = &parsed.paged_arrays["layout.rows"];
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: rows.binding,
            layout: PackedArrayLayout {
                types: document.types,
                element: rows.element.clone(),
                offset: rows.offset,
                count: rows.count,
            },
            start: 1,
            page_size: 1,
        },
        "layout.rows",
        None,
    )
    .unwrap();
    assert_eq!(view.reads(), [(26, 13)]);
    let row = &page.fields[0];
    assert_eq!(row.value, "Ef/-5/2.50/002");
    assert_eq!(row.description.as_deref(), Some("negative"));
    let details = &row.children[1];
    assert_eq!(details.children[1].value, "-5");
    assert_eq!(details.children[1].dtype, Some(ScalarType::I16be));
    assert_eq!(details.children[3].value, "04:02:07");
    let green = &details.children[3].children[0].children[1];
    assert_eq!(green.value, "2");
    assert_eq!(
        green.bit_slice.unwrap(),
        BitSliceRange {
            storage: ScalarType::U16be,
            lsb: 6,
            width: 5
        }
    );
    assert!(page.diagnostics.is_empty());
}

#[test]
fn json_text_member_paths_are_exact_and_reject_missing_array_and_oversize_paths() {
    use serde_json::json;
    let template = json!({
        "schema_version":1,"id":"text-paths","name":"Text paths",
        "fields":[{"id":"root","name":"root","at":0,
            "presentation":{"value":[
                {"kind":"unsigned_decimal","field":"stats","members":["n.v"]},
                {"kind":"literal","text":"/"},
                {"kind":"unsigned_decimal","field":"stats.n.v"}
            ]},
            "kind":{"type":"struct","fields":[
                {"id":"stats","name":"stats","at":0,"kind":{"type":"struct","fields":[
                    {"id":"n.v","name":"n.v","at":0,"kind":{"type":"scalar","dtype":"u8"}}
                ]}},
                {"id":"stats.n.v","name":"flat","at":1,"kind":{"type":"scalar","dtype":"u8"}},
                {"id":"array","name":"array","at":2,"kind":{"type":"paged_array","element":"u8","count":2}}
            ]}
        }]
    });
    let view = Trace::new(&[2, 3, 4, 5]);
    let loaded = load_template_json(&template.to_string()).unwrap();
    let parsed = parse_document_with_template(&view, &loaded, ParseLimits::default());
    assert_eq!(parsed.fields[0].value, "2/3");
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);
    for (root, members, reason) in [
        ("stats", json!(["missing"]), "unknown direct member"),
        ("array", json!(["item"]), "not traversable"),
        ("stats.n.v", json!(["leaf"]), "requires a record"),
        ("stats", json!(vec!["n"; 17]), "at most 16"),
    ] {
        let mut invalid = template.clone();
        let part = &mut invalid["fields"][0]["presentation"]["value"][0];
        part["field"] = json!(root);
        part["members"] = members;
        let error = load_template_json(&invalid.to_string())
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn record_control_refuses_unsafe_layouts_and_leaked_arm_declarations() {
    for (source, reason) in [
        (
            "struct R { uchar mode; if (mode) uchar n; uchar payload[n]; }; R item;",
            "previous",
        ),
        ("struct R { if (n) uchar b; }; R item; uchar n;", "previous"),
        (
            "struct R { uchar n; if (n) uchar data; }; R items[2];",
            "explicit optimize=false",
        ),
        (
            "struct R { uchar n; if (n) uchar data; }; uchar a[sizeof(R)];",
            "fixed-size type",
        ),
        (
            "union R { uchar n; if (n) uchar data; }; R item;",
            "not supported",
        ),
        (
            "struct R { uchar n; if (n) BigEndian(); }; R item;",
            "byte-order changes inside records",
        ),
    ] {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 1, column ") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn eof_loop_repeats_variable_records_without_probing_or_reading_payloads() {
    let source = "struct Chunk { uchar size; uchar bytes[size]; }; uchar magic; while (!FEof()) { Chunk chunk; }";
    let view = Trace::new(&[0x77, 2, b'A', b'B', 1, b'C']);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    let records = &parsed.fields[0].children[1];
    assert_eq!(
        (records.offset, records.size, records.children.len()),
        (1, 5, 2)
    );
    assert_eq!(records.children[1].path, "layout.chunk[1]");
    assert_eq!(parsed.paged_arrays["layout.chunk[0].bytes"].count, 2);
    assert_eq!(parsed.paged_arrays["layout.chunk[1].bytes"].offset, 5);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (4, 1)]);

    let view = Trace::new(&[0x77, 2, b'A', b'B', 2, b'C']);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Truncated);
    assert_eq!(parsed.paged_arrays.len(), 1);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (4, 1)]);
}

#[test]
fn unoptimized_variable_arrays_support_exact_runtime_count_and_tail() {
    let source = "typedef struct { uchar n; uchar data[n]; } R <optimize=false>; uchar count; R rows[count]; uchar trailer;";
    let view = Trace::new(&[2, 2, b'A', b'B', 0, 9]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    let fields = &parsed.fields[0].children;
    assert_eq!(
        (fields[1].offset, fields[1].size, fields[2].offset),
        (1, 4, 5)
    );
    assert_eq!(parsed.paged_arrays["layout.rows[1].data"].count, 0);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (4, 1), (5, 1)]);

    let view = Trace::new(&[2, 0]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Truncated);
    assert_eq!(parsed.fields[0].children.len(), 2);
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);

    let view = Trace::new(&[0, 9]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].children[2].offset, 1);
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);
}

#[test]
fn importer_rejects_unsupported_loop_side_effects_and_guessed_record_strides() {
    for (source, reason) in [
        ("while (ReadUByte()) uchar x;", "arbitrary calls"),
        (
            "while (!FEof()) { External(); }",
            "unknown or unsupported type/statement",
        ),
        (
            "local uint n=2; while(n=1) { n++; }",
            "checked integer arithmetic",
        ),
        (
            "struct R { uchar n; uchar data[n]; }; R rows[1025] <optimize=false>;",
            "1024-record",
        ),
        (
            "struct R { uchar n; uchar data[n]; }; R rows[2] <optimize=true>;",
            "require explicit optimize=false",
        ),
    ] {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn outer_driven_uniform_record_arrays_preserve_pages_without_reading_payload() {
    let source = include_str!("../../../examples/bt-import/uniform-records.bt");
    let bytes = [
        2, 0, 2, 0, 2, 1, 0x23, 0x45, 2, 0x67, 0x89, 3, 0xAB, 0xCD, 4, 0xEF, 1, 0xEF, 0xBE,
    ];
    let view = Trace::new(&bytes);
    let (template, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    let fields = &parsed.fields[0].children;
    assert_eq!(
        (fields[1].offset, fields[1].size, fields[1].children.len()),
        (5, 12, 0)
    );
    assert_eq!((fields[2].offset, fields[2].value.as_str()), (17, "48879"));
    assert_eq!(view.reads(), [(0, 2), (2, 2), (4, 1), (17, 2)]);
    let description = parsed.fields[0].description.as_ref().unwrap();
    assert!(description.contains("display calls (not applied)"));
    assert!(description.contains("SetBackColor(cLtGray)"));
    assert!(description.contains("SetForeColor(0x123456)"));
    assert!(description.contains("SetColor(cNone, cNone)"));
    assert!(parsed.paged_arrays.is_empty());
    let outer = &parsed.record_arrays["layout.rows"];
    let records = outer
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: outer.descriptor.binding,
                start: 1,
                page_size: 1,
            },
            "layout.rows",
            None,
        )
        .unwrap();
    assert_eq!(records.fields[0].offset, 11);
    assert!(view.reads().is_empty());
    let rows = &records.paged_arrays["layout.rows[1].bt-if-0.default.pixels"];
    assert_eq!((rows.offset, rows.count, rows.stride), (11, 2, 3));
    let page = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: rows.binding,
            layout: PackedArrayLayout {
                types: template.types,
                element: rows.element.clone(),
                offset: rows.offset,
                count: rows.count,
            },
            start: 1,
            page_size: 1,
        },
        "layout.rows[1].bt-if-0.default.pixels",
        None,
    )
    .unwrap();
    assert_eq!((page.fields[0].offset, page.fields[0].size), (14, 3));
    assert_eq!(page.fields[0].value, "04:01EF");
    assert_eq!(view.reads().last(), Some(&(14, 3)));

    let bytes = [2, 0, 2, 0, 1, 1, 0, 2, 0, 3, 0, 4, 0, 0xEF, 0xBE];
    let view = Trace::new(&bytes);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].children[2].offset, 13);
    assert_eq!(view.reads(), [(0, 2), (2, 2), (4, 1), (13, 2)]);
    let outer = &parsed.record_arrays["layout.rows"];
    let page = outer
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: outer.descriptor.binding,
                start: 1,
                page_size: 1,
            },
            "layout.rows",
            None,
        )
        .unwrap();
    assert_eq!(
        page.paged_arrays["layout.rows[1].bt-if-0.then.words"].offset,
        9
    );
    assert!(view.reads().is_empty());
}

#[test]
fn uniformity_proof_respects_local_shadowing_nested_captures_and_bit_counts() {
    let rejected = [
        "uchar n; struct Child { uchar data[n]; }; struct Row { uchar n; Child child; }; Row rows[2] <optimize=true>;",
        "uchar n; struct Row { uchar n:2; uchar rest:6; uchar data[n]; }; Row rows[2] <optimize=true>;",
        "uchar mode; struct Row { uchar mode; if(mode) uchar x; }; Row rows[2] <optimize=true>;",
        "uchar n; struct Child { uchar n; uchar data[n]; }; struct Row { Child child; }; Row rows[2] <optimize=true>;",
        "uchar n; struct Child { uchar data[n]; }; struct Row { uchar n; if(n) Child child; }; Row rows[2];",
    ];
    for source in rejected {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains("explicit optimize=false"), "{error}");
    }
    // A count initializer resolves before its own new declaration shadows it.
    let source = "uchar n; struct Child { uchar data[n]; }; struct Row { Child child; uchar n[n]; }; Row rows[2]; uchar tail;";
    let view = Trace::new(&[2, 10, 11, 12, 13, 20, 21, 22, 23, 99]);
    let (_, parsed) = parse(&view, source, ByteOrder::Little);
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].children[2].offset, 9);
    assert_eq!(view.reads(), [(0, 1), (9, 1)]);
    let outer = &parsed.record_arrays["layout.rows"];
    let page = outer
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: outer.descriptor.binding,
                start: 0,
                page_size: 2,
            },
            "layout.rows",
            None,
        )
        .unwrap();
    assert_eq!(page.paged_arrays.len(), 4);
    assert!(view.reads().is_empty());
}

#[test]
fn display_calls_reject_dynamic_conditional_shadowed_and_excess_metadata() {
    for source in [
        "uchar c; SetBackColor(c);",
        "SetBackColor(0x1000000); uchar x;",
        "SetBackColor(-1); uchar x;",
        "SetBackColor(cLtGray+1); uchar x;",
        "SetBackColor(cTypo); uchar x;",
        "SetColor(cRed); uchar x;",
        "SetForeColor(cRed, cBlue); uchar x;",
        "uchar x; if(x) SetBackColor(cRed);",
        "struct R { SetBackColor(cRed); uchar x; }; R r;",
        "uchar cLtGray; SetBackColor(cLtGray);",
        "enum E { cRed = 1 }; SetBackColor(cRed); uchar x;",
    ] {
        assert!(
            import_bt_template(source, "invalid", ByteOrder::Little).is_err(),
            "{source}"
        );
    }
    let source = format!("{}uchar x;", "SetBackColor(cRed);\n".repeat(129));
    assert!(
        import_bt_template(&source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string()
            .contains("metadata budget")
    );
    let template = import_bt_template(
        "SetBackColor(0xffffffff); uchar x;",
        "none",
        ByteOrder::Little,
    )
    .unwrap();
    assert!(
        template.fields[0]
            .description
            .as_ref()
            .unwrap()
            .contains("0xffffffff")
    );
}

#[test]
fn repeat_records_respects_storage_boundaries_and_stops_at_caps() {
    let source = r#"{
        "schema_version":1,"id":"records","name":"Records",
        "fields":[{"id":"frame","name":"Frame","at":0,"kind":{"type":"struct","size":2,"fields":[
            {"id":"items","name":"Items","at":0,"kind":{"type":"repeat_records","max_count":1,
                "item":{"id":"word","name":"Word","at":0,"kind":{"type":"scalar","dtype":"u16le"}}}}
        ]}}]
    }"#;
    let run = |json: &str, view: &Trace<'_>, limits| {
        parse_document_with_template(view, &load_template_json(json).unwrap(), limits)
    };
    let view = Trace::new(&[1, 0, 9, 0]);
    assert_eq!(
        run(source, &view, ParseLimits::default()).status,
        FieldStatus::Complete
    );
    assert_eq!(view.reads(), [(0, 2)]);
    let over = source.replace(r#""size":2"#, r#""size":3"#);
    let capped = run(&over, &view, ParseLimits::default());
    assert_eq!(capped.status, FieldStatus::Invalid);
    assert!(
        capped
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("record limit"))
    );
    assert_eq!(view.reads(), [(0, 2)]);
    let truncated = run(
        &over.replace(r#""max_count":1"#, r#""max_count":2"#),
        &view,
        ParseLimits::default(),
    );
    assert_eq!(truncated.status, FieldStatus::Truncated);
    assert_eq!(view.reads(), [(0, 2)]); // No read of the physically available bytes past the frame.
    let zero_progress = source.replace(
        r#""type":"scalar","dtype":"u16le""#,
        r#""type":"bytes","length":1,"display":"hex","length_from":{"at":0,"dtype":"u8"}"#,
    );
    let view = Trace::new(&[0, 9]);
    let invalid = run(&zero_progress, &view, ParseLimits::default());
    assert_eq!(invalid.status, FieldStatus::Invalid);
    assert!(
        invalid
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("no forward progress"))
    );
    assert_eq!(view.reads(), [(0, 1)]);
}

#[test]
fn primary_document_scalar_does_not_rebase_named_parent_sources_or_inflate_parent_size() {
    let view = Trace::new(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, b'A', b'B']);
    let template = load_template_json(r#"{"schema_version":1,"id":"base","name":"Base","fields":[
      {"id":"outer","name":"Outer","at":10,"kind":{"type":"struct","size":3,"fields":[
        {"id":"text","name":"Text","at":1,"kind":{"type":"bytes","length":2,"display":"ascii","length_from":{
          "at":0,"base":"document","dtype":"u8","expr":"$raw + $s","sources":{"s":{"at":0,"dtype":"u8"}}
        }}}
      ]}}
    ]}"#).unwrap();
    let parsed = parse_document_with_template(&view, &template, ParseLimits::default());
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.fields[0].children[0].value, "AB");
    assert_eq!(view.reads(), [(0, 1), (10, 1), (11, 2)]);
}

#[test]
fn if_and_switch_parse_only_the_chosen_extent_and_position_the_tail() {
    let source = include_str!("../../../examples/bt-import/conditional.bt");
    for (bytes, array, chosen, tail) in [
        (
            &b"1ABx!?"[..],
            "layout.bt-if-0.default.legacy",
            "legacy_tag",
            4,
        ),
        (&b"2ABCDx!?"[..], "layout.bt-if-0.then.words", "flag", 6),
        (&b"3ABCDxy!?"[..], "layout.bt-if-0.then.words", "wide", 7),
    ] {
        let view = Trace::new(bytes);
        let (_, result) = parse(&view, source, ByteOrder::Little);
        assert_eq!(result.status, FieldStatus::Complete);
        assert_eq!(
            result
                .paged_arrays
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [array]
        );
        let fields = &result.fields[0].children;
        assert_eq!(fields[2].children[0].children[0].name, chosen);
        assert_eq!((fields[3].offset, fields[3].value.as_str()), (tail, "8511"));
        assert_eq!(
            view.reads(),
            [
                (0, 1),
                (if tail == 4 { 3 } else { 5 }, if tail == 7 { 2 } else { 1 }),
                (tail, 2)
            ]
        );
    }
}

#[test]
fn different_extent_branches_preserve_runtime_order_and_signed_comparisons() {
    let source = "uchar flag; if (!flag) { uchar a; } else { ushort b; }\nshort delta; if (delta < -1) { if (flag == 0) uchar selected; } else if (delta == -1) { ushort other; }\nuchar tail;";
    for (bytes, delta, tail) in [
        (&[0, 7, 0xfe, 0xff, 8, 9][..], 2, 5),
        (&[1, 7, 0, 0xff, 0xff, 8, 0, 9][..], 3, 7),
    ] {
        let view = Trace::new(bytes);
        let (_, result) = parse(&view, source, ByteOrder::Little);
        assert_eq!(result.status, FieldStatus::Complete);
        let fields = &result.fields[0].children;
        assert_eq!(fields[2].offset, delta);
        assert_eq!((fields[4].offset, fields[4].value.as_str()), (tail, "9"));
    }
    let view = Trace::new(&[0xff, 7, 8]);
    let (_, result) = parse(
        &view,
        "char mode; switch (mode) { case -1: uchar a; break; default: ushort b; } uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(
        result.fields[0].children[1].children[0].children[0].name,
        "a"
    );
    assert_eq!(result.fields[0].children[2].offset, 2);
}

#[test]
fn active_branch_can_have_a_runtime_array_and_missing_default_consumes_nothing() {
    let source =
        "uchar kind; uchar n; switch (kind) { case 1: { ushort words[n]; } break; } uchar trailer;";
    let view = Trace::new(&[1, 2, 4, 0, 5, 0, 9]);
    let (_, result) = parse(&view, source, ByteOrder::Little);
    assert_eq!(
        result.paged_arrays["layout.bt-switch-0.case_0.words"].byte_len,
        4
    );
    assert_eq!(result.fields[0].children[3].offset, 6);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (6, 1)]);
    let view = Trace::new(&[2, 255, 9]);
    let (_, result) = parse(&view, source, ByteOrder::Little);
    assert!(result.paged_arrays.is_empty());
    assert_eq!(
        (
            result.fields[0].children[2].size,
            result.fields[0].children[3].offset
        ),
        (0, 2)
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 1)]);
}

#[test]
fn counts_and_selectors_after_variable_extents_use_lexical_declarations() {
    let source = r#"
        uchar n; uchar prefix[n];
        BigEndian(); short tag; LittleEndian();
        if (tag < -1) { uchar n; ushort words[n]; }
        else { uchar unknown; }
        uchar suffix[n];
        uchar count; uchar final_bytes[count]; uchar trailer;
    "#;
    for (bytes, tag, count, tail, extra) in [
        (&[1, 42, 0xff, 0xff, 6, 5, 2, 1, 2, 9][..], 2, 6, 9, (4, 1)),
        (
            &[2, 42, 43, 0xff, 0xfe, 1, 8, 0, 6, 7, 1, 0, 9][..],
            3,
            10,
            12,
            (5, 1),
        ),
    ] {
        let view = Trace::new(bytes);
        let (_, result) = parse(&view, source, ByteOrder::Little);
        assert_eq!(result.status, FieldStatus::Complete);
        let fields = &result.fields[0].children;
        assert_eq!((fields[2].offset, fields[5].offset), (tag, count));
        assert_eq!((fields[7].offset, fields[7].value.as_str()), (tail, "9"));
        assert_eq!(
            result.paged_arrays["layout.suffix"].count,
            u64::from(bytes[0])
        );
        assert_eq!(
            result.paged_arrays["layout.final_bytes"].count,
            u64::from(bytes[count as usize])
        );
        assert_eq!(
            result
                .paged_arrays
                .get("layout.bt-if-0.then.words")
                .map(|array| array.count),
            (tag == 3).then_some(1),
        );
        assert_eq!(
            view.reads(),
            [(0, 1), (tag, 2), extra, (count, 1), (tail, 1)]
        );
    }
}

#[test]
fn json_scalar_binding_reuses_typed_bytes_and_only_charges_explicit_extra_reads() {
    let template = load_template_json(
        r#"{
        "schema_version":1,"id":"bound","name":"Bound",
        "fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"sequence","fields":[
            {"id":"len","name":"Length","at":0,"kind":{"type":"scalar","dtype":"u8"},"enum":{"2":"Two"}},
            {"id":"data","name":"Data","at":0,"kind":{"type":"bytes","length":4,"display":"hex",
                "length_from":{"at":0,"dtype":"u8","field":"len",
                    "expr":"$raw + $extra","sources":{"extra":{"at":1,"dtype":"u8"}}}}}
        ]}}]
    }"#,
    )
    .unwrap();
    let view = Trace::new(&[2, 0xAB, 1, 0xCD]);
    let result = parse_document_with_template(
        &view,
        &template,
        ParseLimits {
            max_total_read: 5,
            ..Default::default()
        },
    );
    assert_eq!(result.status, FieldStatus::Complete);
    assert_eq!(result.fields[0].children[1].size, 3);
    assert_eq!(view.reads(), [(0, 1), (2, 1), (1, 3)]);
}

#[test]
fn missing_incompatible_or_skipped_binding_never_falls_back_to_a_read() {
    let source = r#"{
        "schema_version":1,"id":"binding","name":"Binding",
        "fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"sequence","fields":[
            {"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u8"}},
            {"id":"inner","name":"Inner","at":0,"kind":{"type":"sequence","fields":[
                {"id":"n","name":"Shadow","at":0,"kind":{"type":"scalar","dtype":"u8"},
                    "when":{"at":0,"dtype":"u8","equals":0}},
                {"id":"payload","name":"Payload","at":0,"kind":{"type":"bytes","length":8,"display":"hex",
                    "length_from":{"at":0,"dtype":"u8","field":"n"}}}
            ]}}
        ]}}]
    }"#;
    for (json, label, expected_reads) in [
        (source.to_owned(), "`n`", &[(0, 1), (1, 1)][..]),
        (
            source.replace(r#""field":"n""#, r#""field":"future""#),
            "`future`",
            &[(0, 1), (1, 1)][..],
        ),
        (
            source
                .replace(
                    r#""dtype":"u8","field":"n""#,
                    r#""dtype":"u16le","field":"n""#,
                )
                .replace(r#""equals":0"#, r#""equals":7"#),
            "u16le",
            &[(0, 1), (1, 1), (1, 1)][..],
        ),
    ] {
        let template = load_template_json(&json).unwrap();
        let view = Trace::new(&[2, 7, 8, 9]);
        let result = parse_document_with_template(&view, &template, ParseLimits::default());
        assert_eq!(result.status, FieldStatus::Invalid);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(label))
        );
        assert_eq!(view.reads(), expected_reads);
    }
    for reference in [
        r#""at":1,"dtype":"u8","field":"n""#,
        r#""at":0,"dtype":"u8","field":"n","base":"document""#,
        r#""at":0,"dtype":"u8","field":"bad field""#,
    ] {
        assert!(
            load_template_json(&source.replace(r#""at":0,"dtype":"u8","field":"n""#, reference))
                .is_err()
        );
    }
}

#[test]
fn endian_changes_in_arms_are_legal_when_the_exit_order_matches() {
    let source = "uchar mode; if (mode) { BigEndian(); ushort big; LittleEndian(); } else { ushort little; } ushort tail;";
    let view = Trace::new(&[1, 0x12, 0x34, 0x56, 0x78]);
    let (_, result) = parse(&view, source, ByteOrder::Little);
    let fields = &result.fields[0].children;
    assert_eq!(fields[1].children[0].children[0].value, "4660");
    assert_eq!(fields[2].value, "30806");
}

#[test]
fn unsupported_branch_semantics_are_not_silently_approximated() {
    for (source, reason) in [
        ("uchar mode; if (mode) BigEndian();", "same byte order"),
        (
            "uchar mode; switch (mode) { case 1: uchar a; case 2: uchar b; }",
            "fall-through",
        ),
        (
            "uchar mode; switch (mode) { case 1: break; case 1: break; }",
            "duplicate switch case",
        ),
        (
            "uchar mode; if (mode == 256) uchar a;",
            "outside selector type range",
        ),
        ("if (missing) uchar a;", "previous integer field"),
        ("float mode; if (mode) uchar a;", "must be an integer field"),
        ("uchar a[n]; uchar n;", "previous"),
        (
            "uchar flag; if (flag) { uchar len; } uchar rows[len];",
            "previous",
        ),
        (
            "uchar flag; if (flag) { typedef int Alias; }",
            "typedef inside",
        ),
    ] {
        let message = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("line 1, column ") && message.contains(reason),
            "{message}"
        );
    }
}
