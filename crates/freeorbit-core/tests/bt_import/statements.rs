use super::*;

#[test]
fn locals_cursor_capture_absolute_jumps_and_signed_skips_use_only_selected_bytes() {
    let bytes = (0..32).collect::<Vec<u8>>();
    let view = Trace::new(&bytes);
    let (_, analysis) = parse(
        &view,
        "uchar header; local int64 saved=FTell(); FSeek(8); ushort remote; FSeek(saved); FSkip(2); FSkip(-1); uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let fields = &analysis.fields[0].children;
    assert_eq!(
        fields
            .iter()
            .map(|f| (f.name.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [("header", 0, 1), ("remote", 8, 2), ("tail", 2, 1)]
    );
    assert_eq!(analysis.fields[0].size, 10);
    assert_eq!(view.reads(), [(0, 1), (8, 2), (2, 1)]);
}
#[test]
fn integer_locals_retain_sign_and_lexical_type_across_endian_changes() {
    let bytes = (0..16).collect::<Vec<u8>>();
    let view = Trace::new(&bytes);
    let (_, analysis) = parse(
        &view,
        "local int delta=-2, skip=delta+3; uint header; BigEndian(); FSkip(delta+skip); uchar tail; local uint64 n=FileSize()-FTell(); uchar remaining[n];",
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].children[1].offset, 3);
    assert_eq!(
        (
            analysis.paged_arrays["layout.remaining"].offset,
            analysis.paged_arrays["layout.remaining"].count
        ),
        (4, 12)
    );
    assert_eq!(view.reads(), [(0, 4), (3, 1)]);
}
#[test]
fn ftell_counts_are_read_free_and_follow_the_current_declared_position() {
    let view = Trace::new(&[1; 16]);
    let (_, analysis) = parse(
        &view,
        "uint header; uchar data[FileSize()-FTell()];",
        ByteOrder::Little,
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(
        (
            analysis.paged_arrays["layout.data"].offset,
            analysis.paged_arrays["layout.data"].count
        ),
        (4, 12)
    );
    assert_eq!(view.reads(), [(0, 4)]);
}
#[test]
fn record_local_counts_can_be_uniform_but_own_data_dependencies_are_not_guessed() {
    let view = Trace::new(&[2, 0, 0, 0, 0, 0, 0, 99]);
    let (_, analysis) = parse(
        &view,
        "uchar n; struct Row { local uint width=n+1; uchar data[width]; }; Row rows[2]; uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.record_arrays["layout.rows"].descriptor.stride, 3);
    assert_eq!(view.reads(), [(0, 1), (7, 1)]);
    for source in [
        "struct Row { uchar n; local uint width=n+1; uchar data[width]; }; Row rows[2];",
        "struct Row { local uint64 n=FTell(); uchar data[n+1]; }; Row rows[2];",
        "struct Row { FSkip(1); uchar data; }; Row rows[2];",
    ] {
        assert!(
            import_bt_template(source, "invalid", ByteOrder::Little)
                .unwrap_err()
                .to_string()
                .contains("optimize=false")
        );
    }
}
#[test]
fn cursor_controlled_record_walk_returns_restored_cursor_not_observation_envelope() {
    let bytes = (0..32).collect::<Vec<u8>>();
    let view = Trace::new(&bytes);
    let (_, analysis) = parse(
        &view,
        "local uint step=2; struct Row { local int64 start=FTell(); uchar tag; FSeek(start+8); ushort remote; FSeek(start+step); }; Row rows[2] <optimize=false>; uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let rows = &analysis.fields[0].children[0];
    assert_eq!(
        (rows.offset, rows.size, rows.children[1].offset),
        (0, 12, 2)
    );
    assert_eq!(analysis.fields[0].children[1].offset, 4);
    assert_eq!(view.reads(), [(0, 1), (8, 2), (2, 1), (10, 2), (4, 1)]);
}
#[test]
fn standalone_array_exports_execute_multiple_prefix_fields_and_restore_prefix_cursor() {
    let bytes = (0..32).collect::<Vec<u8>>();
    let view = Trace::new(&bytes);
    let definition=import_bt_template_array("uchar first; uchar second; local int64 saved=FTell(); FSeek(16); ushort remote; FSeek(saved); local uint count=2; uchar rows[count];", "Prefix","rows",ByteOrder::Little).unwrap();
    let array = TemplateArrayView::open(&view, &definition, None).unwrap();
    assert_eq!(
        (
            array.descriptor().offset,
            array.descriptor().count,
            array.descriptor().stride
        ),
        (2, 2, 1)
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (16, 2)]);
    let page = array
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: array.descriptor().binding,
                start: 1,
                page_size: 1,
            },
            "items",
            None,
        )
        .unwrap();
    assert_eq!(page.fields[0].offset, 3);
    assert_eq!(view.reads(), [(3, 1)]);
}
#[test]
fn local_scope_collisions_and_unimplemented_side_effects_fail_explicitly() {
    for source in [
        "local uint n=2; uchar n;",
        "uchar n; local uint n=2;",
        "local string name; uchar x;",
        "local double n=2; uchar x;",
        "local uint n=ExternalCall(); uchar x;",
        "uchar x:1; local uint n=2; uchar y:1;",
        "local uint cRed=2; SetBackColor(cRed); uchar x;",
    ] {
        assert!(
            import_bt_template(source, "invalid", ByteOrder::Little).is_err(),
            "{source}"
        );
    }
}
