use super::*;
use serde_json::json;

const COUNTS: &str = include_str!("../../../../examples/bt-import/computed-counts.bt");
const BYTES: &[u8] = &[
    0, 3, 0, 2, 160, 1, 35, 69, 2, 103, 137, 3, 171, 205, 4, 239, 1, 170, 187, 204, 221, 127,
];

#[test]
fn arithmetic_counts_reuse_nested_signed_and_bit_values_across_byte_orders() {
    let view = Trace::new(BYTES);
    let (template, analysis) = parse(&view, COUNTS, ByteOrder::Little);
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let array = &analysis.paged_arrays["layout.pixels"];
    assert_eq!((array.offset, array.count, array.stride), (5, 4, 3));
    let remaining = &analysis.paged_arrays["layout.remaining"];
    assert_eq!((remaining.offset, remaining.count), (17, 4));
    assert_eq!(analysis.fields[0].children[3].value, "127");
    assert_eq!(view.reads(), [(0, 2), (2, 2), (4, 1), (21, 1)]);
    let TemplateFieldKind::Sequence { fields } = &template.fields[0].kind else {
        panic!()
    };
    let TemplateFieldKind::PagedArray {
        count_from: Some(source),
        ..
    } = &fields[1].kind
    else {
        panic!()
    };
    assert!(source.view_length);
    assert_eq!(source.sources.len(), 3);
    assert_eq!(source.sources["v1"].dtype, ScalarType::I16be);
    assert_eq!(source.sources["v2"].members.len(), 2);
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
            start: 3,
            page_size: 1,
        },
        "layout.pixels",
        None,
    )
    .unwrap();
    assert_eq!(page.fields[0].value, "04:01EF");
    assert_eq!(page.fields[0].offset, 14);
    assert_eq!(view.reads(), [(14, 3)]);
}

#[test]
fn arithmetic_counts_fail_before_payload_on_negative_or_invalid_operations() {
    let mut negative = BYTES.to_vec();
    negative[2..4].copy_from_slice(&[255, 254]);
    let view = Trace::new(&negative);
    let (_, analysis) = parse(&view, COUNTS, ByteOrder::Little);
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|d| d.message.contains("nonnegative"))
    );
    assert!(analysis.paged_arrays.is_empty());
    assert_eq!(view.reads(), [(0, 2), (2, 2), (4, 1)]);
    for expression in ["n/zero", "zero-n", "n << 64", "n * 18446744073709551615"] {
        let source = format!("uchar n; uchar zero; uchar data[{expression}]; uchar tail;");
        let view = Trace::new(&[2, 0, 99]);
        let (_, analysis) = parse(&view, &source, ByteOrder::Little);
        assert_eq!(analysis.status, FieldStatus::Invalid, "{expression}");
        assert!(analysis.paged_arrays.is_empty());
        assert_eq!(view.reads(), [(0, 1), (1, 1)]);
    }
}

#[test]
fn arithmetic_counts_preserve_u64_precision_and_nonreading_virtual_extent() {
    let count = (1u64 << 53) + 1;
    let bytes = count.to_le_bytes();
    let mut view = Trace::new(&bytes);
    view.len = 8 + 2 * count;
    let (_, analysis) = parse(&view, "uint64 n; ushort words[n+0];", ByteOrder::Little);
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.paged_arrays["layout.words"].count, count);
    assert_eq!(analysis.paged_arrays["layout.words"].byte_len, 2 * count);
    assert_eq!(view.reads(), [(0, 8)]);
}

#[test]
fn compound_counts_participate_in_capture_and_uniformity_analysis() {
    let source = "uchar width; uchar height; struct Child { uchar data[width*height]; }; struct Row { Child child; }; Row rows[2] <optimize=true>; uchar tail;";
    let view = Trace::new(&[2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 99]);
    let (_, analysis) = parse(&view, source, ByteOrder::Little);
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[3].offset, 14);
    assert_eq!(view.reads(), [(0, 1), (1, 1), (14, 1)]);
    let array = &analysis.record_arrays["layout.rows"];
    let page = array
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: array.descriptor.binding,
                start: 1,
                page_size: 1,
            },
            "layout.rows",
            None,
        )
        .unwrap();
    assert_eq!(page.paged_arrays["layout.rows[1].child.data"].offset, 8);
    assert!(view.reads().is_empty());
    for source in [
        "struct Row { uchar n; uchar data[n*2]; }; Row rows[2] <optimize=true>;",
        "uchar n; struct Child { uchar data[n*2]; }; struct Row { uchar n; Child child; }; Row rows[2] <optimize=true>;",
        "uchar n; struct Row { uchar n:2; uchar pad:6; uchar data[n*2]; }; Row rows[2] <optimize=true>;",
    ] {
        assert!(
            import_bt_template(source, "bad", ByteOrder::Little)
                .unwrap_err()
                .to_string()
                .contains("explicit optimize=false")
        );
    }
}

#[test]
fn expression_named_inputs_share_json_and_legacy_read_semantics() {
    let template = json!({"schema_version":1,"id":"inputs","name":"Inputs","fields":[
        {"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u8"}},
        {"id":"data","name":"Data","at":1,"kind":{"type":"paged_array","element":"u8","count":100,
            "count_from":{"at":0,"dtype":"u64le","view_length":true,"expr":"$n * $factor + $extent - $raw",
                "sources":{
                    "n":{"at":0,"dtype":"u8","field":"n"},
                    "factor":{"at":1,"dtype":"u8","base":"document"},
                    "extent":{"at":0,"dtype":"u64le","view_length":true}
                }}}}
    ]});
    let compiled = load_template_json(&template.to_string()).unwrap();
    let view = Trace::new(&[2, 3, 0, 0, 0, 0, 0]);
    let analysis = parse_document_with_template(
        &view,
        &compiled,
        ParseLimits {
            max_total_read: 2,
            ..ParseLimits::default()
        },
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.paged_arrays["data"].count, 6);
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);
    // Empty array metadata neither consumes nor claims storage for field inputs.
    let mut empty = template.clone();
    empty["fields"][1]["at"] = json!(0);
    empty["fields"][1]["kind"]["count"] = json!(0);
    empty["fields"][1]["kind"]["count_from"]["expr"] = json!("$n - $n");
    empty["fields"][1]["kind"]["count_from"]["sources"]
        .as_object_mut()
        .unwrap()
        .remove("factor");
    assert_eq!(load_template_json(&empty.to_string()).unwrap().span(), 1);
}

#[test]
fn expression_named_input_validation_and_shadowing_never_fall_back_to_reads() {
    let base = json!({"schema_version":1,"id":"inputs","name":"Inputs","fields":[
        {"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u8"}},
        {"id":"data","name":"Data","at":1,"kind":{"type":"paged_array","element":"u8","count":10,
            "count_from":{"at":0,"dtype":"u64le","view_length":true,"expr":"$n",
                "sources":{"n":{"at":0,"dtype":"u8","field":"n"}}}}}
    ]});
    for change in [
        json!({"at":1,"dtype":"u8","field":"n"}),
        json!({"at":0,"dtype":"u8","field":"n","base":"document"}),
        json!({"at":0,"dtype":"u8","members":["x"]}),
        json!({"at":0,"dtype":"u8","field":"n","view_length":true}),
        json!({"at":0,"dtype":"i8"}),
        json!({"at":0,"dtype":"f32le","field":"n"}),
        json!({"at":0,"dtype":"u8","field":"n","members":vec!["x";17]}),
    ] {
        let mut invalid = base.clone();
        invalid["fields"][1]["kind"]["count_from"]["sources"]["n"] = change;
        assert!(
            load_template_json(&invalid.to_string()).is_err(),
            "{invalid}"
        );
    }
    for change in [
        json!({"at":0,"dtype":"u8","field":"missing"}),
        json!({"at":0,"dtype":"u16le","field":"n"}),
        json!({"at":0,"dtype":"u8","field":"n","members":["missing"]}),
    ] {
        let mut invalid = base.clone();
        invalid["fields"][1]["kind"]["count_from"]["sources"]["n"] = change;
        let compiled = load_template_json(&invalid.to_string()).unwrap();
        let view = Trace::new(&[2, 0, 0]);
        let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
        assert_eq!(analysis.status, FieldStatus::Invalid);
        assert!(analysis.paged_arrays.is_empty());
        assert_eq!(view.reads(), [(0, 1)]);
    }
    let mut shadowed = base.clone();
    let mut array = shadowed["fields"][1].clone();
    array["at"] = json!(0);
    shadowed["fields"][1] = json!({"id":"scope","name":"Scope","at":1,"kind":{"type":"sequence","fields":[
        {"id":"n","name":"Shadow","at":0,"kind":{"type":"bytes","length":1,"display":"hex"}},array
    ]}});
    let compiled = load_template_json(&shadowed.to_string()).unwrap();
    let view = Trace::new(&[2, 0, 0]);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(analysis.paged_arrays.is_empty());
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);
}

#[test]
fn dynamic_maxima_saturate_without_weakening_actual_ranges_or_static_overflow() {
    let input = json!({"at":0,"dtype":"u8","field":"n"});
    let array = |id: &str| json!({"id":id,"name":id,"at":0,"kind":{"type":"paged_array","element":"u8","count":i64::MAX as u64,"count_from":input}});
    let template = json!({"schema_version":1,"id":"maxima","name":"Maxima","fields":[
        {"id":"root","name":"Root","at":0,"kind":{"type":"sequence","fields":[
            {"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u8"}},array("a"),array("b"),array("c")
        ]}}
    ]});
    let compiled = load_template_json(&template.to_string()).unwrap();
    assert_eq!(compiled.span(), u64::MAX);
    let view = Trace::new(&[1, 0, 0, 0]);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.paged_arrays["root.c"].offset, 3);
    assert_eq!(view.reads(), [(0, 1)]);
    let view = Trace::new(&[2, 0, 0, 0]);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Truncated);
    assert_eq!(analysis.paged_arrays.len(), 1);
    assert_eq!(view.reads(), [(0, 1)]);
    let mut fixed = template;
    fixed["fields"][0]["kind"]["fields"][1]["kind"]
        .as_object_mut()
        .unwrap()
        .remove("count_from");
    fixed["fields"][0]["kind"]["fields"][1]["kind"]["count"] = json!(u64::MAX);
    assert!(
        load_template_json(&fixed.to_string())
            .unwrap_err()
            .to_string()
            .contains("overflow")
    );
}

#[test]
fn exact_named_inputs_do_not_confuse_dotted_ids_and_nested_paths() {
    let template = json!({"schema_version":1,"id":"paths","name":"Paths","fields":[
        {"id":"stats.n","name":"Flat","at":0,"kind":{"type":"scalar","dtype":"u8"}},
        {"id":"stats","name":"Nested","at":1,"kind":{"type":"struct","size":2,"fields":[
            {"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u16be"}}
        ]}},
        {"id":"data","name":"Data","at":3,"kind":{"type":"paged_array","element":"u8","count":100,"count_from":{
            "at":0,"dtype":"u64le","view_length":true,"expr":"$flat*$nested","sources":{
                "flat":{"at":0,"dtype":"u8","field":"stats.n"},
                "nested":{"at":0,"dtype":"u16be","field":"stats","members":["n"]}
            }
        }}}
    ]});
    let compiled = load_template_json(&template.to_string()).unwrap();
    let view = Trace::new(&[2, 0, 3, 0, 0, 0, 0, 0, 0]);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.paged_arrays["data"].count, 6);
    assert_eq!(view.reads(), [(0, 1), (1, 2)]);
}
