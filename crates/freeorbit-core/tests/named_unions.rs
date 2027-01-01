use freeorbit_core::*;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

const DECL: &str = "typedef Value Payload\narray_type Bytes u8 4\nrecord_type Pair\nmember left u16le\nmember right u16be\nendrecord\nunion_type Payload\nmember pair Pair\nmember bits u32le\nmember bytes Bytes\nmember byte u8\nendunion\nrecord_type Packet\nmember tag u8\nmember payload Value\nmember tail u16be\nendrecord\narray_type Rows Value 2\n";
fn definitions() -> BTreeMap<String, NamedTypeDefinition> {
    serde_json::from_value(json!({
        "Value":{"kind":"alias","target":"Payload"},
        "Bytes":{"kind":"array","element":"u8","count":4},
        "Pair":{"kind":"record","fields":[{"name":"left","type":"u16le"},{"name":"right","type":"u16be"}]},
        "Payload":{"kind":"union","fields":[{"name":"pair","type":"Pair"},{"name":"bits","type":"u32le"},{"name":"bytes","type":"Bytes"},{"name":"byte","type":"u8"}]},
        "Packet":{"kind":"record","fields":[{"name":"tag","type":"u8"},{"name":"payload","type":"Value"},{"name":"tail","type":"u16be"}]},
        "Rows":{"kind":"array","element":"Value","count":2}
    })).unwrap()
}
fn types() -> NamedTypeRegistry {
    NamedTypeRegistry::compile(&definitions()).unwrap()
}
fn doc(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        initial_cursor: 0,
        modules: BTreeMap::new(),
        limits: ScriptLimits::default(),
    }
}
fn run(bytes: &[u8], source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&doc(bytes), &request(&format!("{DECL}{source}")), None)
}
fn template(name: &str) -> serde_json::Value {
    json!({"schema_version":1,"id":"union_example","name":"Union example",
    "types":definitions(),"fields":[{"id":"data","name":"Data","at":0,"kind":{"type":"named","name":name}}]})
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "union.bin".into(),
        source_generation: doc.source_generation(),
    }
}

#[test]
fn registry_reports_max_extent_overlapping_members_and_packed_record_offsets() {
    let types = types();
    assert_eq!(types.byte_size("Value").unwrap(), 4);
    assert_eq!(types.byte_size("Packet").unwrap(), 7);
    assert_eq!(types.expanded_nodes("Value").unwrap(), 11);
    assert_eq!(types.expanded_nodes("Rows").unwrap(), 23);
    assert!(
        matches!(types.shape("Value").unwrap(),NamedTypeShape::Union(fields) if fields.len()==4)
    );
    let member = types.member_layout("Value", "byte").unwrap();
    assert_eq!((member.offset, member.size), (0, 1));
    assert_eq!(types.member_layout("Pair", "right").unwrap().offset, 2);
    let member = types.member_layout("Packet", "tail").unwrap();
    assert_eq!((member.offset, member.size), (5, 2));
    assert_eq!(
        member,
        serde_json::from_str(&serde_json::to_string(&member).unwrap()).unwrap()
    );
    for (name, member) in [
        ("Missing", "byte"),
        ("Value", "missing"),
        ("u8", "x"),
        ("Rows", "0"),
    ] {
        assert!(types.member_layout(name, member).is_err());
    }
}

#[test]
fn all_overlapping_views_decode_the_same_bytes_and_advance_by_max_width() {
    let result=run(&[1,2,3,4,9],"let view read_typed Value\nlet a $view.pair.left\nlet b $view.pair.right\nlet c $view.byte\nlet bits $view.bits\nlet tail read_u8").unwrap();
    assert_eq!(result.cursor, 5);
    for (name, value) in [
        ("a", 0x0201),
        ("b", 0x0304),
        ("c", 1),
        ("bits", 0x04030201),
        ("tail", 9),
    ] {
        assert_eq!(result.values[name], ScriptValue::Unsigned { value });
    }
    assert_eq!(result.types, definitions());
    let plan = result.plan();
    assert_eq!(
        plan,
        serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap()
    );
}

#[test]
fn last_short_view_cannot_shrink_union_array_stride_or_following_record_fields() {
    let result = run(
        &[1, 2, 3, 4, 5, 6, 7, 8],
        "let rows read_typed Rows\nlet second $rows[1].bits",
    )
    .unwrap();
    assert_eq!(result.cursor, 8);
    assert_eq!(
        result.values["second"],
        ScriptValue::Unsigned { value: 0x08070605 }
    );
    let result = run(
        &[0xAA, 1, 2, 3, 4, 0x12, 0x34],
        "let packet read_typed Packet\nlet tail $packet.tail\nlet short $packet.payload.byte",
    )
    .unwrap();
    assert_eq!(result.cursor, 7);
    assert_eq!(
        result.values["tail"],
        ScriptValue::Unsigned { value: 0x1234 }
    );
    assert_eq!(result.values["short"], ScriptValue::Unsigned { value: 1 });
}

#[test]
fn unused_recursive_duplicate_and_unknown_union_members_fail_compilation() {
    for value in [
        json!({"U":{"kind":"union","fields":[{"name":"self_view","type":"U"}]}}),
        json!({"U":{"kind":"union","fields":[{"name":"x","type":"Missing"}]}}),
        json!({"U":{"kind":"union","fields":[{"name":"x","type":"u8"},{"name":"x","type":"i8"}]}}),
        json!({"U":{"kind":"union","fields":[{"name":"x","type":"A"}]},"A":{"kind":"array","element":"U","count":0}}),
        json!({"U":{"kind":"union","fields":[]},"E":{"kind":"enum","storage":"U","members":{"A":"0"}}}),
    ] {
        assert!(
            NamedTypeRegistry::compile(&serde_json::from_value(value.clone()).unwrap()).is_err(),
            "accepted {value}"
        );
    }
}

#[test]
fn cached_union_dependencies_still_enforce_depth_limits() {
    let mut defs = BTreeMap::new();
    for index in 0..33 {
        defs.insert(
            format!("T{index:02}"),
            NamedTypeDefinition::Union {
                fields: vec![NamedTypeField::new(
                    "item",
                    if index == 0 {
                        "u8".to_string()
                    } else {
                        format!("T{:02}", index - 1)
                    },
                )],
            },
        );
    }
    assert!(NamedTypeRegistry::compile(&defs).is_err());
    defs.remove("T32");
    assert!(NamedTypeRegistry::compile(&defs).is_ok());
}

#[test]
fn declarations_require_top_level_matching_end_markers_and_typed_members() {
    for source in [
        "union_type U\nmember x u8",
        "endunion",
        "union_type U\nmember x u8\nendrecord",
        "record_type R\nmember x u8\nendunion",
        "union_type U\nmember x\nendunion",
        "union_type U\nwrite 0 FF\nendunion",
        "if_eq 0 1\nunion_type U\nendunion\nendif",
        "function f\nunion_type U\nendunion\nendfunction",
    ] {
        assert!(
            execute_script_request(&doc(&[0; 8]), &request(source), None).is_err(),
            "accepted {source}"
        );
    }
    let result = run(
        &[],
        "let size sizeof(\"Packet\")\nlet offset offsetof(\"Packet\",\"tail\")",
    )
    .unwrap();
    assert_eq!(result.statements, 2);
    assert_eq!(result.values["size"], ScriptValue::Unsigned { value: 7 });
    assert_eq!(result.values["offset"], ScriptValue::Unsigned { value: 5 });
}

#[test]
fn short_member_writes_preserve_union_tail_and_apply_as_one_undo() {
    let mut doc = doc(&[1, 2, 3, 4]);
    let source = format!(
        "{DECL}write_union Value byte 0 8 + 1\nlet view read_typed Value\nlet bits $view.bits"
    );
    let result = execute_script_request(&doc, &request(&source), None).unwrap();
    assert_eq!(
        result.values["bits"],
        ScriptValue::Unsigned { value: 0x04030209 }
    );
    assert_eq!(doc.read(0, 4).unwrap(), [1, 2, 3, 4]);
    apply_script_execution(&mut doc, &result).unwrap();
    assert_eq!(doc.read(0, 4).unwrap(), [9, 2, 3, 4]);
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 4).unwrap(), [1, 2, 3, 4]);
    assert!(!doc.can_undo());
}

#[test]
fn selected_composite_members_encode_exact_shape_and_endian() {
    let result=run(&[0;7],"write_union Value pair offsetof(\"Packet\",\"payload\") {right:0x1234,left:0xABCD}\nlet packet read_typed Packet\nlet bits $packet.payload.bits").unwrap();
    assert_eq!(
        result.values["bits"],
        ScriptValue::Unsigned { value: 0x3412ABCD }
    );
    assert_eq!(result.plan().bytes_changed, 4);
}

#[test]
fn ambiguous_bulk_writes_and_invalid_selected_values_never_commit_prior_edits() {
    for command in [
        "write_typed Value 0 {pair:{left:1,right:2},bits:1,bytes:[1,2,3,4],byte:1}",
        "write_typed Packet 0 {tag:1,payload:{},tail:2}",
        "write_union Value byte 0 256",
        "write_union Value pair 0 {left:1}",
        "write_union Value missing 0 1",
        "write_union Pair left 0 1",
    ] {
        let doc = doc(&[0; 8]);
        let source = format!("{DECL}write 7 AA\n{command}");
        assert!(
            execute_script_request(&doc, &request(&source), None).is_err(),
            "accepted {command}"
        );
        assert_eq!(doc.read(0, 8).unwrap(), vec![0; 8]);
        assert!(!doc.can_undo());
    }
}

#[test]
fn complete_union_storage_must_exist_but_only_selected_bytes_consume_access_budget() {
    assert!(matches!(
        run(&[0; 3], "write_union Value byte 0 1"),
        Err(ScriptError::OutOfBounds { .. })
    ));
    let source = format!("{DECL}write_union Value byte 0 1");
    let req = ScriptRequest {
        limits: ScriptLimits {
            bytes_accessed: 1,
            ..Default::default()
        },
        ..request(&source)
    };
    assert!(execute_script_request(&doc(&[0; 4]), &req, None).is_ok());
    let req = ScriptRequest {
        source: format!("{DECL}write_union Value pair 0 {{left:1,right:2}}"),
        ..req
    };
    assert!(matches!(
        execute_script_request(&doc(&[0; 4]), &req, None),
        Err(ScriptError::AccessLimit { .. })
    ));
    assert!(run(&[0; 3], "let view read_typed Value").is_err());
}

#[test]
fn member_writes_do_not_require_read_permission_and_read_only_analysis_still_denies_them() {
    let doc = doc(&[0; 4]);
    let source = format!("{DECL}write_union Value byte 0 1");
    let environment = ScriptEnvironment::capture(
        &doc,
        metadata(&doc),
        ScriptPermissions {
            read_bytes: false,
            edit_overlay: true,
            ..ScriptPermissions::READ_ONLY
        },
    );
    assert!(
        execute_script_request_in_environment(&doc, &request(&source), &environment, None).is_ok()
    );
    let req = StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::RunScript(request(&source)),
    };
    assert!(matches!(
        execute_structured_analysis(&doc, metadata(&doc), &req, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied { .. }
        ))
    ));
}

#[test]
fn a_small_selected_member_can_be_written_without_materializing_a_huge_union_view() {
    let doc = doc(&vec![0; 1024 * 1024]);
    let source = "array_type A u8 1024\narray_type Big A 1024\nunion_type Huge\nmember big Big\nmember small u8\nendunion\nwrite_union Huge small 0 7";
    let req = ScriptRequest {
        limits: ScriptLimits {
            bytes_accessed: 1,
            ..Default::default()
        },
        ..request(source)
    };
    let result = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(result.plan().bytes_changed, 1);
    assert!(
        execute_script_request(
            &doc,
            &request(&source.replace("write_union Huge small 0 7", "let huge read_typed Huge")),
            None
        )
        .is_err()
    );
}

#[test]
fn zero_byte_union_views_still_consume_descendant_and_container_budgets() {
    let fields: String = (0..256).map(|n| format!("member f{n} Empty\n")).collect();
    let source = format!(
        "record_type Empty\nendrecord\nunion_type U\n{fields}endunion\narray_type Rows U 2\nlet rows read_typed Rows"
    );
    let error = execute_script_request(&doc(&[]), &request(&source), None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("storage"), "{error}");
    let source =
        "union_type Empty\nendunion\nlet empty read_typed Empty\nlet size sizeof(\"Empty\")";
    assert_eq!(
        execute_script_request(&doc(&[]), &request(source), None)
            .unwrap()
            .cursor,
        0
    );
}

#[test]
fn json_named_unions_keep_overlapping_editable_ranges_and_array_stride() {
    let compiled = load_template_json(&template("Rows").to_string()).unwrap();
    assert_eq!(compiled.span(), 8);
    let result = parse_document_with_template(
        &doc(&[1, 2, 3, 4, 5, 6, 7, 8]),
        &compiled,
        ParseLimits::default(),
    );
    let second = &result.fields[0].children[1];
    assert_eq!(
        (second.r#type.as_str(), second.offset, second.size),
        ("Value", 4, 4)
    );
    assert!(second.children.iter().all(|field| field.offset == 4));
    assert_eq!(second.children[3].size, 1);
    assert_eq!(second.children[0].children[1].offset, 6);
    assert_eq!(
        second.children[0].children[1].dtype,
        Some(ScalarType::U16be)
    );
    assert_eq!(second.children[1].value, "134678021");
    let saved = serde_json::to_string(compiled.document()).unwrap();
    assert!(!saved.contains("resolved"));
    assert_eq!(compiled, load_template_json(&saved).unwrap());
}

#[test]
fn json_truncation_is_per_view_without_fabricating_larger_values() {
    let compiled = load_template_json(&template("Value").to_string()).unwrap();
    let result = parse_document_with_template(&doc(&[1, 2]), &compiled, ParseLimits::default());
    assert_eq!(result.fields[0].status, FieldStatus::Truncated);
    assert_eq!(result.fields[0].children[3].status, FieldStatus::Complete);
    assert_eq!(result.fields[0].children[1].status, FieldStatus::Truncated);
    assert!(result.fields[0].children[1].value.is_empty());
}

#[test]
fn libraries_export_unions_with_source_aware_errors_and_no_execution() {
    let mut req = request("import \"types.fobscript\"\nlet view read_typed Value");
    req.modules.insert("types.fobscript".into(), DECL.into());
    assert!(execute_script_request(&doc(&[0; 4]), &req, None).is_ok());
    req.modules.insert(
        "types.fobscript".into(),
        "union_type U\nmember x Missing\nendunion".into(),
    );
    let error = execute_script_request(&doc(&[0; 4]), &req, None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("types.fobscript") && error.contains("line 1"),
        "{error}"
    );
    assert!(script_imports("union_type U\nimport \"other.fobscript\"\nendunion").is_err());
}

#[test]
fn pure_offset_queries_validate_arity_and_charge_catalog_work() {
    for expr in [
        "offsetof(\"u8\",\"x\")",
        "offsetof(\"Packet\",\"missing\")",
        "offsetof(\"Packet\")",
        "offsetof(1,2)",
    ] {
        assert!(
            run(&[], &format!("let offset {expr}")).is_err(),
            "accepted {expr}"
        );
    }
    let fields: String = (0..200)
        .map(|n| format!("member f{n}_{} u8\n", "x".repeat(110)))
        .collect();
    let source = format!("record_type R\nmember head u8\n{fields}endrecord\n");
    let expression =
        |count: usize| format!("[{}]", vec!["offsetof(\"R\",\"head\")"; count].join(","));
    assert!(
        execute_script_request(
            &doc(&[]),
            &request(&format!("{source}let offsets {}", expression(26))),
            None
        )
        .is_ok()
    );
    let error = execute_script_request(
        &doc(&[]),
        &request(&format!("{source}let offsets {}", expression(32))),
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("work exceeds"), "{error}");
}

#[test]
fn script_frames_observe_union_views_and_pure_member_offsets_without_metadata_stops() {
    let doc = doc(&[1, 2, 3, 4]);
    let source = format!(
        "{DECL}function inspect view\nreturn $view.byte + sizeof(\"Value\")\nendfunction\nlet view read_typed Value\ncall summary inspect $view\npublish_value summary $summary"
    );
    let line = source
        .lines()
        .position(|s| s.starts_with("return "))
        .unwrap()
        + 1;
    let mut pauses = 0;
    let result = debug_script_with_progress_in_environment(
        &doc,
        &request(&source),
        &ScriptEnvironment::capture(&doc, metadata(&doc), ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                breakpoints: vec![line],
                pause_on_entry: false,
                module_breakpoints: BTreeMap::new(),
            },
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(state.line, line);
                assert_eq!(
                    state
                        .evaluate_value_watch("$view.bits + offsetof(\"Packet\",\"payload\")")
                        .unwrap(),
                    ScriptValue::Unsigned { value: 0x04030202 }
                );
                assert_eq!(state.types, definitions());
                assert_eq!(
                    state,
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                );
                pauses += 1;
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(pauses, 1);
    assert_eq!(result.values["summary"], ScriptValue::Unsigned { value: 5 });
}

#[test]
fn template_stepping_preserves_overlapping_paths_without_duplicate_wrapper_hooks() {
    let doc = doc(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let compiled = load_template_json(&template("Rows").to_string()).unwrap();
    let request = TemplateParseRequest {
        template: compiled.document().clone(),
        limits: ParseLimits::default(),
    };
    let mut paths = Vec::new();
    let result = debug_document_with_template_request(
        &doc,
        &request,
        None,
        TemplateDebugControl {
            options: &TemplateDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.path == "data[1]" {
                    assert_eq!((state.offset, state.kind.as_str()), (4, "Value"));
                }
                if state.path == "data[1].byte" {
                    assert_eq!(state.offset, 4);
                }
                paths.push(state.path);
                Ok(TemplateDebugCommand::StepInto)
            },
        },
    )
    .unwrap();
    assert_eq!(
        result,
        parse_document_with_template(&doc, &compiled, ParseLimits::default())
    );
    assert_eq!(paths.len(), 23);
    assert_eq!(
        paths
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        paths.len()
    );
}

#[test]
fn stale_union_write_plans_cannot_override_newer_document_edits() {
    let mut doc = doc(&[1, 2, 3, 4]);
    let result = execute_script_request(
        &doc,
        &request(&format!("{DECL}write_union Value byte 0 9")),
        None,
    )
    .unwrap();
    doc.overwrite(3, &[0xFE]).unwrap();
    assert!(apply_script_execution(&mut doc, &result).is_err());
    assert_eq!(doc.read(0, 4).unwrap(), [1, 2, 3, 0xFE]);
}

#[test]
fn floating_union_views_are_observations_and_selected_writes_keep_finite_policy() {
    let source = "union_type U\nmember number f32be\nmember bits u32be\nendunion\n";
    let doc = doc(&[0x7F, 0xC0, 0, 0]);
    let result = execute_script_request(
        &doc,
        &request(&format!(
            "{source}let view read_typed U\nlet number $view.number"
        )),
        None,
    )
    .unwrap();
    assert!(matches!(&result.values["number"],ScriptValue::Float {value} if value=="NaN"));
    for expr in ["1e100", "1e-100", "\"0.5\""] {
        assert!(
            execute_script_request(
                &doc,
                &request(&format!("{source}write_union U number 0 {expr}")),
                None
            )
            .is_err()
        );
    }
    assert!(
        execute_script_request(
            &doc,
            &request(&format!("{source}write_union U number 0 0.5")),
            None
        )
        .is_ok()
    );
}

#[test]
fn paired_external_examples_share_union_types_ranges_and_observations() {
    let doc = doc(&[0xAA, 1, 2, 3, 4, 0x12, 0x34]);
    let compiled =
        load_template_json(include_str!("../../../templates/named-union-record.json")).unwrap();
    let execution = execute_script_request(
        &doc,
        &request(include_str!(
            "../../../examples/scripts/named-union-record.fobscript"
        )),
        None,
    )
    .unwrap();
    assert_eq!(execution.types, compiled.document().types);
    assert_eq!(
        execution.values["payload_offset"],
        ScriptValue::Unsigned { value: 1 }
    );
    let ScriptValue::Record { fields } = &execution.values["summary"] else {
        panic!()
    };
    assert_eq!(fields["byte"], ScriptValue::Unsigned { value: 1 });
    assert_eq!(fields["tail"], ScriptValue::Unsigned { value: 0x1234 });
    let analysis = parse_document_with_template(&doc, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[1].size, 4);
    assert_eq!(analysis.fields[0].children[2].offset, 5);
}
