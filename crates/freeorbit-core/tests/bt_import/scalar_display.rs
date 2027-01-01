use super::*;
const SCALAR_DISPLAY: &str = include_str!("../../../../examples/bt-import/scalar-display.bt");
pub(super) fn data() -> Vec<u8> {
    let mut data = 2i32.to_le_bytes().to_vec();
    data.extend(0u32.to_le_bytes());
    data.push(1);
    data.extend(0.5f32.to_le_bytes());
    data.extend((-3i32).to_le_bytes());
    data.extend(4i32.to_le_bytes());
    data.push(238);
    data
}
#[test]
fn scalar_recipes_preserve_raw_values_offsets_and_lazy_page_edit_metadata() {
    let bytes = data();
    let view = Trace::new(&bytes);
    let (template, a) = parse(&view, SCALAR_DISPLAY, ByteOrder::Little);
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    let fields = &a.fields[0].children;
    for (at, raw, display) in [
        (0, "2", "4 bytes"),
        (1, "0", "0"),
        (2, "1", "ready"),
        (3, "0.5", "0.50"),
    ] {
        assert_eq!(fields[at].value, raw);
        assert_eq!(fields[at].display_text(), display);
        assert!(fields[at].dtype.is_some());
        assert!(fields[at].children.is_empty());
    }
    assert_eq!(fields.last().unwrap().offset, 21);
    assert_eq!(view.reads(), [(0, 4), (4, 4), (8, 1), (9, 4), (21, 1)]);
    let descriptor = a.paged_arrays["layout.rows"].clone();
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
            page_size: 2,
        },
        "layout.rows",
        None,
    )
    .unwrap();
    assert_eq!(view.reads(), [(13, 8)]);
    assert_eq!(page.fields[0].value, "-3");
    assert_eq!(page.fields[0].display_text(), "-6 bytes");
    assert_eq!(page.fields[0].dtype, Some(ScalarType::I32le));
    assert_eq!(page.page.values[0], ScriptValue::Signed { value: -3 });
}
#[test]
fn scalar_predicates_and_comments_share_exact_enum_and_signed_bindings() {
    let bytes = (-1i32).to_le_bytes();
    let view = Trace::new(&bytes);
    let (_, a) = parse(
        &view,
        "typedef enum<int>{NEG=-1,ZERO=0} Code; string Show(Code &v){if(v<0)return \"negative\";else return \"other\";} Code n <read=Show,comment=Show>;",
        ByteOrder::Big,
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    let field = &a.fields[0].children[0];
    assert!(field.value.starts_with("-1"));
    assert_eq!(field.display_text(), "negative");
    assert!(
        field
            .description
            .as_deref()
            .unwrap()
            .ends_with("\n\nnegative")
    );
    assert_eq!(view.reads(), [(0, 4)]);
}
#[test]
fn scalar_presentation_json_validates_its_virtual_input_and_integer_expression() {
    let template = import_bt_template(SCALAR_DISPLAY, "Scalar", ByteOrder::Little).unwrap();
    let mut json = serde_json::to_value(template).unwrap();
    // The first field has a direct presentation recipe as well as its named type.
    let base = json["fields"][0]["kind"]["fields"][0]["presentation"].clone();
    assert_eq!(base["scalar"], true);
    for (field, expr) in [
        ("outside", "$raw"),
        ("raw", "0 && $missing"),
        ("raw", "1 ? 2 : (3+)"),
        ("raw", "External($raw)"),
    ] {
        let mut recipe = base.clone();
        recipe["value"][0]["field"] = serde_json::json!(field);
        recipe["value"][0]["expr"] = serde_json::json!(expr);
        json["fields"][0]["kind"]["fields"][0]["presentation"] = recipe;
        assert!(
            load_template_json(&serde_json::to_string(&json).unwrap()).is_err(),
            "{field}: {expr}"
        );
    }
}
#[test]
fn invalid_display_arithmetic_warns_without_erasing_raw_or_breaking_layout() {
    let view = Trace::new(&[0, 7]);
    let (_, a) = parse(
        &view,
        "string Show(ubyte v){string s;SPrintf(s,\"%u\",10/v);return s;} ubyte n <read=Show>; ubyte tail;",
        ByteOrder::Little,
    );
    assert_eq!(a.status, FieldStatus::Complete);
    assert_eq!(a.fields[0].children[0].value, "0");
    assert!(a.fields[0].children[0].display_value.is_none());
    assert_eq!(a.fields[0].children[1].value, "7");
    assert_eq!(a.diagnostics.len(), 1);
    assert_eq!(a.diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(view.reads(), [(0, 1), (1, 1)]);
}
#[test]
fn scalar_callbacks_reject_effects_wrong_types_unknown_inputs_and_malformed_dead_code() {
    for source in [
        "string Show(int v){string s;SPrintf(s,\"%d\",External(v));return s;} int n <read=Show>;",
        "string Show(int v){string s;SPrintf(s,\"%d\",v+missing);return s;} int n <read=Show>;",
        "string Show(int v){string s;SPrintf(s,\"%d\",v ? 2 : (3+));return s;} int n <read=Show>;",
        "string Show(int v){string s;SPrintf(s,\"%d\",v++);return s;} int n <read=Show>;",
        "string Show(float v){string s;SPrintf(s,\"%f\",2*v);return s;} float n <read=Show>;",
        "string Show(int v){return \"label\";} uint n <read=Show>;",
    ] {
        assert!(
            import_bt_template(source, "Invalid", ByteOrder::Little).is_err(),
            "{source}"
        );
    }
}

#[test]
fn nonfinite_scalar_formatting_is_a_warning_and_never_erases_source_values() {
    for value in [f32::INFINITY, f32::NAN] {
        let bytes = value.to_le_bytes();
        let view = Trace::new(&bytes);
        let (_, a) = parse(
            &view,
            "string Show(float v){string s;SPrintf(s,\"%f\",v);return s;} float raw <read=Show>;",
            ByteOrder::Little,
        );
        assert_eq!(a.status, FieldStatus::Complete);
        assert!(!a.fields[0].children[0].value.is_empty());
        assert!(a.fields[0].children[0].display_value.is_none());
        assert_eq!(a.diagnostics.len(), 1);
        assert_eq!(a.diagnostics[0].severity, DiagnosticSeverity::Warning);
        assert_eq!(view.reads(), [(0, 4)]);
    }
}
