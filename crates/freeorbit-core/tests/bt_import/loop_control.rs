use super::*;

#[test]
fn continue_runs_for_step_and_break_skips_it_before_following_bytes() {
    let bytes = [5, 0, 2, 255, 238, 10, 11, 12, 13, 14, 15, 16];
    let view = Trace::new(&bytes);
    let (_, analysis) = parse(
        &view,
        include_str!("../../../../examples/bt-import/controlled-loops.bt"),
        ByteOrder::Little,
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(view.reads(), [(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)]);
    assert_eq!(
        (
            analysis.paged_arrays["layout.payload"].offset,
            analysis.paged_arrays["layout.payload"].count
        ),
        (5, 7)
    );
    let nodes = &analysis.fields[0].children;
    assert!(nodes.iter().any(|f| f.name.starts_with("for loop (line")));
    assert!(
        nodes
            .iter()
            .any(|f| f.name.starts_with("do-while loop (line"))
    );
    assert!(
        nodes
            .iter()
            .filter(|f| f.r#type == "loop")
            .all(|f| f.children[0].name.starts_with("[0]"))
    );
}

#[test]
fn nested_loop_breaks_do_not_escape_and_switch_breaks_keep_their_existing_target() {
    for source in [
        "local uint sum=0; for(local uint i=0;i<3;i++){for(local uint j=0;j<3;j++){sum++;break;sum+=100;} sum++;} uchar data[sum];",
        "local uint sum=0; for(local uint i=0;i<3;i++){switch(i){case 0: sum+=2; break;default: sum+=2;break;}} uchar data[sum];",
    ] {
        let view = Trace::new(&[0; 16]);
        let (_, a) = parse(&view, source, ByteOrder::Little);
        assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
        assert_eq!(a.paged_arrays["layout.data"].count, 6);
        assert!(view.reads().is_empty());
    }
}

#[test]
fn continue_inside_switch_reaches_outer_step_and_inner_switch_loop_can_break() {
    let view = Trace::new(&[0; 16]);
    let (_, a) = parse(
        &view,
        "local uint sum=0; for(local uint i=0;i<3;i++){switch(i){case 0:continue; default:sum++;break;}sum++;} switch(sum){case 4:while(1){sum++;break;}break;default:break;} uchar data[sum];",
        ByteOrder::Little,
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    assert_eq!(a.paged_arrays["layout.data"].count, 5);
}

#[test]
fn do_while_runs_once_when_false_and_break_bypasses_invalid_post_condition() {
    for (source, count) in [
        ("local uint n=0; do{n++;}while(0); uchar data[n];", 1),
        (
            "local uint n=0; do{n++;continue;n+=100;}while(n<3); uchar data[n];",
            3,
        ),
        (
            "local uint n=0; do{n++;break;n+=100;}while(1/0); uchar data[n];",
            1,
        ),
        ("local uint n=0; while(1){n++;break;} uchar data[n];", 1),
    ] {
        let view = Trace::new(&[0; 16]);
        let (_, a) = parse(&view, source, ByteOrder::Little);
        assert_eq!(
            a.status,
            FieldStatus::Complete,
            "{source}: {:?}",
            a.diagnostics
        );
        assert_eq!(a.paged_arrays["layout.data"].count, count);
        assert!(view.reads().is_empty());
    }
}

#[test]
fn control_returns_the_stream_cursor_not_the_distant_observation_envelope() {
    let view = Trace::new(&[0; 32]);
    let (_, a) = parse(
        &view,
        "local uint i=0; do{local int64 saved=FTell(); FSeek(16); uchar remote; FSeek(saved); uchar next; i++; if(i==1)continue;break;}while(i<3); uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    assert_eq!(a.fields[0].children.last().unwrap().offset, 2);
    assert_eq!(view.reads(), [(16, 1), (0, 1), (16, 1), (1, 1), (2, 1)]);
}

#[test]
fn unsafe_or_unbound_transfers_are_not_silently_retargeted() {
    for (source, reason) in [
        ("break; uchar x;", "enclosing loop"),
        ("continue; uchar x;", "enclosing loop"),
        ("while(1){struct {break;} row;}", "struct-specific break"),
        (
            "local uint i=0;while(i<2){switch(i){default:if(i==0)break;break;}i++;}",
            "switch break",
        ),
        ("do{}while(0)", "expected `;`"),
    ] {
        let error = import_bt_template(source, "invalid", ByteOrder::Little)
            .unwrap_err()
            .to_string();
        assert!(error.contains(reason), "{source}: {error}");
    }
}
