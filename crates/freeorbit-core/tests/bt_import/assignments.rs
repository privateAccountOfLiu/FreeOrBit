use super::*;

#[test]
fn every_integer_assignment_operator_and_standalone_increment_uses_the_latest_value() {
    for (statements, expected) in [
        ("n=3;", 3),
        ("n+=3;", 7),
        ("n-=3;", 1),
        ("n*=3;", 12),
        ("n/=3;", 1),
        ("n%=3;", 1),
        ("n&=3;", 0),
        ("n|=3;", 7),
        ("n^=3;", 7),
        ("n<<=3;", 32),
        ("n>>=1;", 2),
        ("n++; ++n; n--; --n;", 4),
        ("n+=n*2;", 12),
    ] {
        let bytes = [0; 64];
        let view = Trace::new(&bytes);
        let (_, parsed) = parse(
            &view,
            &format!("local int n=4; {statements} uchar payload[n]; uchar tail;"),
            ByteOrder::Little,
        );
        assert_eq!(
            parsed.status,
            FieldStatus::Complete,
            "{statements}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(
            parsed.paged_arrays["layout.payload"].count, expected,
            "{statements}"
        );
        assert_eq!(view.reads(), [(expected, 1)]);
        assert_eq!(parsed.fields[0].children.len(), 2);
    }
}

#[test]
fn branches_update_outer_locals_but_nearest_shadowing_local_stays_private() {
    let view = Trace::new(&[1; 16]);
    let (_, parsed) = parse(
        &view,
        "uchar tag; local uint n=1; if(tag==1){n=3; local uint n=8; n-=6; uchar inner[n];} else {n=9;} ++n; uchar tail[n];",
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.paged_arrays["layout.tail"].count, 4);
    assert_eq!(parsed.paged_arrays["layout.tail"].offset, 3);
    let inner = parsed
        .paged_arrays
        .iter()
        .find(|(path, _)| path.ends_with(".inner"))
        .unwrap()
        .1;
    assert_eq!((inner.offset, inner.count), (1, 2));
    assert_eq!(view.reads(), [(0, 1)]);
}

#[test]
fn ordered_record_walk_can_accumulate_outer_state_without_writing_source_bytes() {
    let bytes = [1, 10, 2, 20, 21, 99, 98, 97];
    let view = Trace::new(&bytes);
    let (_, parsed) = parse(
        &view,
        "local uint total=0; struct Row{uchar len; total+=len; uchar data[len];}; Row rows[2] <optimize=false>; uchar trailer[total];",
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(
        (
            parsed.paged_arrays["layout.trailer"].offset,
            parsed.paged_arrays["layout.trailer"].count
        ),
        (5, 3)
    );
    assert_eq!(view.reads(), [(0, 1), (2, 1)]);
    assert_eq!(view.bytes, bytes);
}

#[test]
fn published_random_access_readers_freeze_values_before_later_assignments() {
    let view = Trace::new(&[0; 32]);
    let (_, parsed) = parse(
        &view,
        "local uint n=2; struct Row{uchar data[n];}; Row first[2]; n=3; Row second[2];",
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert!(view.reads().is_empty());
    for (path, stride, offset) in [("layout.first", 2, 2), ("layout.second", 3, 7)] {
        let array = &parsed.record_arrays[path];
        assert_eq!(array.descriptor.stride, stride);
        let page = array
            .read(
                &view,
                &TemplateArrayReadRequest {
                    binding: array.descriptor.binding,
                    start: 1,
                    page_size: 1,
                },
                path,
                None,
            )
            .unwrap();
        let nested = &page.paged_arrays[&format!("{path}[1].data")];
        assert_eq!((nested.offset, nested.count), (offset, stride));
        assert!(view.reads().is_empty());
    }
}

#[test]
fn assignment_failure_stops_before_following_io_and_preserves_declared_sign_and_width() {
    for source in [
        "local uchar n=255; ++n; uchar tail;",
        "local int8 n=-128; --n; uchar tail;",
        "local uint n=2; n/=0; uchar tail;",
        "local uint n=2; n<<=64; uchar tail;",
        "local uint n=2; n=-1; uchar tail;",
    ] {
        let view = Trace::new(&[0; 16]);
        let (_, parsed) = parse(&view, source, ByteOrder::Little);
        assert_eq!(parsed.status, FieldStatus::Invalid, "{source}");
        assert!(view.reads().is_empty(), "{source}");
    }
    let view = Trace::new(&[0; 16]);
    let (_, parsed) = parse(
        &view,
        "local int n=-3; n+=4; BigEndian(); n++; uchar payload[n];",
        ByteOrder::Little,
    );
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(parsed.paged_arrays["layout.payload"].count, 2);
}

#[test]
fn assignments_cannot_target_mapped_fields_missing_names_members_or_escape_an_expression() {
    for source in [
        "uchar n; n=2;",
        "n=2; uchar x;",
        "local uint n=2; uchar data[n++];",
        "local uint n=2; n=3=4; uchar x;",
        "local uint n=2; n + +; uchar x;",
        "local uint n=2; if(n==2){uchar n; n=1;} uchar x;",
        "struct Row{uchar n;}; Row row; row.n=2;",
        "local uint n=2; n+=External(); uchar x;",
        "local uint n=2; struct Row{n++; uchar x;}; Row rows[2];",
    ] {
        assert!(
            import_bt_template(source, "invalid", ByteOrder::Little).is_err(),
            "{source}"
        );
    }
}

#[test]
fn standalone_array_prefix_observes_reassignment_before_opening() {
    let view = Trace::new(&[0; 16]);
    let definition = import_bt_template_array(
        "local uint n=2; n*=3; uchar rows[n];",
        "locals",
        "rows",
        ByteOrder::Little,
    )
    .unwrap();
    let array = TemplateArrayView::open(&view, &definition, None).unwrap();
    assert_eq!(
        (array.descriptor().offset, array.descriptor().count),
        (0, 6)
    );
    assert!(view.reads().is_empty());
}
