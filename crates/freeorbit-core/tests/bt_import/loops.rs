use super::*;

#[test]
fn for_record_reads_and_computation_only_while_share_cursor_locals_and_lazy_arrays() {
    let bytes = [2, 1, 10, 2, 20, 21, 238, 30, 31, 32];
    let view = Trace::new(&bytes);
    let (_, parsed) = parse(
        &view,
        include_str!("../../../../examples/bt-import/ordered-loops.bt"),
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (3, 1), (6, 1)]);
    assert_eq!(
        (
            parsed.paged_arrays["layout.tail"].offset,
            parsed.paged_arrays["layout.tail"].count
        ),
        (7, 3)
    );
    let loops = parsed.fields[0]
        .children
        .iter()
        .filter(|f| f.r#type == "loop")
        .collect::<Vec<_>>();
    assert_eq!(loops.len(), 2);
    assert_eq!((loops[0].children.len(), loops[1].children.len()), (2, 2));
    assert_eq!(loops[1].size, 0);
    let payloads = parsed
        .paged_arrays
        .iter()
        .filter(|(path, _)| path.ends_with(".payload"))
        .map(|(_, a)| (a.offset, a.count))
        .collect::<Vec<_>>();
    assert_eq!(payloads, [(2, 1), (4, 2)]);
}

#[test]
fn for_initializers_remain_visible_and_steps_ignore_iteration_body_shadowing() {
    let view = Trace::new(&[0; 32]);
    let (_, parsed) = parse(
        &view,
        "local uint sum=0; for(uint i=0,j=3;i<3;i++,j--){local uint i=7; sum+=i;} uchar a[i]; uchar b[j]; uchar c[sum];",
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
            parsed.paged_arrays["layout.a"].count,
            parsed.paged_arrays["layout.b"].count,
            parsed.paged_arrays["layout.c"].count
        ),
        (3, 0, 21)
    );
    assert!(view.reads().is_empty());
}

#[test]
fn nested_loops_share_cumulative_state_and_each_item_has_a_distinct_scope() {
    let view = Trace::new(&[0; 32]);
    let (_, parsed) = parse(
        &view,
        "local uint sum=0; for(local uint i=0;i<2;i++){for(local uint j=0;j<3;j++){sum++;uchar data;} } uchar tail[sum];",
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
            parsed.paged_arrays["layout.tail"].offset,
            parsed.paged_arrays["layout.tail"].count
        ),
        (6, 6)
    );
    assert_eq!(
        view.reads(),
        [(0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (5, 1)]
    );
}

#[test]
fn empty_false_and_assignment_only_loops_do_not_need_forward_byte_progress() {
    for source in [
        "local uint i=0; while(i<0){uchar ignored;} uchar tail;",
        "local uint i=0; for(;i<3;++i); uchar tail;",
        "local uint i=0; while(i<3) ++i; uchar tail;",
        "local uint i=0; for(i=0;i<3;i++); uchar tail;",
    ] {
        let view = Trace::new(&[9]);
        let (_, parsed) = parse(&view, source, ByteOrder::Little);
        assert_eq!(
            parsed.status,
            FieldStatus::Complete,
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.fields[0].children.last().unwrap().value, "9");
        assert_eq!(view.reads(), [(0, 1)]);
    }
}

#[test]
fn while_body_can_walk_multiple_fields_to_eof_or_restore_a_saved_stream_cursor() {
    let view = Trace::new(&[1, 2, 3, 4]);
    let (_, parsed) = parse(&view, "while(!FEof()){uchar a;uchar b;}", ByteOrder::Little);
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 1), (3, 1)]);
    for source in [
        "for(;!FEof();){uchar a;uchar b;}",
        "while(FEof()==0){uchar a;uchar b;}",
    ] {
        let view = Trace::new(&[1, 2, 3, 4]);
        let (_, parsed) = parse(&view, source, ByteOrder::Little);
        assert_eq!(
            parsed.status,
            FieldStatus::Complete,
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 1), (3, 1)]);
    }
    let view = Trace::new(&[0; 32]);
    let (_, parsed) = parse(
        &view,
        "local uint i=0; while(i<2){local int64 saved=FTell(); FSeek(16); uchar remote; FSeek(saved); uchar next; i++;} uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.fields[0].children.last().unwrap().offset, 2);
    assert_eq!(view.reads(), [(16, 1), (0, 1), (16, 1), (1, 1), (2, 1)]);
}

#[test]
fn infinite_and_invalid_conditions_or_steps_stop_without_reading_following_fields() {
    for source in [
        "while(1){} uchar tail;",
        "for(;;){} uchar tail;",
        "local uint i=0; while(1/i){i++;} uchar tail;",
        "for(local uchar i=255;i>0;i++){ } uchar tail;",
    ] {
        let view = Trace::new(&[0; 32]);
        let (_, parsed) = parse(&view, source, ByteOrder::Little);
        assert_eq!(
            parsed.status,
            FieldStatus::Invalid,
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert!(view.reads().is_empty());
    }
}
