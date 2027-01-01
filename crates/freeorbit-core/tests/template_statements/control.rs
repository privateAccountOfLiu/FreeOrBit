use super::*;

fn flow(continuing: bool) -> Value {
    field(
        "flow",
        json!({"type":if continuing{"continue"}else{"break"}}),
    )
}
fn loop_node(body: Value, step: Option<Value>, post_test: bool) -> Value {
    let mut kind = json!({"type":"loop","condition":value("1"),"max_iterations":3,"item":body,"post_test":post_test});
    if let Some(step) = step {
        kind["step"] = step;
    }
    field("walk", kind)
}
fn template(fields: Vec<Value>) -> TemplateDocument {
    serde_json::from_value(json!({"schema_version":1,"id":"flow","name":"Flow","fields":fields}))
        .unwrap()
}

#[test]
fn compile_rejects_unbound_control_and_transfers_across_storage_boundaries() {
    for body in [
        flow(false),
        sequence("outside", vec![flow(true)]),
        loop_node(
            field(
                "block",
                json!({"type":"struct","size":1,"fields":[flow(false)]}),
            ),
            None,
            false,
        ),
        loop_node(
            field(
                "records",
                json!({"type":"repeat_records","max_count":1,"count":1,"item":sequence("row",vec![flow(true),scalar("byte","u8")])}),
            ),
            None,
            false,
        ),
    ] {
        assert!(compile_template(template(vec![body])).is_err());
    }
}

#[test]
fn break_is_zero_storage_and_skips_both_step_and_post_condition_at_exact_budget() {
    for (post_test, nodes) in [(false, 4), (true, 3)] {
        let view = Trace::new(16);
        let mut node = loop_node(
            sequence("body", vec![flow(false), scalar("never", "u8")]),
            Some(sequence("step", vec![scalar("never", "u8")])),
            post_test,
        );
        if post_test {
            node["kind"]["condition"] = value("1/0");
        }
        let request = TemplateParseRequest {
            template: template(vec![node]),
            limits: ParseLimits {
                max_nodes: nodes,
                ..Default::default()
            },
        };
        let analysis = parse_document_with_template_request(&view, &request).unwrap();
        assert_eq!(
            analysis.status,
            FieldStatus::Complete,
            "{:?}",
            analysis.diagnostics
        );
        assert_eq!(analysis.fields[0].size, 0);
        assert_eq!(analysis.fields[0].children.len(), 1);
        assert!(analysis.fields[0].children[0].children.is_empty());
        assert!(view.reads.lock().unwrap().is_empty());
    }
}

#[test]
fn continue_has_a_debug_event_but_no_editable_byte_row_and_reaches_step() {
    let view = Trace::new(16);
    let mut increment = named("n", "u8");
    increment["expr"] = json!("$raw+1");
    let mut node = loop_node(
        sequence("body", vec![flow(true), scalar("never", "u8")]),
        Some(sequence("step", vec![assign("increment", "n", increment)])),
        false,
    );
    let mut condition = named("n", "u8");
    condition["expr"] = json!("$raw<2");
    node["kind"]["condition"] = condition;
    let request = TemplateParseRequest {
        template: template(vec![sequence(
            "root",
            vec![local("n", "u8", value("0")), node, scalar("tail", "u8")],
        )]),
        limits: ParseLimits::default(),
    };
    let mut pauses = Vec::new();
    let mut on_pause = |s: TemplateDebugState| {
        pauses.push(s);
        Ok(TemplateDebugCommand::Continue)
    };
    let options = TemplateDebugOptions {
        pause_on_entry: false,
        breakpoints: vec!["root.tail".into()],
    };
    let a = debug_document_with_template_request(
        &view,
        &request,
        None,
        TemplateDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut on_pause,
        },
    )
    .unwrap();
    assert_eq!(a.status, FieldStatus::Complete, "{:?}", a.diagnostics);
    let events = pauses[0]
        .observed
        .iter()
        .filter(|f| f.kind == "continue")
        .collect::<Vec<_>>();
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|f| f.size == 0));
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
}

#[test]
fn post_test_iteration_limits_still_fail_if_condition_remains_true() {
    let view = Trace::new(16);
    let a = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                loop_node(sequence("body", vec![flow(true)]), None, true),
                scalar("never", "u8"),
            ],
        )],
    );
    assert_eq!(a.status, FieldStatus::Invalid);
    assert!(
        a.diagnostics
            .iter()
            .any(|d| d.message.contains("iteration limit"))
    );
    assert!(view.reads.lock().unwrap().is_empty());
}
