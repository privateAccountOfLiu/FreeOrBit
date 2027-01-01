use freeorbit_core::*;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

const TYPES: &str = "typedef Packet Rows\narray_type Rows Entry 2\nrecord_type Entry\nmember z_id u16be\nmember a_state State\nendrecord\nenum State i8\nmember Error -1\nmember Ready 1\nendenum\n";
fn definitions() -> BTreeMap<String, NamedTypeDefinition> {
    serde_json::from_value(json!({
        "Packet":{"kind":"alias","target":"Rows"},
        "Rows":{"kind":"array","element":"Entry","count":2},
        "Entry":{"kind":"record","fields":[{"name":"z_id","type":"u16be"},{"name":"a_state","type":"State"}]},
        "State":{"kind":"enum","storage":"i8","members":{"Error":"-1","Ready":"1"}}
    })).unwrap()
}
fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
        modules: BTreeMap::new(),
    }
}
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&document(&[0; 64]), &request(source), None)
}

#[test]
fn typed_script_bitfield_preserves_raw_bits_and_rejects_bulk_writes() {
    let source = "bitfield_type Status u16be\nslice mode 12 3\nslice low 0 4\nendbitfield\nlet status read_typed Status\nlet mode $status.mode\nlet raw $status.__raw";
    let doc = document(&[0xd1, 0x27]);
    let execution = execute_script_request(&doc, &request(source), None).unwrap();
    assert_eq!(execution.values["mode"], ScriptValue::Unsigned { value: 5 });
    assert_eq!(
        execution.values["raw"],
        ScriptValue::Unsigned { value: 0xd127 }
    );
    assert!(
        execute_script_request(
            &doc,
            &request(&format!("{source}\nwrite_typed Status 0 $status")),
            None,
        )
        .unwrap_err()
        .to_string()
        .contains("read-only")
    );
    assert!(run("bitfield_type Bad u8\nslice a 0 2\nslice b 1 2\nendbitfield").is_err());
    let mut imported = request(
        "import \"bits.fobscript\" as Bits\nlet status read_typed Bits::Status\nlet mode $status.mode",
    );
    imported.modules.insert(
        "bits.fobscript".into(),
        "bitfield_type Status u16be\nslice mode 12 3\nendbitfield".into(),
    );
    let execution = execute_script_request(&doc, &imported, None).unwrap();
    assert_eq!(execution.values["mode"], ScriptValue::Unsigned { value: 5 });
}
fn template() -> serde_json::Value {
    json!({"schema_version":1,"id":"packed","name":"Packed records", "types":definitions(),
        "fields":[{"id":"packet","name":"Packet","at":0,"kind":{"type":"named","name":"Packet"}},
        {"id":"tail","name":"Tail","at":6,"kind":{"type":"scalar","dtype":"u8"}}]})
}

#[test]
fn shared_registry_preserves_order_aliases_sizes_and_enum_storage() {
    let types = NamedTypeRegistry::compile(&definitions()).unwrap();
    assert_eq!(types.byte_size("Packet").unwrap(), 6);
    assert_eq!(types.expanded_nodes("Packet").unwrap(), 7);
    assert_eq!(
        types.shape("Packet").unwrap(),
        NamedTypeShape::Array {
            element: "Entry",
            count: 2
        }
    );
    let NamedTypeShape::Record(fields) = types.shape("Entry").unwrap() else {
        panic!()
    };
    assert_eq!(fields[0].name, "z_id");
    assert!(types.scalar_type("Packet").is_err());
    assert_eq!(types.constant("State.Error"), Some((ScalarType::I8, -1)));
    assert!(types.constant("Entry.z_id").is_none());
    assert_eq!(types.byte_size("U64BE").unwrap(), 8);
    assert_eq!(types.expanded_nodes("u8").unwrap(), 1);
    assert!(types.shape("Missing").is_err());
}

#[test]
fn graph_validation_rejects_unused_cycles_duplicates_missing_types_and_composite_enums() {
    for raw in [
        json!({"R":{"kind":"record","fields":[{"name":"next","type":"R"}]}}),
        json!({"R":{"kind":"record","fields":[{"name":"next","type":"A"}]},"A":{"kind":"array","element":"R","count":0}}),
        json!({"R":{"kind":"record","fields":[{"name":"x","type":"u8"},{"name":"x","type":"u16be"}]}}),
        json!({"A":{"kind":"array","element":"Missing","count":0}}),
        json!({"A":{"kind":"array","element":"u8","count":1025}}),
        json!({"R":{"kind":"record","fields":[]},"E":{"kind":"enum","storage":"R","members":{"A":"0"}}}),
        json!({"R":{"kind":"record","fields":[{"name":"bad.name","type":"u8"}]}}),
    ] {
        let defs = serde_json::from_value(raw.clone()).unwrap();
        assert!(NamedTypeRegistry::compile(&defs).is_err(), "accepted {raw}");
    }
}

#[test]
fn cached_layout_depth_is_checked_for_every_dependency_path() {
    let mut defs = BTreeMap::new();
    for index in 0..33 {
        defs.insert(
            format!("T{index:02}"),
            NamedTypeDefinition::Record {
                fields: vec![NamedTypeField::new(
                    "value",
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
fn layout_arithmetic_overflow_is_rejected_without_expanding_arrays() {
    let mut defs = BTreeMap::new();
    for index in 0..7 {
        defs.insert(
            format!("A{index}"),
            NamedTypeDefinition::Array {
                element: if index == 0 {
                    "u64be".into()
                } else {
                    format!("A{}", index - 1)
                },
                count: 1024,
            },
        );
    }
    assert!(NamedTypeRegistry::compile(&defs).is_err());
}

#[test]
fn script_reads_whole_layout_with_endian_and_cursor_semantics() {
    let source = format!(
        "{TYPES}let rows read_typed Packet\nlet first $rows[0].z_id\nlet second $rows[1].a_state\nlet again read_typed_at Packet 0\nlet width sizeof(\"Packet\")\npublish_value packet $rows"
    );
    let result = execute_script_request(
        &document(&[0x12, 0x34, 255, 0xAB, 0xCD, 1]),
        &request(&source),
        None,
    )
    .unwrap();
    assert_eq!(result.cursor, 6);
    assert_eq!(
        result.values["first"],
        ScriptValue::Unsigned { value: 0x1234 }
    );
    assert_eq!(result.values["second"], ScriptValue::Signed { value: 1 });
    assert_eq!(result.values["width"], ScriptValue::Unsigned { value: 6 });
    assert_eq!(result.values["rows"], result.values["again"]);
    assert_eq!(result.types, definitions());
    let plan = result.plan();
    assert_eq!(
        plan,
        serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap()
    );
}

#[test]
fn typed_writes_use_declared_order_then_apply_as_one_undo_transaction() {
    let source = format!(
        "{TYPES}let rows [{{a_state:$State.Error,z_id:0x1234}},{{z_id:0xABCD,a_state:$State.Ready}}]\nwrite_typed Packet 0 $rows\nlet reread read_typed_at Packet 0"
    );
    let mut doc = document(&[0; 8]);
    let result = execute_script_request(&doc, &request(&source), None).unwrap();
    assert_eq!(result.values["rows"], result.values["reread"]);
    assert_eq!(doc.read(0, 8).unwrap(), vec![0; 8]);
    apply_script_execution(&mut doc, &result).unwrap();
    assert_eq!(
        doc.read(0, 8).unwrap(),
        vec![0x12, 0x34, 255, 0xAB, 0xCD, 1, 0, 0]
    );
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 8).unwrap(), vec![0; 8]);
    assert!(!doc.can_undo());
}

#[test]
fn shape_mismatch_scalar_overflow_and_failed_tail_do_not_commit_any_edit() {
    for expr in [
        "[]",
        "[{z_id:1,a_state:0}]",
        "[{z_id:1},{z_id:2,a_state:0}]",
        "[{z_id:1,a_state:0,extra:2},{z_id:2,a_state:0}]",
        "[{z_id:65536,a_state:0},{z_id:2,a_state:0}]",
        "[{z_id:1,a_state:128},{z_id:2,a_state:0}]",
        "[{z_id:\"1\",a_state:0},{z_id:2,a_state:0}]",
        "[{z_id:1.0,a_state:0},{z_id:2,a_state:0}]",
    ] {
        let doc = document(&[0; 8]);
        let source = format!("{TYPES}write 7 AA\nwrite_typed Packet 0 {expr}");
        assert!(
            execute_script_request(&doc, &request(&source), None).is_err(),
            "accepted {expr}"
        );
        assert_eq!(doc.read(0, 8).unwrap(), vec![0; 8]);
        assert!(!doc.can_undo());
    }
}

#[test]
fn composite_float_writes_preserve_scalar_overflow_and_nonfinite_policy() {
    let declarations = "record_type R\nmember ratio f32be\nendrecord\n";
    for expr in ["{ratio:1e100}", "{ratio:1e-100}", "{ratio:\"0.5\"}"] {
        assert!(run(&format!("{declarations}write_typed R 0 {expr}")).is_err());
    }
    let result = run(&format!(
        "{declarations}write_typed R 0 {{ratio:0.5}}\nlet r read_typed R"
    ))
    .unwrap();
    assert!(
        matches!(&result.values["r"], ScriptValue::Record { fields } if fields["ratio"] == ScriptValue::Float { value: "0.5".into() })
    );
    let doc = document(&[0x7F, 0xC0, 0, 0]);
    assert!(
        execute_script_request(
            &doc,
            &request(&format!("{declarations}let r read_typed R")),
            None
        )
        .is_ok()
    );
    assert!(
        execute_script_request(
            &doc,
            &request(&format!(
                "{declarations}let r read_typed R\nwrite_typed R 0 $r"
            )),
            None
        )
        .is_err()
    );
}

#[test]
fn typed_reads_enforce_full_range_and_access_budget() {
    let req = request(&format!("{TYPES}let r read_typed Packet"));
    assert!(execute_script_request(&document(&[0; 5]), &req, None).is_err());
    let req = ScriptRequest {
        limits: ScriptLimits {
            bytes_accessed: 5,
            ..ScriptLimits::default()
        },
        ..req
    };
    assert!(matches!(
        execute_script_request(&document(&[0; 6]), &req, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn oversized_nested_values_are_rejected_even_with_tiny_zero_sized_storage() {
    let source = "record_type Empty\nendrecord\narray_type Many Empty 1024\narray_type TooMany Many 2\nlet r read_typed TooMany";
    assert!(run(source).is_err());
    let fields: String = (0..256).map(|i| format!("member f{i} Empty\n")).collect();
    let source = format!(
        "record_type Empty\nendrecord\nrecord_type Wide\n{fields}endrecord\narray_type Rows Wide 4\nlet r read_typed Rows"
    );
    assert!(run(&source).is_err());
}

#[test]
fn declarations_are_top_level_only_and_never_execute() {
    for source in [
        "record_type R\nmember x u8",
        "endrecord",
        "record_type R\nwrite 0 FF\nendrecord",
        "record_type R\nmember x u8\nmember x i8\nendrecord",
        "array_type A u8 -1",
        "array_type A u8 $count",
        "if_eq 0 1\narray_type A u8 2\nendif",
        "function f\nrecord_type R\nendrecord\nendfunction",
    ] {
        assert!(run(source).is_err(), "accepted {source}");
    }
    assert_eq!(
        run(&format!("{TYPES}let n sizeof(\"Packet\")"))
            .unwrap()
            .statements,
        1
    );
}

#[test]
fn imported_type_layouts_are_forward_resolved_and_keep_original_error_locations() {
    let mut req = request("import \"types.fobscript\"\nlet r read_typed Packet");
    req.modules.insert("types.fobscript".into(), TYPES.into());
    assert!(execute_script_request(&document(&[0; 6]), &req, None).is_ok());
    req.modules.insert(
        "types.fobscript".into(),
        "record_type R\nmember x Missing\nendrecord\n".into(),
    );
    let error = execute_script_request(&document(&[0; 6]), &req, None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("types.fobscript") && error.contains("line 1"),
        "{error}"
    );
    assert!(script_imports("record_type R\nimport \"types.fobscript\"\nendrecord").is_err());
}

#[test]
fn json_template_preserves_named_array_record_ranges_and_editable_leaves() {
    let compiled = load_template_json(&template().to_string()).unwrap();
    assert_eq!(compiled.span(), 7);
    let analysis = parse_document_with_template(
        &document(&[0x12, 0x34, 255, 0xAB, 0xCD, 1, 99]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    let root = &analysis.fields[0];
    assert_eq!(
        (root.r#type.as_str(), root.offset, root.size),
        ("Packet", 0, 6)
    );
    assert_eq!(root.children[1].r#type, "Entry");
    let leaf = &root.children[1].children[0];
    assert_eq!(
        (
            leaf.path.as_str(),
            leaf.offset,
            leaf.size,
            leaf.value.as_str()
        ),
        ("packet[1].z_id", 3, 2, "43981")
    );
    assert_eq!(leaf.dtype, Some(ScalarType::U16be));
    assert_eq!(root.children[0].children[1].r#type, "State (State.Error)");
    assert_eq!(analysis.fields[1].value, "99");
    assert_eq!(
        encode_scalar_value(leaf.dtype.unwrap(), "1").unwrap(),
        vec![0, 1]
    );
}

#[test]
fn named_layouts_inside_legacy_repeats_keep_their_full_stride() {
    let mut raw = template();
    raw["fields"] = json!([{"id":"packets","name":"Packets","at":0,"kind":{"type":"repeat","count":2,"item":{"id":"packet","name":"Packet","at":0,"kind":{"type":"named","name":"Packet"}}}}]);
    let compiled = load_template_json(&raw.to_string()).unwrap();
    assert_eq!(compiled.span(), 12);
    let analysis =
        parse_document_with_template(&document(&[0; 12]), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].children[1].offset, 6);
    assert_eq!(analysis.fields[0].children[1].size, 6);
}

#[test]
fn truncation_propagates_through_composite_fields_without_fabricated_values() {
    let compiled = load_template_json(&template().to_string()).unwrap();
    let analysis = parse_document_with_template(
        &document(&[0x12, 0x34, 255, 0xAB]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].status, FieldStatus::Truncated);
    assert_eq!(
        analysis.fields[0].children[1].children[0].status,
        FieldStatus::Truncated
    );
    assert_ne!(analysis.fields[0].children[1].children[0].value, "43981");
}

#[test]
fn source_roundtrips_exclude_caches_and_reject_forged_cache_json() {
    let mut raw = template();
    let compiled = load_template_json(&raw.to_string()).unwrap();
    let saved = serde_json::to_string(compiled.document()).unwrap();
    assert!(saved.contains("\"type\":\"named\""));
    assert!(!saved.contains("resolved"));
    assert_eq!(compiled, load_template_json(&saved).unwrap());
    raw["fields"][0]["kind"]["resolved"] = json!({"type":"scalar","dtype":"u8"});
    assert!(load_template_json(&raw.to_string()).is_err());
    let mut original = compiled.document().clone();
    if let TemplateFieldKind::Named { resolved, .. } = &mut original.fields[0].kind {
        *resolved = Some(Box::new(TemplateFieldKind::Scalar {
            dtype: ScalarType::U8,
        }));
    }
    assert_eq!(compile_template(original).unwrap().span(), 7);
}

#[test]
fn empty_records_arrays_and_zero_sized_elements_have_consistent_extents() {
    let source = "record_type Empty\nendrecord\narray_type Zero u8 0\narray_type Voids Empty 2\nlet empty read_typed Empty\nlet zero read_typed Zero\nlet voids read_typed Voids\nwrite_typed Voids 0 $voids\nlet width sizeof(\"Voids\")";
    let execution = execute_script_request(&document(&[]), &request(source), None).unwrap();
    assert_eq!(execution.cursor, 0);
    let raw = json!({"schema_version":1,"id":"empty","name":"Empty","types":execution.types,
        "fields":[{"id":"empty","name":"Empty","at":0,"kind":{"type":"named","name":"Empty"}},
        {"id":"zero","name":"Zero","at":0,"kind":{"type":"named","name":"Zero"}},
        {"id":"voids","name":"Voids","at":0,"kind":{"type":"named","name":"Voids"}}]});
    let compiled = load_template_json(&raw.to_string()).unwrap();
    assert_eq!(compiled.span(), 0);
    let analysis = parse_document_with_template(&document(&[]), &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[2].children.len(), 2);
    assert_eq!(analysis.fields[1].value, "0");
}

#[test]
fn analysis_interface_remains_read_only_with_shared_composite_types() {
    let doc = document(&[0; 6]);
    let metadata = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "packed.bin".into(),
        source_generation: doc.source_generation(),
    };
    let make = |source: String| StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::RunScript(request(&source)),
    };
    let result = execute_structured_analysis(
        &doc,
        metadata.clone(),
        &make(format!(
            "{TYPES}let rows read_typed Packet\npublish_value rows $rows"
        )),
        None,
    )
    .unwrap();
    assert!(
        matches!(result, StructuredAnalysisResult::Script(plan) if plan.types == definitions() && plan.edits.is_empty())
    );
    assert!(matches!(
        execute_structured_analysis(
            &doc,
            metadata,
            &make(format!(
                "{TYPES}let rows read_typed Packet\nwrite_typed Packet 0 $rows"
            )),
            None
        ),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied { .. }
        ))
    ));
}

#[test]
fn shared_examples_and_schema_roundtrip_match_the_binary_layout() {
    let doc = document(&[0x12, 0x34, 255, 0xAB, 0xCD, 1]);
    let compiled =
        load_template_json(include_str!("../../../templates/packed-types-record.json")).unwrap();
    let result = execute_script_request(
        &doc,
        &request(include_str!(
            "../../../examples/scripts/packed-types-record.fobscript"
        )),
        None,
    )
    .unwrap();
    assert_eq!(result.types, compiled.document().types);
    assert_eq!(result.values["width"], ScriptValue::Unsigned { value: 6 });
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../templates/schema-v1.json")).unwrap();
    let named_array = schema["$defs"]["namedType"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variant| variant["properties"]["kind"]["const"] == "array")
        .unwrap();
    assert_eq!(named_array["properties"]["count"]["maximum"], 1024);
    assert_eq!(
        parse_document_with_template(&doc, &compiled, ParseLimits::default()).status,
        FieldStatus::Complete
    );
}

#[test]
fn script_debugger_observes_typed_records_in_function_watches_without_metadata_stops() {
    let doc = document(&[0x12, 0x34, 255, 0xAB, 0xCD, 1]);
    let source = include_str!("../../../examples/scripts/packed-types-record.fobscript");
    let line = source
        .lines()
        .position(|s| s.starts_with("return {count:"))
        .unwrap()
        + 1;
    let options = ScriptDebugOptions {
        breakpoints: vec![line],
        pause_on_entry: false,
        module_breakpoints: BTreeMap::new(),
    };
    let environment = ScriptEnvironment::capture(
        &doc,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "packed.bin".into(),
            source_generation: doc.source_generation(),
        },
        ScriptPermissions::READ_ONLY,
    );
    let mut pauses = Vec::new();
    let execution = debug_script_with_progress_in_environment(
        &doc,
        &request(source),
        &environment,
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(state.line, line);
                assert_eq!(
                    state
                        .evaluate_value_watch("$rows[1].id + sizeof(\"Packet\")")
                        .unwrap(),
                    ScriptValue::Unsigned { value: 0xABCD + 6 }
                );
                assert_eq!(state.types, execution_type_definitions());
                let restored: ScriptDebugState =
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
                assert_eq!(state, restored);
                pauses.push(state);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(pauses.len(), 1);
    assert!(execution.plan().edits.is_empty());
}

fn execution_type_definitions() -> BTreeMap<String, NamedTypeDefinition> {
    load_template_json(include_str!("../../../templates/packed-types-record.json"))
        .unwrap()
        .document()
        .types
        .clone()
}

#[test]
fn template_debugger_keeps_nominal_labels_indexed_paths_and_single_hook_per_field() {
    let doc = document(&[0x12, 0x34, 255, 0xAB, 0xCD, 1, 99]);
    let compiled = load_template_json(&template().to_string()).unwrap();
    let request = TemplateParseRequest {
        template: compiled.document().clone(),
        limits: ParseLimits::default(),
    };
    let mut paths = Vec::new();
    let stepped = debug_document_with_template_request(
        &doc,
        &request,
        None,
        TemplateDebugControl {
            options: &TemplateDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.path == "packet" {
                    assert_eq!(state.kind, "Packet");
                }
                if state.path == "packet[0]" {
                    assert_eq!(state.kind, "Entry");
                }
                paths.push(state.path);
                Ok(TemplateDebugCommand::StepInto)
            },
        },
    )
    .unwrap();
    assert_eq!(
        stepped,
        parse_document_with_template(&doc, &compiled, ParseLimits::default())
    );
    assert_eq!(
        paths,
        [
            "packet",
            "packet[0]",
            "packet[0].z_id",
            "packet[0].a_state",
            "packet[1]",
            "packet[1].z_id",
            "packet[1].a_state",
            "tail"
        ]
    );
}

#[test]
fn zero_byte_layouts_still_enforce_retained_container_memory_limits() {
    let source =
        "record_type Empty\nendrecord\narray_type Many Empty 1024\nlet values read_typed Many";
    assert!(execute_script_request(&document(&[]), &request(source), None).is_err());
}
