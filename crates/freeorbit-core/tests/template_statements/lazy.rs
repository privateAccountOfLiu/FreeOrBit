use super::*;
fn input(expr: &str) -> Value {
    let mut source = value(expr);
    source["sources"] = json!({"probe":{"at":99,"dtype":"u8"}});
    source
}
#[test]
fn skipped_inputs_are_not_read_or_resolved_and_selected_values_control_the_cursor() {
    for (expr, target) in [
        ("0 && $probe", 0),
        ("1 || $probe", 1),
        ("0 ? $probe : 2", 2),
        ("1 ? 3 : $probe", 3),
    ] {
        let view = Trace::new(8);
        let a = parse(
            &view,
            vec![sequence(
                "root",
                vec![
                    local("n", "u8", input(expr)),
                    seek(named("n", "u8"), false),
                    scalar("tail", "u8"),
                ],
            )],
        );
        assert_eq!(
            a.status,
            FieldStatus::Complete,
            "{expr}: {:?}",
            a.diagnostics
        );
        assert_eq!(*view.reads.lock().unwrap(), [(target, 1)]);
    }
    let view = Trace::new(8);
    let mut source = named("missing", "u8");
    source["expr"] = json!("0 && $raw");
    let a = parse(
        &view,
        vec![sequence(
            "root",
            vec![local("n", "u8", source), scalar("tail", "u8")],
        )],
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
}
#[test]
fn chosen_input_faults_keep_their_status_and_never_fall_back_to_other_io() {
    for source in [input("1 && $probe"), {
        let mut v = named("missing", "u8");
        v["expr"] = json!("1 && $raw");
        v
    }] {
        let view = Trace::new(8);
        let a = parse(
            &view,
            vec![sequence(
                "root",
                vec![local("n", "u8", source), scalar("tail", "u8")],
            )],
        );
        assert_ne!(a.status, FieldStatus::Complete);
        assert!(view.reads.lock().unwrap().is_empty());
    }
}
#[test]
fn lazy_inputs_are_cached_per_expression_and_old_eager_inputs_keep_their_read_contract() {
    for (expr, target) in [("1 && ($probe+$probe)", 1), ("0", 0)] {
        let mut source = input(expr);
        source["sources"]["probe"]["at"] = json!(4);
        let view = Trace::new(8);
        let a = parse(
            &view,
            vec![sequence(
                "root",
                vec![
                    local("n", "u8", source),
                    seek(named("n", "u8"), false),
                    scalar("tail", "u8"),
                ],
            )],
        );
        assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
        assert_eq!(*view.reads.lock().unwrap(), [(4, 1), (target, 1)]);
    }
}
#[test]
fn guarded_sources_do_not_inflate_storage_envelopes_but_active_reads_remain_fenced() {
    for (expr, complete) in [("0 && $probe", true), ("1 && $probe", false)] {
        let view = Trace::new(8);
        let a = parse(
            &view,
            vec![field(
                "frame",
                json!({"type":"struct","size":1,"fields":[
                    sequence("body",vec![local("n","u8",input(expr)),scalar("tail","u8")])
                ]}),
            )],
        );
        assert_eq!(
            a.status == FieldStatus::Complete,
            complete,
            "{:?}",
            a.diagnostics
        );
        assert_eq!(view.reads.lock().unwrap().len(), usize::from(complete));
    }
}
#[test]
fn compound_if_selects_one_branch_and_preserves_restored_cursors_and_break_scope() {
    let view = Trace::new(32);
    let mut back = seek(value("0"), false);
    back["id"] = json!("back");
    let conditional = field(
        "choice",
        json!({"type":"if","condition":input("1 || $probe"),
        "then":sequence("then",vec![seek(value("16"),false),scalar("remote","u8"),back]),
        "otherwise":sequence("else",vec![scalar("unreachable","u8")])}),
    );
    let a = parse(
        &view,
        vec![sequence("root", vec![conditional, scalar("tail", "u8")])],
    );
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    assert_eq!(*view.reads.lock().unwrap(), [(16, 1), (0, 1)]);
    assert_eq!(a.fields[0].children[1].offset, 0);
}
