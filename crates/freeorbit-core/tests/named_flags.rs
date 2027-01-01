use freeorbit_core::*;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

const DECL: &str = "typedef Access Permissions\nflags Permissions u16le\nmember None 0\nmember Read\nmember Write\nmember ReadWrite 3\nmember Execute\nendflags\n";
fn registry() -> NamedTypeRegistry {
    NamedTypeRegistry::compile(
        &serde_json::from_value(json!({
            "Access":{"kind":"alias","target":"Permissions"},
            "Permissions":{"kind":"flags","storage":"u16le","members":{
                "None":"0","Read":"1","Write":"2","ReadWrite":"3","Execute":"4"
            }}
        }))
        .unwrap(),
    )
    .unwrap()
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
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&doc(&[0; 8]), &request(source), None)
}
fn template() -> serde_json::Value {
    json!({"schema_version":1,"id":"flags","name":"Flags", "types":registry().definitions(),
    "fields":[{"id":"access","name":"Access","at":0,"kind":{"type":"named","name":"Access"}}]})
}

#[test]
fn aliases_preserve_flag_identity_constants_and_unsigned_storage() {
    let types = registry();
    assert!(types.is_flags("Access") && types.is_flags("Permissions"));
    assert!(!types.is_flags("u16le"));
    assert_eq!(types.constant("Access.Read"), Some((ScalarType::U16le, 1)));
    assert_eq!(
        types.member_label("Access", 0).as_deref(),
        Some("Permissions.None")
    );
    assert_eq!(
        types.member_label("Access", 3).as_deref(),
        Some("Permissions.ReadWrite")
    );
    assert_eq!(
        types.member_label("Access", 7).as_deref(),
        Some("Permissions.Read | Permissions.Write | Permissions.Execute")
    );
    assert_eq!(
        types.member_label("Access", 0x83).as_deref(),
        Some("Permissions.Read | Permissions.Write | unknown(0x80)")
    );
    assert_eq!(
        types.member_label("Access", 0x80).as_deref(),
        Some("unknown(0x80)")
    );
    assert!(types.member_label("Access", -1).is_none());
    assert!(types.flag_info("Access", 0x10000).is_err());
    assert!(types.flag_info("Missing", 1).is_err());
}

#[test]
fn every_byte_preserves_disjoint_known_unknown_and_unlabeled_bits() {
    let types = registry();
    for value in 0..=255 {
        let info = types.flag_info("Access", value).unwrap();
        let covered = info.members.iter().fold(0, |mask, name| {
            mask | types.constant(name).unwrap().1 as u64
        });
        assert_eq!(covered | info.unknown_bits | info.unlabeled_bits, value);
        assert_eq!(covered & info.unknown_bits, 0);
        assert_eq!(info.unknown_bits, value & !7);
        assert_eq!(info.unlabeled_bits, 0);
        assert_eq!(
            info,
            serde_json::from_str(&serde_json::to_string(&info).unwrap()).unwrap()
        );
    }
}

#[test]
fn composite_only_masks_distinguish_unlabeled_known_bits_from_unknown_bits() {
    let types = NamedTypeRegistry::compile(
        &serde_json::from_value(json!({"F":{
            "kind":"flags","storage":"u8","members":{"Together":"3","Other":"6"}
        }}))
        .unwrap(),
    )
    .unwrap();
    let info = types.flag_info("F", 0x81).unwrap();
    assert_eq!((info.unknown_bits, info.unlabeled_bits), (0x80, 1));
    assert_eq!(
        info.label().as_deref(),
        Some("unknown(0x80) | unlabeled(0x1)")
    );
    let info = types.flag_info("F", 7).unwrap();
    assert_eq!(info.members, ["F.Together", "F.Other"]);
    assert_eq!(info.unknown_bits | info.unlabeled_bits, 0);
}

#[test]
fn zero_and_duplicate_masks_have_stable_labels_without_losing_constants() {
    let types = NamedTypeRegistry::compile(
        &serde_json::from_value(json!({"F":{
            "kind":"flags","storage":"u8","members":{"Z":"1","A":"1","B":"2"}
        }}))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(types.flag_info("F", 3).unwrap().members, ["F.A", "F.B"]);
    assert_eq!(types.constant("F.Z"), Some((ScalarType::U8, 1)));
    assert_eq!(types.member_label("F", 0), None);
}

#[test]
fn high_bit_and_full_u64_values_survive_transport_without_precision_loss() {
    let types = NamedTypeRegistry::compile(
        &serde_json::from_value(json!({"F":{
            "kind":"flags","storage":"u64be","members":{"High":"0x8000000000000000","Low":"1"}
        }}))
        .unwrap(),
    )
    .unwrap();
    let info = types.flag_info("F", u64::MAX).unwrap();
    assert_eq!(info.members, ["F.Low", "F.High"]);
    assert_eq!(info.unknown_bits, 0x7FFF_FFFF_FFFF_FFFE);
    assert_eq!(
        info,
        serde_json::from_str(&serde_json::to_string(&info).unwrap()).unwrap()
    );
}

#[test]
fn invalid_storage_literals_and_unused_declarations_are_rejected() {
    for raw in [
        json!({"F":{"kind":"flags","storage":"i8","members":{"A":"1"}}}),
        json!({"F":{"kind":"flags","storage":"f32le","members":{"A":"1"}}}),
        json!({"F":{"kind":"flags","storage":"u8","members":{"A":"-1"}}}),
        json!({"F":{"kind":"flags","storage":"u8","members":{"A":"256"}}}),
        json!({"F":{"kind":"flags","storage":"u8","members":{}}}),
        json!({"E":{"kind":"enum","storage":"u8","members":{"A":"1"}},"F":{"kind":"flags","storage":"E","members":{"A":"1"}}}),
        json!({"R":{"kind":"record","fields":[]},"F":{"kind":"flags","storage":"R","members":{"A":"1"}}}),
        json!({"F":{"kind":"flags","storage":"u8","members":{"A":"1"}},"E":{"kind":"enum","storage":"F","members":{"A":"1"}}}),
    ] {
        assert!(
            NamedTypeRegistry::compile(&serde_json::from_value(raw.clone()).unwrap()).is_err(),
            "accepted {raw}"
        );
    }
}

#[test]
fn declarations_are_metadata_and_implicit_members_advance_to_the_next_bit() {
    let result = run(&format!(
        "{DECL}let n $Permissions.Execute\nlet info flag_info(\"Access\",0x83)"
    ))
    .unwrap();
    assert_eq!(result.statements, 2);
    assert_eq!(result.values["n"], ScriptValue::Unsigned { value: 4 });
    let ScriptValue::Record { fields } = &result.values["info"] else {
        panic!()
    };
    assert_eq!(
        fields["unknown_bits"],
        ScriptValue::Unsigned { value: 0x80 }
    );
    assert_eq!(fields["unlabeled_bits"], ScriptValue::Unsigned { value: 0 });
    assert_eq!(result.types, *registry().definitions());
}

#[test]
fn mismatched_end_markers_and_dynamic_or_overflowing_masks_fail_before_execution() {
    for source in [
        "flags F u8\nmember A\nendenum",
        "enum E u8\nmember A\nendflags",
        "flags F u8\nmember A",
        "endflags",
        "flags F u8\nmember A -1\nendflags",
        "flags F u64le\nmember Last 0x8000000000000000\nmember Next\nendflags",
        "flags F u8\nlet n 1\nendflags",
        "if_eq 0 1\nflags F u8\nmember A\nendflags\nendif",
        "flags F u8\nmember A $n\nendflags",
    ] {
        assert!(run(source).is_err(), "accepted {source}");
    }
}

#[test]
fn pure_observations_reject_other_types_bad_arity_and_implicit_float_conversion() {
    for expr in [
        "flag_info(\"u8\",1)",
        "flag_info(\"Access\",-1)",
        "flag_info(\"Access\",1.0)",
        "flag_info(\"Access\")",
        "flag_info(1,1)",
        "flag_info(\"Access\",65536)",
    ] {
        assert!(
            run(&format!("{DECL}let info {expr}")).is_err(),
            "accepted {expr}"
        );
    }
}

#[test]
fn json_and_script_publications_use_the_same_flag_labels_and_raw_values() {
    let doc = doc(&[0x83, 0]);
    let compiled = load_template_json(&template().to_string()).unwrap();
    let parsed = parse_document_with_template(&doc, &compiled, ParseLimits::default());
    assert_eq!(parsed.fields[0].value, "131");
    assert_eq!(
        parsed.fields[0].r#type,
        "Access (Permissions.Read | Permissions.Write | unknown(0x80))"
    );
    assert_eq!(parsed.fields[0].dtype, Some(ScalarType::U16le));
    let execution = execute_script_request(
        &doc,
        &request(&format!("{DECL}publish_scalar access 0 Access")),
        None,
    )
    .unwrap();
    assert!(
        matches!(&execution.results[0].value, ScriptResultValue::NamedScalar {value,member:Some(member),..}
        if value == "131" && member == "Permissions.Read | Permissions.Write | unknown(0x80)")
    );
}

#[test]
fn scalar_enum_behavior_is_unchanged_and_flag_mode_cannot_be_forged() {
    let mut raw = template();
    raw["types"]["Permissions"]["kind"] = json!("enum");
    let compiled = load_template_json(&raw.to_string()).unwrap();
    let mut source = compiled.document().clone();
    if let TemplateFieldKind::Named { resolved, .. } = &mut source.fields[0].kind {
        *resolved = Some(Box::new(TemplateFieldKind::NamedScalar {
            name: "Access".into(),
            resolved: Some(ScalarType::U16le),
            flags: true,
        }));
    }
    let parsed = parse_document_with_template(
        &doc(&[0x83, 0]),
        &compile_template(source).unwrap(),
        ParseLimits::default(),
    );
    assert_eq!(parsed.fields[0].r#type, "Access");
    raw["fields"][0]["kind"] = json!({"type":"named_scalar","name":"Access","flags":true});
    assert!(load_template_json(&raw.to_string()).is_err());
}

#[test]
fn unknown_bits_roundtrip_through_checked_overlay_writes_and_one_undo() {
    let mut doc = doc(&[0x83, 0]);
    let source = format!(
        "{DECL}let access read_typed Access\nwrite_typed Access 0 $access | $Permissions.Execute\nlet reread read_typed_at Access 0"
    );
    let execution = execute_script_request(&doc, &request(&source), None).unwrap();
    assert_eq!(
        execution.values["reread"],
        ScriptValue::Unsigned { value: 0x87 }
    );
    apply_script_execution(&mut doc, &execution).unwrap();
    assert_eq!(doc.read(0, 2).unwrap(), [0x87, 0]);
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 2).unwrap(), [0x83, 0]);
    assert!(!doc.can_undo());
}

#[test]
fn static_libraries_can_export_flags_without_import_time_execution() {
    let mut req = request("import \"types.fobscript\"\nlet info flag_info(\"Access\",0x83)");
    req.modules.insert("types.fobscript".into(), DECL.into());
    assert!(execute_script_request(&doc(&[]), &req, None).is_ok());
    assert!(script_imports("flags F u8\nimport \"types.fobscript\"\nendflags").is_err());
}

#[test]
fn truncation_does_not_invent_flag_labels_or_numbers() {
    let compiled = load_template_json(&template().to_string()).unwrap();
    let parsed = parse_document_with_template(&doc(&[0x83]), &compiled, ParseLimits::default());
    assert_eq!(parsed.fields[0].status, FieldStatus::Truncated);
    assert_eq!(parsed.fields[0].r#type, "Access");
    assert!(parsed.fields[0].value.is_empty());
}

#[test]
fn catalog_scans_consume_expression_work_even_when_observations_are_small() {
    let members: String = (0..200)
        .map(|n| format!("member M{n}_{} 1\n", "x".repeat(110)))
        .collect();
    let declarations = format!("flags F u8\n{members}endflags\n");
    let expression = |count: usize| format!("[{}]", vec!["flag_info(\"F\",0)"; count].join(","));
    assert!(run(&format!("{declarations}let info {}", expression(26))).is_ok());
    let error = run(&format!("{declarations}let info {}", expression(32)))
        .unwrap_err()
        .to_string();
    assert!(error.contains("work exceeds"), "{error}");
}

#[test]
fn whitespace_expressions_work_in_typed_and_ordinary_scalar_writes() {
    let source = "write_u16be (0 + 0) 1 + 2\nwrite_f32le 2 0.25 + 0.25\nlet word read_u16be_at 0\nlet ratio read_f32le_at 2";
    let result = run(source).unwrap();
    assert_eq!(result.values["word"], ScriptValue::Unsigned { value: 3 });
    assert_eq!(
        result.values["ratio"],
        ScriptValue::Float {
            value: "0.5".into()
        }
    );
    for source in [
        "write_typed u8 0",
        "write_u8 0",
        "write_u8 0 1 extra",
        "write_u8 0 (1 + 2]",
        "write_typed u8 0 1 +",
    ] {
        assert!(run(source).is_err(), "accepted {source}");
    }
}

#[test]
fn frame_watches_and_read_only_requests_support_flags_without_write_authority() {
    let doc = doc(&[0x83, 0]);
    let source = format!(
        "{DECL}function inspect access\nreturn flag_info(\"Access\",$access)\nendfunction\nlet access read_typed Access\ncall info inspect $access\npublish_value info $info"
    );
    let metadata = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "flags.bin".into(),
        source_generation: doc.source_generation(),
    };
    let environment =
        ScriptEnvironment::capture(&doc, metadata.clone(), ScriptPermissions::READ_ONLY);
    let line = source
        .lines()
        .position(|s| s.starts_with("return "))
        .unwrap()
        + 1;
    let mut pauses = 0;
    let result = debug_script_with_progress_in_environment(
        &doc,
        &request(&source),
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                breakpoints: vec![line],
                pause_on_entry: false,
                module_breakpoints: BTreeMap::new(),
            },
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(
                    state
                        .evaluate_value_watch("flag_info(\"Access\",$access).unknown_bits")
                        .unwrap(),
                    ScriptValue::Unsigned { value: 128 }
                );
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
    assert!(result.plan().edits.is_empty());
    let denied = StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::RunScript(request(&format!(
            "{DECL}write_typed Access 0 3"
        ))),
    };
    assert!(matches!(
        execute_structured_analysis(&doc, metadata, &denied, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied { .. }
        ))
    ));
}

#[test]
fn paired_external_examples_share_types_raw_masks_and_counters() {
    let doc = doc(&[0x83, 0, 0x12, 0x34]);
    let template =
        load_template_json(include_str!("../../../templates/named-flags-record.json")).unwrap();
    let result = execute_script_request(
        &doc,
        &request(include_str!(
            "../../../examples/scripts/named-flags-record.fobscript"
        )),
        None,
    )
    .unwrap();
    assert_eq!(result.types, template.document().types);
    assert_eq!(
        result.values["count"],
        ScriptValue::Unsigned { value: 0x1234 }
    );
    assert!(
        result.structure[0].children[0]
            .value
            .contains("unknown(0x80)")
    );
    let parsed = parse_document_with_template(&doc, &template, ParseLimits::default());
    assert_eq!(parsed.status, FieldStatus::Complete);
    assert!(
        parsed.fields[0].children[0]
            .r#type
            .contains("unknown(0x80)")
    );
    assert_eq!(template.span(), 4);
}
