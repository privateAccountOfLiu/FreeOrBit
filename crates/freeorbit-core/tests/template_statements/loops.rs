use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

fn loop_field(maximum: u64, condition: Value, item: Value, step: Option<Value>) -> Value {
    let mut kind =
        json!({"type":"loop","condition":condition,"max_iterations":maximum,"item":item});
    if let Some(step) = step {
        kind["step"] = step;
    }
    field("walk", kind)
}
fn program(maximum: u64) -> TemplateParseRequest {
    let mut more = named("n", "u8");
    more["expr"] = json!("$raw < 3");
    let mut increment = named("n", "u8");
    increment["expr"] = json!("$raw+1");
    TemplateParseRequest {
        template: serde_json::from_value(json!({"schema_version":1,"id":"loop","name":"Loop",
        "fields":[sequence("root",vec![local("n","u8",value("0")),
            loop_field(maximum,more,sequence("body",vec![scalar("byte","u8")]),
                Some(sequence("step",vec![assign("set","n",increment)])))])]}))
        .unwrap(),
        limits: ParseLimits::default(),
    }
}

#[test]
fn exact_iteration_bound_checks_termination_and_zero_iteration_loops_skip_body_io() {
    let view = Trace::new(32);
    let parsed = parse_document_with_template_request(&view, &program(3)).unwrap();
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1), (1, 1), (2, 1)]);
    let loop_node = &parsed.fields[0].children[0];
    assert_eq!((loop_node.size, loop_node.children.len()), (3, 3));
    let view = Trace::new(32);
    let parsed = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                loop_field(1, value("0"), scalar("unused", "u8"), None),
                scalar("tail", "u8"),
            ],
        )],
    );
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
}

#[test]
fn caller_repeat_and_node_budgets_are_cumulative_including_condition_tests() {
    for (limit, reads) in [(2, 2), (3, 3)] {
        let view = Trace::new(32);
        let mut request = program(3);
        request.limits.max_repeat = limit;
        let parsed = parse_document_with_template_request(&view, &request).unwrap();
        assert_eq!(
            parsed.status,
            if limit == 3 {
                FieldStatus::Complete
            } else {
                FieldStatus::Invalid
            }
        );
        assert_eq!(view.reads.lock().unwrap().len(), reads);
    }
    for (max_nodes, expected) in [(18, FieldStatus::Invalid), (19, FieldStatus::Complete)] {
        let view = Trace::new(32);
        let mut request = program(3);
        request.limits.max_nodes = max_nodes;
        let parsed = parse_document_with_template_request(&view, &request).unwrap();
        assert_eq!(
            parsed.status, expected,
            "nodes {max_nodes}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(view.reads.lock().unwrap().len(), 3);
    }
}

#[test]
fn loop_storage_reads_and_cursor_seeks_stay_inside_a_fixed_parent() {
    let view = Trace::new(32);
    let parsed = parse(
        &view,
        vec![field(
            "frame",
            json!({"type":"struct","size":2,"fields":[
                sequence("body",vec![loop_field(4,value("1"),sequence("item",vec![scalar("data","u8")]),None)])
            ]}),
        )],
    );
    assert_ne!(parsed.status, FieldStatus::Complete);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1), (1, 1)]);
}

#[test]
fn indexed_body_breakpoints_can_cancel_a_loop_without_publishing_partial_results() {
    let view = Trace::new(32);
    let cancelled = AtomicBool::new(false);
    let mut pauses = 0;
    let mut on_pause = |_: TemplateDebugState| {
        pauses += 1;
        if pauses == 3 {
            cancelled.store(true, Ordering::Relaxed);
        }
        Ok(TemplateDebugCommand::Continue)
    };
    let options = TemplateDebugOptions {
        pause_on_entry: false,
        breakpoints: vec!["root.walk[*]".into()],
    };
    let result = debug_document_with_template_request(
        &view,
        &program(3),
        Some(&cancelled),
        TemplateDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut on_pause,
        },
    );
    assert!(matches!(result, Err(TemplateError::Cancelled)));
    assert_eq!(pauses, 3);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1), (1, 1)]);
}
