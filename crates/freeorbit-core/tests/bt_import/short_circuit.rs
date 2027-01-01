use super::*;
#[test]
fn compound_if_and_ternary_locals_use_guarded_arithmetic_and_exact_byte_positions() {
    for (divisor, count, marker) in [(0, 2, 4), (10, 1, 3)] {
        let bytes = [divisor, 5, 10, 11, 238];
        let view = Trace::new(&bytes);
        let (_, a) = parse(
            &view,
            include_str!("../../../../examples/bt-import/short-circuit.bt"),
            ByteOrder::Little,
        );
        assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
        assert_eq!(
            (
                a.paged_arrays["layout.payload"].offset,
                a.paged_arrays["layout.payload"].count
            ),
            (2, count)
        );
        assert_eq!(a.fields[0].children.last().unwrap().offset, marker);
        assert_eq!(view.reads(), [(0, 1), (1, 1), (marker, 1)]);
        let label = if divisor == 0 { "fallback" } else { "accepted" };
        assert!(
            a.fields[0].children[1].children[0]
                .children
                .iter()
                .any(|f| f.name == label)
        );
    }
}
#[test]
fn short_conditions_work_in_loops_and_continue_branches_without_unguarded_division() {
    let view = Trace::new(&[0; 16]);
    let (_, a) = parse(
        &view,
        "local int d=0; local uint n=0; while(n<3 && (d==0 || 10/d>2)){n++;if(n<3 && (d==0 || 10/d>2))continue;break;} uchar data[d ? 10/d : n];",
        ByteOrder::Little,
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    assert_eq!(a.paged_arrays["layout.data"].count, 3);
    assert!(view.reads().is_empty());
}
#[test]
fn selected_faults_and_malformed_dead_branches_fail_explicitly() {
    let view = Trace::new(&[0; 16]);
    let (_, a) = parse(
        &view,
        "local uint n=0; if(n==0 && 1/n){uchar data;} uchar tail;",
        ByteOrder::Little,
    );
    assert_eq!(a.status, FieldStatus::Invalid);
    assert!(view.reads().is_empty());
    for source in [
        "local uint n=0; if(n || External()){uchar data;}",
        "local uint n=0; uchar data[n ? 1 : (2+)];",
    ] {
        assert!(import_bt_template(source, "invalid", ByteOrder::Little).is_err());
    }
}
