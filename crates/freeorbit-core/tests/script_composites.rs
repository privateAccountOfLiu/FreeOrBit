use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::AtomicBool},
};

fn doc() -> Document {
    Document::new(Arc::new(MemorySource::new(vec![1, 2, 3, 4, 5, 6, 7, 8])))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: BTreeMap::new(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&doc(), &request(source), None)
}
fn text(value: &str) -> ScriptValue {
    ScriptValue::Text {
        value: value.into(),
    }
}
fn array(values: Vec<ScriptValue>) -> ScriptValue {
    ScriptValue::Array { values }
}
fn record(fields: &[(&str, ScriptValue)]) -> ScriptValue {
    ScriptValue::Record {
        fields: fields
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect(),
    }
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "composites.bin".into(),
        source_generation: doc.source_generation(),
    }
}
fn debug(
    req: &ScriptRequest,
    mut pause: impl FnMut(ScriptDebugState) -> ScriptDebugCommand,
) -> Result<ScriptExecution, ScriptError> {
    let document = doc();
    let environment =
        ScriptEnvironment::capture(&document, metadata(&document), ScriptPermissions::DESKTOP);
    let mut callback = |state| Ok(pause(state));
    debug_script_with_progress_in_environment(
        &document,
        req,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut callback,
        },
        |_, _| {},
    )
}

#[test]
fn nested_literals_member_and_index_access_preserve_value_types() {
    let result = run("let player {name: \"猫\", items: [{id: 10, count: -2}, {id: 20, count: 3}], flags: bytes([1, 2, 255])}\nlet first $player.items[0].count\nlet label $player[\"name\"][0]\nlet byte $player.flags[2]\nlet index 1\nlet next $player.items[$index].id\npublish_value player $player").unwrap();
    assert_eq!(result.values["first"], ScriptValue::Signed { value: -2 });
    assert_eq!(result.values["label"], text("猫"));
    assert_eq!(result.variables["byte"], 255);
    assert_eq!(result.variables["next"], 20);
    assert!(
        matches!(&result.results[0].value, ScriptResultValue::Value { value: ScriptValue::Record { fields } } if fields["name"] == text("猫"))
    );
}

#[test]
fn builtin_constructors_match_literals_including_empty_and_unicode_keys() {
    let result = run("let a array(1, -2, {label: \"猫\"})\nlet b [1, -2, record(\"label\", \"猫\")]\nif_eq $a $b\nlet equal 1\nendif\nlet empty array()\nlet r record()\nlet keyed {\"中文 键\": 7}\nlet n $keyed[\"中文 键\"]").unwrap();
    assert_eq!(result.variables["equal"], 1);
    assert_eq!(result.values["empty"], array(vec![]));
    assert_eq!(result.values["r"], record(&[]));
    assert_eq!(result.variables["n"], 7);
}

#[test]
fn constructors_support_more_than_eight_items_without_changing_function_arity() {
    let source = format!(
        "let a array({})\nlet n len($a)",
        (0..50).map(|n| n.to_string()).collect::<Vec<_>>().join(",")
    );
    assert_eq!(run(&source).unwrap().variables["n"], 50);
    assert!(run("function f a b c d e f g h i\nendfunction").is_err());
}

#[test]
fn immutable_updates_append_concat_slice_and_keys_leave_originals_unchanged() {
    let result = run("let a [1, 2]\nlet b append($a, {label: \"x\"})\nlet c set($b, 0, 9)\nlet d $c + [4, 5]\nlet slice slice($d, 1, 2)\nlet old {b: 2, a: 1}\nlet new set($old, \"c\", 3)\nlet keys keys($new)\nlet exists has($old, \"c\")\nlet answer get($new, \"c\")").unwrap();
    assert_eq!(result.values["a"], array(vec![1.into(), 2.into()]));
    assert_eq!(
        result.values["slice"],
        array(vec![2.into(), record(&[("label", text("x"))])])
    );
    assert_eq!(
        result.values["keys"],
        array(vec![text("a"), text("b"), text("c")])
    );
    assert_eq!(result.variables["exists"], 0);
    assert_eq!(result.variables["answer"], 3);
    assert!(
        matches!(&result.values["old"], ScriptValue::Record { fields } if !fields.contains_key("c"))
    );
}

#[test]
fn postfix_access_has_higher_precedence_than_unary_and_binary_operators() {
    let result =
        run("let n -[2,3][0] + ({base: 4}).base * 2\nlet v array({x: [1,2]})[0].x[1]").unwrap();
    assert_eq!(result.values["n"], ScriptValue::Signed { value: 6 });
    assert_eq!(result.variables["v"], 2);
}

#[test]
fn functions_take_and_return_composite_values_with_isolated_by_value_updates() {
    let result = run("function improve entry\nlet changed set($entry, \"count\", $entry.count+1)\nreturn {entry: $changed, items: [$entry, $changed]}\nendfunction\nlet original {count: 2}\ncall result improve $original\nlet count $result.entry.count\nlet old_count $original.count").unwrap();
    assert_eq!(result.variables["count"], 3);
    assert_eq!(result.variables["old_count"], 2);
    assert!(!result.values.contains_key("changed"));
}

#[test]
fn grouped_literals_are_single_function_and_condition_arguments() {
    let result = run("function f data count\nreturn $data.items[$count].id\nendfunction\ncall result f {items: [{id: 1}, {id: 9}]} 1\nif_eq [1, {x: 2}] array(1, {x: 2})\nlet equal 1\nendif").unwrap();
    assert_eq!(result.variables["result"], 9);
    assert_eq!(result.variables["equal"], 1);
}

#[test]
fn imported_functions_share_composite_semantics_and_file_debug_locations() {
    let mut req = request(
        "import \"lib.fobscript\"\ncall result process {score: -1, name: \"猫\"}\npublish_value result $result",
    );
    req.modules.insert(
        "lib.fobscript".into(),
        "function process value\nreturn [$value, set($value, \"score\", 3)]\nendfunction".into(),
    );
    let mut states = Vec::new();
    debug(&req, |state| {
        states.push(state);
        ScriptDebugCommand::Step
    })
    .unwrap();
    let state = states
        .iter()
        .find(|state| state.source.as_deref() == Some("lib.fobscript"))
        .unwrap();
    assert_eq!(state.line, 2);
    assert_eq!(
        state.evaluate_value_watch("$value.score").unwrap(),
        ScriptValue::Signed { value: -1 }
    );
    assert_eq!(
        state.evaluate_frame_value_watch(1, "$value.name").unwrap(),
        text("猫")
    );
}

#[test]
fn enum_constants_keep_legacy_resolution_when_a_local_record_has_the_same_name() {
    let result = run("enum State i8\nmember Error -1\nendenum\nlet State {Error: 99}\nlet constant $State.Error\nlet field $State[\"Error\"]\nlet grouped ($State).Error").unwrap();
    assert_eq!(result.values["constant"], ScriptValue::Signed { value: -1 });
    assert_eq!(result.variables["field"], 99);
    assert_eq!(result.variables["grouped"], 99);
}

#[test]
fn composite_equality_is_structural_numeric_and_deterministic_not_ordering() {
    let result = run("if_eq {a: [1,-2], b: \"x\"} {b: \"x\", a: [i64(1),-2]}\nlet equal 1\nendif\nif_ne [1] [\"1\"]\nlet different 1\nendif").unwrap();
    assert_eq!(result.variables["equal"], 1);
    assert_eq!(result.variables["different"], 1);
    assert!(run("if_lt [1] [2]\nendif").is_err());
}

#[test]
fn text_index_counts_unicode_scalars_and_byte_indices_remain_unsigned() {
    let result = run("let label \"猫🐈e\"\nlet middle $label[1]\nlet last at($label,2)\nlet data bytes([255])\nlet byte at($data,0)\nlet length len($label)\nlet chars chars($label)").unwrap();
    assert_eq!(result.values["middle"], text("🐈"));
    assert_eq!(result.values["last"], text("e"));
    assert_eq!(result.variables["byte"], 255);
    assert_eq!(result.variables["length"], 8);
    assert_eq!(result.variables["chars"], 3);
}

#[test]
fn invalid_constructors_keys_ranges_and_groups_never_silently_coerce() {
    for source in [
        "let v {x: 1, x: 2}",
        "let v record(\"x\",1,\"x\",2)",
        "let v record(1,2)",
        "let v record(\"x\")",
        "let v {\"\":1}",
        "let v {\"a\\n\":1}",
        "let v [1,]",
        "let v {x:1,}",
        "let v [1)[0]",
        "let v [1][-1]",
        "let v [1][2]",
        "let v [1][\"0\"]",
        "let v {x:1}[0]",
        "let v {x:1}.missing",
        "let v bytes([256])",
        "let v bytes([-1])",
        "let v append({},1)",
        "let v set([1],3,0)",
        "let v text([1])",
    ] {
        assert!(run(source).is_err(), "accepted {source}");
    }
}

#[test]
fn json_roundtrip_preserves_u64_signed_float_nan_text_bytes_and_collections() {
    let source = "let maximum 18446744073709551615\nlet value {u: $maximum, i: -2, f: 1.5, t: \"猫\", b: bytes([0,255]), a: []}\nlet encoded json($value)\nlet decoded from_json($encoded)\npublish_value value $decoded\nmessage_value $decoded";
    let result = run(source).unwrap();
    assert_eq!(result.values["value"], result.values["decoded"]);
    let decoded = load_script_value_json(&result.output).unwrap();
    assert_eq!(decoded, result.values["value"]);
    let nan = load_script_value_json(r#"{"type":"float","value":"NaN"}"#).unwrap();
    assert!(matches!(nan, ScriptValue::Float { value } if value == "NaN"));
    let plan: ScriptPlan =
        serde_json::from_str(&serde_json::to_string(&result.plan()).unwrap()).unwrap();
    assert_eq!(plan.values, result.values);
    assert_eq!(plan.results, result.results);
}

#[test]
fn value_json_loader_rejects_duplicate_keys_wrong_tags_bad_floats_and_oversize_data() {
    for json in [
        r#"{"type":"record","fields":{"x":{"type":"unsigned","value":1},"x":{"type":"unsigned","value":2}}}"#,
        r#"{"type":"array","values":[1]}"#,
        r#"{"type":"record","fields":{},"write":true}"#,
        r#"{"type":"float","value":"wrong"}"#,
    ] {
        assert!(load_script_value_json(json).is_err(), "accepted {json}");
    }
    assert!(load_script_value_json(&"x".repeat(MAX_SCRIPT_VALUE_JSON_BYTES + 1)).is_err());
}

#[test]
fn composite_depth_limit_is_not_bypassed_by_building_one_level_per_statement() {
    let result = run("let value []\nrepeat 31\nlet value [$value]\nendrepeat").unwrap();
    assert!(result.values["value"].validate().is_ok());
    assert!(
        run("let value []\nrepeat 32\nlet value [$value]\nendrepeat")
            .unwrap_err()
            .to_string()
            .contains("32 value levels")
    );
    let mut nested = array(vec![]);
    for _ in 0..40 {
        nested = array(vec![nested]);
    }
    assert!(nested.validate().is_err());
    assert!(load_script_value_json(&serde_json::to_string(&nested).unwrap()).is_err());
}

#[test]
fn recursive_item_limit_counts_descendants_not_only_container_length() {
    let result = run("let value []\nrepeat 1024 index\nlet value append($value,$index)\nendrepeat");
    // The statement budget stays shared; use literals to exercise item limits.
    assert!(matches!(result, Err(ScriptError::StatementLimit { .. })));
    let mut value = array(vec![0.into(); 1024]);
    assert!(value.validate().is_ok());
    value = array(vec![value]);
    assert!(value.validate().is_err());
}

#[test]
fn metadata_storage_is_charged_even_for_empty_values_and_long_record_keys() {
    let fields = (0..500)
        .map(|i| (format!("{i:03}{}", "x".repeat(100)), text("")))
        .collect();
    let value = ScriptValue::Record { fields };
    assert!(value.validate().is_err());
    assert!(run("let value {}\nrepeat 300 index\nlet value set($value,text($index)+\"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\",\"\")\nendrepeat").is_err());
}

#[test]
fn active_and_suspended_composite_scopes_share_the_retained_local_budget() {
    let payload = "x".repeat(35_000);
    let source = format!(
        "function f value\nreturn $value\nendfunction\nlet original {{text: \"{payload}\"}}\ncall result f $original"
    );
    assert!(matches!(
        run(&source),
        Err(ScriptError::ValueBytesLimit { .. })
    ));
}

#[test]
fn replacing_locals_and_returning_scopes_release_composite_storage() {
    let source = format!(
        "function f value\nreturn $value.text\nendfunction\nrepeat 20\nlet original {{text: \"{}\"}}\ncall result f $original\nlet original {{}}\nlet result \"\"\nendrepeat",
        "x".repeat(15_000)
    );
    assert!(run(&source).is_ok());
}

#[test]
fn published_composite_outputs_share_the_existing_result_storage_budget() {
    let payload = "x".repeat(25_000);
    let source = format!(
        "let value {{text: \"{payload}\"}}\npublish_value first $value\npublish_value second $value\npublish_value third $value"
    );
    assert!(matches!(
        run(&source),
        Err(ScriptError::ResultBytesLimit { .. })
    ));
}

#[test]
fn expression_work_limits_charge_composite_clones_and_updates() {
    let source = format!(
        "let value {{text: \"{}\"}}\nlet result array({})",
        "x".repeat(60_000),
        vec!["$value"; 20].join(",")
    );
    assert!(
        run(&source)
            .unwrap_err()
            .to_string()
            .contains("work exceeds 1 MiB")
    );
}

#[test]
fn compact_previews_are_character_bounded_escaped_and_do_not_render_entire_trees() {
    let value = record(&[
        ("long", text(&"\n猫🐈".repeat(1000))),
        ("items", array(vec![7.into(); 100])),
    ]);
    for max in [0, 1, 8, 80, 120] {
        let preview = value.preview(max);
        assert!(preview.chars().count() <= max);
        assert!(!preview.contains('\n'));
    }
    assert!(value.preview(120).ends_with('…'));
}

#[test]
fn malformed_observed_watch_values_are_rejected_before_cloning() {
    let mut state = None;
    debug(&request("let value {x: [1,2]}\nmessage ok"), |value| {
        if value.line == 2 {
            state = Some(value);
        }
        ScriptDebugCommand::Step
    })
    .unwrap();
    let mut state = state.unwrap();
    assert_eq!(state.evaluate_value_watch("$value.x[1]").unwrap(), 2.into());
    let mut bad = array(vec![]);
    for _ in 0..40 {
        bad = array(vec![bad]);
    }
    state.values.insert("value".into(), bad);
    assert!(state.evaluate_value_watch("$value").is_err());
}

#[test]
fn selected_frame_watches_observe_caller_and_callee_composites_without_editing() {
    let mut states = Vec::new();
    let result = debug(&request("function f entry\nlet entry set($entry,\"count\",9)\nreturn $entry\nendfunction\nlet original {count:2}\ncall result f $original"), |state| { states.push(state); ScriptDebugCommand::Step }).unwrap();
    let state = states.iter().find(|state| state.line == 3).unwrap();
    assert_eq!(
        state
            .evaluate_frame_value_watch(0, "$original.count")
            .unwrap(),
        2.into()
    );
    assert_eq!(
        state.evaluate_frame_value_watch(1, "$entry.count").unwrap(),
        9.into()
    );
    assert!(result.planned_edits().is_empty());
}

#[test]
fn byte_conversion_and_composite_field_writes_are_atomic_one_undo() {
    let mut document = doc();
    let result = execute_script_request(&document,&request("let entry {bytes:[9,8], score:-2}\nwrite_value_bytes 0 bytes($entry.bytes)\nwrite_i16le 2 $entry.score"),None).unwrap();
    assert_eq!(document.read(0, 4).unwrap(), [1, 2, 3, 4]);
    apply_script_execution(&mut document, &result).unwrap();
    assert_eq!(document.read(0, 4).unwrap(), [9, 8, 254, 255]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 4).unwrap(), [1, 2, 3, 4]);
    assert!(!document.can_undo());
}

#[test]
fn failed_composite_operations_never_commit_preceding_overlay_edits() {
    let document = doc();
    assert!(
        execute_script_request(&document, &request("write 0 FF\nlet value [1][99]"), None).is_err()
    );
    assert_eq!(document.read(0, 1).unwrap(), [1]);
}

#[test]
fn read_only_structured_analysis_returns_composites_but_rejects_writes() {
    let document = doc();
    let req = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::RunScript(request(
            "let value {items:[1,2]}\npublish_value value $value",
        )),
    };
    let result = execute_structured_analysis(&document, metadata(&document), &req, None).unwrap();
    assert!(
        matches!(result,StructuredAnalysisResult::Script(plan) if matches!(&plan.values["value"],ScriptValue::Record {..}))
    );
    let req = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::RunScript(request(
            "let value {bytes:[1,2]}\nwrite_value_bytes 0 bytes($value.bytes)",
        )),
    };
    assert!(execute_structured_analysis(&document, metadata(&document), &req, None).is_err());
}

#[test]
fn legacy_scalar_json_values_and_template_integer_semantics_are_unchanged() {
    assert_eq!(
        load_script_value_json(r#"{"type":"unsigned","value":7}"#).unwrap(),
        7.into()
    );
    assert!(load_script_value_json(r#"{"type":"text","value":"猫"}"#).is_ok());
    let mut template: serde_json::Value =
        serde_json::from_str(include_str!("../../../templates/expression-source.json")).unwrap();
    assert!(load_template_json(&template.to_string()).is_ok());
    template["fields"][0]["kind"]["fields"][2]["kind"]["length_from"]["expr"] = "[1][0]".into();
    assert!(load_template_json(&template.to_string()).is_err());
}

#[test]
fn external_composite_record_example_preserves_binary_field_observations() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        2, 0x34, 0x12, 0xfe, 0x78, 0x56, 5,
    ])));
    let result = execute_script_request(
        &document,
        &request(include_str!(
            "../../../examples/scripts/composite-records.fobscript"
        )),
        None,
    )
    .unwrap();
    let ScriptValue::Array { values } = &result.values["records"] else {
        panic!("records array");
    };
    assert_eq!(values.len(), 2);
    assert_eq!(
        values[0],
        record(&[
            ("id", 0x1234.into()),
            ("count", ScriptValue::Signed { value: -2 }),
            ("index", 0.into())
        ])
    );
    assert_eq!(result.cursor, 7);
    assert_eq!(result.results.len(), 2);
    assert!(!result.structure.is_empty());
    assert!(result.planned_edits().is_empty());
}

#[test]
fn cancellations_and_document_revision_staleness_still_guard_composite_plans() {
    let mut document = doc();
    let req = request("let value {bytes:[9]}\nwrite_value_bytes 0 bytes($value.bytes)");
    assert!(matches!(
        execute_script_request(&document, &req, Some(&AtomicBool::new(true))),
        Err(ScriptError::Cancelled)
    ));
    let result = execute_script_request(&document, &req, None).unwrap();
    document.overwrite(1, &[99]).unwrap();
    assert!(matches!(
        apply_script_execution(&mut document, &result),
        Err(ScriptError::StaleDocument)
    ));
    assert_eq!(document.read(0, 1).unwrap(), [1]);
}
