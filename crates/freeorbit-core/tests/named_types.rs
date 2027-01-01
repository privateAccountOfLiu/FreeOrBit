use freeorbit_core::*;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

const JSON_EXAMPLE: &str = include_str!("../../../templates/named-types-record.json");
const SCRIPT_EXAMPLE: &str = include_str!("../../../examples/scripts/named-types-record.fobscript");

fn definitions(value: serde_json::Value) -> BTreeMap<String, ScalarTypeDefinition> {
    serde_json::from_value(value).unwrap()
}
fn registry(value: serde_json::Value) -> Result<NamedScalarRegistry, NamedTypeError> {
    NamedScalarRegistry::compile(&definitions(value))
}
fn doc(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        modules: Default::default(),
        source: source.into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&doc(&[0; 32]), &request(source), None)
}
fn env(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "named.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}

#[test]
fn forward_aliases_preserve_enum_identity_and_storage() {
    let types = registry(json!({
        "Code": {"kind":"alias", "target":"Status"},
        "Status": {"kind":"enum", "storage":"Word", "members":{"Error":"-0x1", "Ready":"+1"}},
        "Word": {"kind":"alias", "target":"i16be"}
    }))
    .unwrap();
    assert_eq!(types.scalar_type("Code").unwrap(), ScalarType::I16be);
    assert_eq!(types.constant("Code.Error"), Some((ScalarType::I16be, -1)));
    assert_eq!(
        types.member_label("Code", -1).as_deref(),
        Some("Status.Error")
    );
    assert_eq!(types.labels("Code")["-1"], "Status.Error");
}

#[test]
fn full_integer_extremes_survive_type_json_roundtrips() {
    let raw = definitions(json!({
        "Unsigned": {"kind":"enum", "storage":"u64be", "members":{"Max":"18446744073709551615"}},
        "Signed": {"kind":"enum", "storage":"i64le", "members":{"Min":"-9223372036854775808"}}
    }));
    let restored = serde_json::from_str(&serde_json::to_string(&raw).unwrap()).unwrap();
    assert_eq!(raw, restored);
    let types = NamedScalarRegistry::compile(&raw).unwrap();
    assert_eq!(
        types.constant("Unsigned.Max").unwrap().1,
        i128::from(u64::MAX)
    );
    assert_eq!(
        types.constant("Signed.Min").unwrap().1,
        i128::from(i64::MIN)
    );
}

#[test]
fn aliases_to_floats_are_valid_but_enum_float_storage_is_not() {
    let types = registry(json!({"Ratio":{"kind":"alias", "target":"f32be"}})).unwrap();
    assert_eq!(types.scalar_type("Ratio").unwrap(), ScalarType::F32be);
    assert!(types.labels("Ratio").is_empty());
    assert!(
        registry(json!({"Ratio":{"kind":"enum", "storage":"f32le", "members":{"A":"0"}}})).is_err()
    );
}

#[test]
fn duplicate_numeric_members_have_deterministic_labels_not_duplicate_storage() {
    let types =
        registry(json!({"Status":{"kind":"enum", "storage":"u8", "members":{"Z":"1", "A":"1"}}}))
            .unwrap();
    assert_eq!(types.labels("Status").len(), 1);
    assert_eq!(types.labels("Status")["1"], "Status.A");
    assert_eq!(types.constant("Status.Z").unwrap().1, 1);
}

#[test]
fn invalid_graphs_and_storage_are_rejected_even_when_unused() {
    for value in [
        json!({"A":{"kind":"alias", "target":"B"}, "B":{"kind":"alias", "target":"A"}}),
        json!({"A":{"kind":"alias", "target":"missing"}}),
        json!({"U8":{"kind":"alias", "target":"i8"}}),
        json!({"bad.name":{"kind":"alias", "target":"i8"}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{}}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{"X":"-1"}}}),
        json!({"A":{"kind":"enum", "storage":"i8", "members":{"X":"128"}}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{"X":"0x-1"}}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{"X":"--1"}}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{"X":" 1"}}}),
        json!({"A":{"kind":"enum", "storage":"u8", "members":{"X":"0"}},
               "B":{"kind":"enum", "storage":"A", "members":{"Y":"0"}}}),
    ] {
        assert!(registry(value.clone()).is_err(), "accepted {value}");
    }
}

#[test]
fn alias_depth_is_bounded_even_when_targets_sort_before_aliases() {
    let mut defs = BTreeMap::new();
    for index in 0..33 {
        defs.insert(
            format!("T{index:02}"),
            ScalarTypeDefinition::Alias {
                target: if index == 0 {
                    "u8".into()
                } else {
                    format!("T{:02}", index - 1)
                },
            },
        );
    }
    assert!(NamedScalarRegistry::compile(&defs).is_err());
    defs.remove("T32");
    assert!(NamedScalarRegistry::compile(&defs).is_ok());
}

#[test]
fn metadata_type_and_member_limits_apply_before_resolution() {
    let mut defs = BTreeMap::new();
    for index in 0..=MAX_NAMED_TYPES {
        defs.insert(
            format!("T{index}"),
            ScalarTypeDefinition::Alias {
                target: "u8".into(),
            },
        );
    }
    assert!(NamedScalarRegistry::compile(&defs).is_err());
    let members = (0..=MAX_TYPE_MEMBERS)
        .map(|n| (format!("M{n}"), n.to_string()))
        .collect();
    assert!(
        NamedScalarRegistry::compile(&BTreeMap::from([(
            "T".into(),
            ScalarTypeDefinition::Enum {
                storage: "u16le".into(),
                members,
            }
        )]))
        .is_err()
    );
    assert!(
        registry(json!({"T":{"kind":"alias", "target":"a".repeat(MAX_TYPE_DEFINITION_BYTES)}}))
            .is_err()
    );
}

#[test]
fn shared_json_and_script_examples_have_identical_named_observations() {
    let document = doc(&[0xFF, 0xFF, 0, 3]);
    let template = load_template_json(JSON_EXAMPLE).unwrap();
    let analysis = parse_document_with_template(&document, &template, ParseLimits::default());
    let execution = execute_script_request(&document, &request(SCRIPT_EXAMPLE), None).unwrap();
    let fields = &analysis.fields[0].children;
    assert_eq!(fields[0].r#type, "ResultCode (State.Error)");
    assert_eq!(fields[0].value, "-1");
    assert_eq!(fields[0].dtype, Some(ScalarType::I16le));
    assert!(
        fields[0]
            .description
            .as_ref()
            .unwrap()
            .contains("ResultCode (i16le)")
    );
    assert_eq!(fields[1].r#type, "Count");
    assert_eq!(fields[1].value, "3");
    assert_eq!(execution.structure[0].children[0].r#type, "ResultCode");
    assert_eq!(execution.structure[0].children[0].value, "-1 (State.Error)");
    assert_eq!(
        execution.values["count"],
        ScriptValue::Unsigned { value: 3 }
    );
    assert_eq!(
        execution.values["reread"],
        ScriptValue::Signed { value: -1 }
    );
    assert!(execution.output.contains("State: Error, count: 3"));
    assert_eq!(execution.types, template.document().types);
    assert!(execution.structure[0].children[0].dtype.is_none());
}

#[test]
fn compilation_preserves_source_named_types_and_does_not_serialize_the_cache() {
    let template = load_template_json(JSON_EXAMPLE).unwrap();
    let encoded = serde_json::to_string(template.document()).unwrap();
    assert!(!encoded.contains("resolved"));
    assert!(encoded.contains("named_scalar"));
    assert_eq!(template, load_template_json(&encoded).unwrap());
    let legacy =
        load_template_json(include_str!("../../../templates/example-header.json")).unwrap();
    assert!(legacy.document().types.is_empty());
    assert!(
        !serde_json::to_value(legacy.document())
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("types")
    );
}

#[test]
fn source_cannot_forge_a_resolved_type_or_override_enum_members() {
    let mut value: serde_json::Value = serde_json::from_str(JSON_EXAMPLE).unwrap();
    value["definitions"]["record"][0]["kind"]["resolved"] = json!("u8");
    assert!(load_template_json(&value.to_string()).is_err());
    value["definitions"]["record"][0]["kind"]
        .as_object_mut()
        .unwrap()
        .remove("resolved");
    value["definitions"]["record"][0]["enum"] = json!({"1":"Other"});
    assert!(load_template_json(&value.to_string()).is_err());
}

#[test]
fn unknown_enum_numbers_are_retained_and_remain_editable_as_storage_scalars() {
    let template = load_template_json(JSON_EXAMPLE).unwrap();
    let analysis =
        parse_document_with_template(&doc(&[2, 0, 0, 3]), &template, ParseLimits::default());
    let field = &analysis.fields[0].children[0];
    assert_eq!(field.status, FieldStatus::Complete);
    assert_eq!(field.r#type, "ResultCode");
    assert_eq!(field.value, "2");
    assert_eq!(
        encode_scalar_value(field.dtype.unwrap(), "-1").unwrap(),
        vec![255, 255]
    );
}

#[test]
fn named_enums_work_in_repeated_layouts_and_do_not_read_past_truncation() {
    let mut value: serde_json::Value = serde_json::from_str(JSON_EXAMPLE).unwrap();
    value["fields"] = json!([{"id":"rows", "name":"Rows", "at":0, "kind":{
        "type":"repeat", "count":2, "stride":4,
        "item":{"id":"record", "name":"Record", "at":0,"kind":{"type":"use", "definition":"record","layout":"sequence"}}
    }}]);
    let template = load_template_json(&value.to_string()).unwrap();
    let analysis = parse_document_with_template(
        &doc(&[255, 255, 0, 3, 1]),
        &template,
        ParseLimits::default(),
    );
    assert_eq!(
        analysis.fields[0].children[0].children[0].r#type,
        "ResultCode (State.Error)"
    );
    assert_eq!(
        analysis.fields[0].children[1].children[0].status,
        FieldStatus::Truncated
    );
}

#[test]
fn expanded_named_enum_metadata_is_bounded_before_materializing_all_fields() {
    let members: BTreeMap<_, _> = (0..200)
        .map(|n| (format!("Member{n:03}{}", "x".repeat(110)), n.to_string()))
        .collect();
    let fields: Vec<_> = (0..1000).map(|n| json!({"id":format!("field{n}"),"name":"Field","at":n,"kind":{"type":"named_scalar","name":"State"}})).collect();
    let value = json!({"schema_version":1,"id":"bounded","name":"Bounded",
        "types":{"State":{"kind":"enum","storage":"u8","members":members}}, "fields":fields});
    assert!(matches!(
        load_template_json(&value.to_string()),
        Err(TemplateError::ExpansionLimit { .. })
    ));
}

#[test]
fn auto_increment_and_forward_declarations_are_compile_time_metadata() {
    let result = run("typedef Alias State\nenum State i8\nmember Error -1\nmember Idle\nmember Ready\nendenum\nlet a $Alias.Error\nlet b $State.Idle\nlet c $State.Ready").unwrap();
    assert_eq!(result.statements, 3);
    assert_eq!(result.values["a"], ScriptValue::Signed { value: -1 });
    assert_eq!(result.values["b"], ScriptValue::Signed { value: 0 });
    assert_eq!(result.values["c"], ScriptValue::Signed { value: 1 });
}

#[test]
fn declaration_errors_in_inactive_branches_fail_before_any_execution() {
    for source in [
        "typedef A Missing\nwrite 0 FF",
        "typedef A B\ntypedef B A",
        "typedef u8 i8",
        "typedef A u8\ntypedef A u16le",
        "enum A u8\nmember X 255\nmember Y\nendenum",
        "enum A i8\nmember X\nmember X 2\nendenum",
        "enum A u8\nlet x 1\nendenum",
        "enum A u8\nmember X 0",
        "if_eq 0 1\ntypedef A u8\nendif",
        "function f\nenum A u8\nmember X\nendenum\nendfunction",
        "member X 1",
        "endenum",
        "typedef A",
        "enum A u8\nendenum",
    ] {
        assert!(run(source).is_err(), "accepted {source}");
    }
}

#[test]
fn enum_constants_are_available_in_isolated_function_scopes_without_becoming_locals() {
    let result = run("enum State u8\nmember Ready 7\nendenum\nfunction f x\nreturn $State.Ready+$x\nendfunction\ncall n f 2").unwrap();
    assert_eq!(result.values["n"], ScriptValue::Unsigned { value: 9 });
    assert!(!result.values.contains_key("State.Ready"));
    assert!(run("enum State u8\nmember Ready\nendenum\nlet State.Ready 3").is_err());
    assert!(run("enum State u8\nmember Ready\nendenum\nlet n $State.Missing").is_err());
}

#[test]
fn typed_reads_respect_absolute_and_cursor_relative_navigation() {
    let document = doc(&[1, 2, 255, 255]);
    let result = execute_script_request(&document, &request("typedef Count u16be\ntypedef Signed i16le\nlet count read_typed Count\nlet code read_typed_at Signed 2"), None).unwrap();
    assert_eq!(result.cursor, 2);
    assert_eq!(result.values["count"], ScriptValue::Unsigned { value: 258 });
    assert_eq!(result.values["code"], ScriptValue::Signed { value: -1 });
    assert!(run("typedef Count u16le\nlet n read_typed_at Count 31").is_err());
}

#[test]
fn named_scalar_results_and_type_catalog_are_json_transport_safe() {
    let result = run("enum State u64be\nmember Max 0xffffffffffffffff\nendenum\nwrite_typed State 0 $State.Max\npublish_scalar code 0 State").unwrap();
    assert!(
        matches!(&result.results[0].value, ScriptResultValue::NamedScalar {value,member:Some(member),dtype:ScalarType::U64be,..} if value == "18446744073709551615" && member == "State.Max")
    );
    let plan = result.plan();
    assert_eq!(
        plan,
        serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap()
    );
    let mut legacy = serde_json::to_value(run("let n 1").unwrap().plan()).unwrap();
    legacy.as_object_mut().unwrap().remove("types");
    let legacy: ScriptPlan = serde_json::from_value(legacy).unwrap();
    assert!(legacy.types.is_empty());
}

#[test]
fn typed_writes_preserve_endian_ranges_and_atomic_apply() {
    let mut document = doc(&[0; 8]);
    let result = execute_script_request(&document, &request("enum State i16be\nmember Error -1\nendenum\ntypedef Ratio f32le\nwrite_typed State 0 $State.Error\nwrite_typed Ratio 2 0.5"), None).unwrap();
    assert_eq!(document.read(0, 8).unwrap(), vec![0; 8]);
    apply_script_execution(&mut document, &result).unwrap();
    assert_eq!(document.read(0, 6).unwrap(), vec![255, 255, 0, 0, 0, 63]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 8).unwrap(), vec![0; 8]);
    assert!(!document.can_undo());
    for source in [
        "typedef Small u8\nwrite_typed Small 0 256",
        "typedef Ratio f32le\nwrite_typed Ratio 0 1e100",
        "typedef Word u64le\nwrite_typed Word 31 1",
    ] {
        assert!(run(source).is_err());
    }
}

#[test]
fn typed_accesses_keep_read_and_write_permissions_separate() {
    let document = doc(&[0; 32]);
    let denied = env(
        &document,
        ScriptPermissions {
            read_bytes: false,
            ..ScriptPermissions::READ_ONLY
        },
    );
    let read = request("typedef Count u8\nlet n read_typed Count");
    assert!(matches!(
        execute_script_request_in_environment(&document, &read, &denied, None),
        Err(ScriptError::PermissionDenied {
            capability: "read_bytes",
            ..
        })
    ));
    let write = request("typedef Count u8\nwrite_typed Count 0 1");
    assert!(matches!(
        execute_script_request_in_environment(
            &document,
            &write,
            &env(&document, ScriptPermissions::READ_ONLY),
            None
        ),
        Err(ScriptError::PermissionDenied {
            capability: "edit_overlay",
            ..
        })
    ));
    let limited = ScriptRequest {
        limits: ScriptLimits {
            bytes_accessed: 1,
            ..ScriptLimits::default()
        },
        ..request("typedef Count u16le\nlet n read_typed Count")
    };
    assert!(matches!(
        execute_script_request(&document, &limited, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn debugger_skips_metadata_and_observes_qualified_members_in_every_frame() {
    let document = doc(&[0; 8]);
    let request = request(
        "enum State i8\nmember Error -1\nendenum\nfunction f x\nreturn $x+$State.Error\nendfunction\ncall n f 4\npublish_value n $n",
    );
    let mut states = Vec::new();
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &env(&document, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(
                    state.evaluate_value_watch("$State.Error").unwrap(),
                    ScriptValue::Signed { value: -1 }
                );
                for frame in 0..state.frames.len() {
                    assert_eq!(
                        state
                            .evaluate_frame_value_watch(frame, "$State.Error")
                            .unwrap(),
                        ScriptValue::Signed { value: -1 }
                    );
                }
                let roundtrip: ScriptDebugState =
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
                assert_eq!(roundtrip, state);
                states.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(states[0].line, 7);
    assert_eq!(result.values["n"], ScriptValue::Signed { value: 3 });
    for line in [1, 2, 3, 4] {
        let options = ScriptDebugOptions {
            module_breakpoints: Default::default(),
            breakpoints: vec![line],
            pause_on_entry: false,
        };
        assert!(
            debug_script_with_progress_in_environment(
                &document,
                &request,
                &env(&document, ScriptPermissions::READ_ONLY),
                None,
                ScriptDebugControl {
                    options: &options,
                    pause_requested: None,
                    on_pause: &mut |_| Ok(ScriptDebugCommand::Continue)
                },
                |_, _| {}
            )
            .is_err()
        );
    }
}

#[test]
fn structured_analysis_supports_named_types_without_granting_write_authority() {
    let document = doc(&[255, 255, 0, 3]);
    let metadata = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "named.bin".into(),
        source_generation: document.source_generation(),
    };
    let request = StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::RunScript(request(SCRIPT_EXAMPLE)),
    };
    let result = execute_structured_analysis(&document, metadata.clone(), &request, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = result else {
        panic!("script expected")
    };
    assert!(!plan.types.is_empty());
    assert!(plan.edits.is_empty());
    let denied = StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::RunScript(crate::request(
            "typedef Byte u8\nwrite_typed Byte 0 1",
        )),
    };
    assert!(matches!(
        execute_structured_analysis(&document, metadata, &denied, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied { .. }
        ))
    ));
    assert_eq!(document.read(0, 4).unwrap(), vec![255, 255, 0, 3]);
}
