use freeorbit_core::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn request(source: &str, modules: &[(&str, &str)]) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: modules
            .iter()
            .map(|(path, body)| (path.to_string(), body.to_string()))
            .collect(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn document() -> Document {
    Document::new(Arc::new(MemorySource::new(vec![1, 2, 0, 0])))
}
fn run(source: &str, modules: &[(&str, &str)]) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&document(), &request(source, modules), None)
}
fn environment(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "namespace.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}

#[test]
fn alias_import_discovery_preserves_paths_lines_and_legacy_imports() {
    let imports = script_imports(
        "\u{feff}# comment\r\nIMPORT \"lib/a.fobscript\" AS Left\r\nimport \"b.fobscript\"",
    )
    .unwrap();
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].module, "lib/a.fobscript");
    assert_eq!(imports[0].alias.as_deref(), Some("Left"));
    assert_eq!(imports[0].line, 2);
    assert_eq!(imports[1].alias, None);
    for suffix in [
        "as",
        "as A B",
        "as a::b",
        "as ../a",
        "as 中文",
        "extra",
        "as 1bad",
    ] {
        assert!(
            script_imports(&format!("import \"a.fobscript\" {suffix}")).is_err(),
            "{suffix}"
        );
    }
    assert!(script_imports(&format!("import \"a.fobscript\" as {}", "x".repeat(65))).is_err());
}

#[test]
fn independent_libraries_can_use_identical_function_and_type_names() {
    let le = "typedef Word u16le\nenum State Word\nmember Ready 513\nendenum\nfunction decode\nfield state State\nreturn $state\nendfunction";
    let be = "typedef Word u16be\nenum State Word\nmember Ready 258\nendenum\nfunction decode\nfield state State\nreturn $state\nendfunction";
    let result = run("import \"le.fobscript\" as Little\nimport \"be.fobscript\" as Big\ncall le Little::decode\nseek 0\ncall be Big::decode",
        &[("le.fobscript", le), ("be.fobscript", be)]).unwrap();
    assert_eq!(result.variables["le"], 513);
    assert_eq!(result.variables["be"], 258);
    assert_eq!(result.structure[0].r#type, "Little::State");
    assert_eq!(result.structure[0].value, "513 (Little::State.Ready)");
    assert_eq!(result.structure[1].value, "258 (Big::State.Ready)");
    assert_eq!(result.types.len(), 4);
    assert_eq!(result.modules, ["le.fobscript", "be.fobscript"]);
}

#[test]
fn repeated_aliases_share_an_instance_but_distinct_aliases_get_distinct_symbols() {
    let source = "typedef Word u8\nfunction size\nreturn sizeof(\"Word\")\nendfunction";
    let result = run("import \"lib.fobscript\" as A\nimport \"lib.fobscript\" as A\nimport \"lib.fobscript\" as B\ncall a A::size\ncall b B::size",
        &[("lib.fobscript", source)]).unwrap();
    assert_eq!(result.variables["a"], 1);
    assert_eq!(result.variables["b"], 1);
    assert_eq!(
        result.types.keys().cloned().collect::<Vec<_>>(),
        ["A::Word", "B::Word"]
    );
    assert_eq!(result.modules, ["lib.fobscript"]);
    assert_eq!(result.plan().types, result.types);
}

#[test]
fn nested_aliases_and_plain_dependencies_resolve_in_the_containing_namespace() {
    let result = run("import \"lib/outer.fobscript\" as App\ncall n App::decode", &[
        ("lib/outer.fobscript", "import \"base.fobscript\" as Wire\nimport \"helper.fobscript\"\ntypedef Word Wire::Word\nrecord_type Packet\nmember value Word\nendrecord\nfunction decode\ncall n helper\nlet p read_typed Packet\nreturn $p.value + $n\nendfunction"),
        ("lib/base.fobscript", "typedef Word u16le"),
        ("lib/helper.fobscript", "function helper\nreturn 3\nendfunction")]).unwrap();
    assert_eq!(result.variables["n"], 516);
    assert!(result.types.contains_key("App::Packet"));
    assert!(result.types.contains_key("App::Wire::Word"));
    assert_eq!(
        result.modules,
        [
            "lib/base.fobscript",
            "lib/helper.fobscript",
            "lib/outer.fobscript"
        ]
    );
}

const PACKET: &str = "flags Bits u8\nmember Read 1\nendflags\nunion_type Value\nmember bits Bits\nmember word u16le\nendunion\nrecord_type Packet\nmember tag u8\nmember payload Value\nendrecord\nfunction inspect\nlet p read_typed Packet\nlet metadata record(\"size\", sizeof(\"Packet\"), \"offset\", offsetof(\"Packet\",\"payload\"), \"flags\", flag_info(\"Bits\",$p.payload.bits).value)\npublish_value metadata $metadata\nreturn $p\nendfunction\nfunction change offset mask\nwrite_union Value bits $offset $mask\nreturn $mask\nendfunction";

#[test]
fn namespaced_records_unions_flags_queries_and_atomic_selected_writes_share_one_catalog() {
    let mut document = document();
    let req = request(
        "import \"packet.fobscript\" as Wire\ncall packet Wire::inspect\ncall changed Wire::change 1 $Wire::Bits.Read",
        &[("packet.fobscript", PACKET)],
    );
    let result = execute_script_request(&document, &req, None).unwrap();
    assert_eq!(result.variables["changed"], 1);
    assert_eq!(result.bytes_changed, 1);
    assert_eq!(document.read(0, 4).unwrap(), [1, 2, 0, 0]);
    assert_eq!(result.results[0].name, "metadata");
    let ScriptResultValue::Value {
        value: ScriptValue::Record { fields },
    } = &result.results[0].value
    else {
        panic!("metadata record")
    };
    assert_eq!(fields["size"], ScriptValue::from(3));
    assert_eq!(fields["offset"], ScriptValue::from(1));
    assert_eq!(fields["flags"], ScriptValue::from(2));
    apply_script_execution(&mut document, &result).unwrap();
    assert_eq!(document.read(0, 4).unwrap(), [1, 1, 0, 0]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 4).unwrap(), [1, 2, 0, 0]);
}

#[test]
fn library_short_names_do_not_accidentally_capture_global_functions_or_types() {
    let functions = run(
        "import \"lib.fobscript\" as N\nfunction helper\nreturn 9\nendfunction\ncall n N::f",
        &[(
            "lib.fobscript",
            "function f\ncall n helper\nreturn $n\nendfunction",
        )],
    )
    .unwrap_err();
    assert!(functions.to_string().contains("N::helper"));
    let types = run(
        "import \"lib.fobscript\" as N\ntypedef Word u8\ncall n N::f",
        &[(
            "lib.fobscript",
            "function f\nreturn sizeof(\"Word\")\nendfunction",
        )],
    )
    .unwrap_err();
    assert!(types.to_string().contains("N::Word"));
}

#[test]
fn explicit_absolute_references_allow_deliberate_cross_namespace_use() {
    let result = run("import \"lib.fobscript\" as N\nenum Mode u8\nmember Ready 7\nendenum\ntypedef Word u16le\nfunction helper\nreturn 9\nendfunction\ncall n N::f",
        &[("lib.fobscript", "typedef Alias ::Word\nfunction f\ncall n ::helper\nreturn $n + sizeof(\"Alias\") + $::Mode.Ready\nendfunction")]).unwrap();
    assert_eq!(result.variables["n"], 18);
}

#[test]
fn source_literals_record_keys_and_local_names_are_not_textually_rewritten() {
    let result = run("import \"lib.fobscript\" as N\ncall row N::f 4", &[("lib.fobscript",
        "enum State u8\nmember Ready 1\nendenum\nfunction f State\nlet row {\"State\": $State, \"text\": \"State $State.Ready sizeof(Word)\"}\nreturn $row\nendfunction")]).unwrap();
    let ScriptValue::Record { fields } = &result.values["row"] else {
        panic!("record")
    };
    assert_eq!(fields["State"], ScriptValue::from(4));
    assert_eq!(
        fields["text"],
        ScriptValue::Text {
            value: "State $State.Ready sizeof(Word)".into()
        }
    );
}

#[test]
fn namespace_collisions_and_cycles_fail_before_execution() {
    let error = run(
        "import \"a.fobscript\" as N\nimport \"b.fobscript\" as N\nwrite 0 FF",
        &[
            ("a.fobscript", "typedef Word u8"),
            ("b.fobscript", "typedef Word u16le"),
        ],
    )
    .unwrap_err();
    assert!(matches!(error, ScriptError::Syntax { line: 2, .. }));
    assert!(
        run(
            "import \"a.fobscript\" as N",
            &[("a.fobscript", "import \"a.fobscript\" as Again")]
        )
        .unwrap_err()
        .to_string()
        .contains("cyclic import")
    );
}

#[test]
fn expanded_instances_keep_the_source_budget_and_are_not_new_execution_grants() {
    let imports = (0..30)
        .map(|index| format!("import \"lib.fobscript\" as N{index}\n"))
        .collect::<String>();
    let library = format!("#{}\ntypedef Word u8", "x".repeat(3000));
    let req = request(&imports, &[("lib.fobscript", &library)]);
    assert!(req.validate().is_ok());
    assert!(matches!(
        req.validate_imports(None),
        Err(ScriptError::SourceLimit { .. })
    ));
}

#[test]
fn small_source_limits_do_not_charge_fixed_linker_allocations_as_source_text() {
    for root in [
        "import \"x.fobscript\"\ncall n f",
        "import \"x.fobscript\" as N\ncall n N::f",
    ] {
        let mut req = request(
            root,
            &[("x.fobscript", "function f\nreturn 1\nendfunction")],
        );
        req.limits.source_bytes = 96;
        assert!(req.validate().is_ok());
        assert_eq!(
            execute_script_request(&document(), &req, None)
                .unwrap()
                .variables["n"],
            1
        );
    }
}

#[test]
fn aliases_preserve_permissions_and_write_without_read_still_needs_no_read_grant() {
    let doc = document();
    let req = request(
        "import \"packet.fobscript\" as Wire\ncall n Wire::change 1 $Wire::Bits.Read",
        &[("packet.fobscript", PACKET)],
    );
    let denied = execute_script_request_in_environment(
        &doc,
        &req,
        &environment(&doc, ScriptPermissions::READ_ONLY),
        None,
    )
    .unwrap_err();
    assert!(
        matches!(denied, ScriptError::Module { error, .. } if matches!(*error, ScriptError::PermissionDenied { .. }))
    );
    let permissions = ScriptPermissions {
        read_bytes: false,
        inspect_session: false,
        inspect_regions: false,
        edit_overlay: true,
    };
    let result =
        execute_script_request_in_environment(&doc, &req, &environment(&doc, permissions), None)
            .unwrap();
    assert_eq!(result.bytes_changed, 1);
    assert!(!doc.can_undo());
}

#[test]
fn physical_breakpoints_visit_each_alias_and_watches_use_the_selected_frame_namespace() {
    let doc = document();
    let req = request(
        "import \"lib.fobscript\" as Left\nimport \"lib.fobscript\" as Right\ncall a Left::f\ncall b Right::f",
        &[(
            "lib.fobscript",
            "typedef Word u8\nfunction f\nlet n sizeof(\"Word\")\nreturn $n\nendfunction",
        )],
    );
    let options = ScriptDebugOptions {
        pause_on_entry: false,
        breakpoints: vec![],
        module_breakpoints: BTreeMap::from([("lib.fobscript".into(), vec![3])]),
    };
    let mut namespaces = Vec::new();
    let mut callback = |state: ScriptDebugState| {
        assert_eq!(state.source.as_deref(), Some("lib.fobscript"));
        assert_eq!(state.line, 3);
        assert_eq!(state.evaluate_watch("sizeof(\"Word\")").unwrap(), 1);
        assert_eq!(
            state
                .evaluate_frame_watch(0, "sizeof(\"Left::Word\")")
                .unwrap(),
            1
        );
        assert!(state.evaluate_frame_watch(0, "sizeof(\"Word\")").is_err());
        assert_eq!(
            state.evaluate_frame_watch(1, "sizeof(\"Word\")").unwrap(),
            1
        );
        assert_eq!(state.frames[1].name, format!("{}::f", state.namespace));
        let copy: ScriptDebugState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(copy, state);
        namespaces.push(state.namespace);
        Ok(ScriptDebugCommand::Continue)
    };
    debug_script_with_progress_in_environment(
        &doc,
        &req,
        &environment(&doc, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut callback,
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(namespaces, ["Left", "Right"]);
}

#[test]
fn logical_breakpoint_budget_does_not_count_a_shared_library_location_once_per_alias() {
    let doc = document();
    let imports = (0..64)
        .map(|index| format!("import \"lib.fobscript\" as N{index}\n"))
        .collect::<String>();
    let calls = (0..64)
        .map(|index| format!("call v{index} N{index}::f\n"))
        .collect::<String>();
    let req = request(
        &(imports + &calls),
        &[("lib.fobscript", "function f\nreturn 1\nendfunction")],
    );
    let options = ScriptDebugOptions {
        pause_on_entry: false,
        breakpoints: vec![65],
        module_breakpoints: BTreeMap::from([("lib.fobscript".into(), vec![2])]),
    };
    let mut pauses = 0;
    let mut callback = |_state| {
        pauses += 1;
        Ok(ScriptDebugCommand::Continue)
    };
    debug_script_with_progress_in_environment(
        &doc,
        &req,
        &environment(&doc, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut callback,
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(pauses, 65);
}

#[test]
fn namespaced_types_are_shared_with_json_templates_without_a_new_host_parser() {
    let source = serde_json::json!({"schema_version":1,"id":"qualified.record","name":"Qualified record",
        "types":{"Wire::Code":{"kind":"enum","storage":"u8","members":{"Ready":"1"}},
            "Wire::Packet":{"kind":"record","fields":[{"name":"state","type":"Wire::Code"}]}},
        "fields":[{"id":"packet","name":"Packet","at":0,"kind":{"type":"named","name":"Wire::Packet"}}]}).to_string();
    let compiled = load_template_json(&source).unwrap();
    let analysis = parse_document_with_template(&document(), &compiled, Default::default());
    assert_eq!(analysis.fields[0].children[0].value, "1");
    assert_eq!(
        analysis.fields[0].children[0].r#type,
        "Wire::Code (Wire::Code.Ready)"
    );
    assert_eq!(analysis.fields[0].children[0].dtype, Some(ScalarType::U8));
}

#[test]
fn namespace_depth_boundary_qualified_metadata_and_cycles_remain_bounded() {
    let mut req = request("import \"m0.fobscript\" as N\n", &[]);
    for index in 0..16 {
        req.modules.insert(
            format!("m{index}.fobscript"),
            if index == 15 {
                "typedef Word u8\nfunction f\nreturn sizeof(\"Word\")\nendfunction".into()
            } else {
                format!("import \"m{}.fobscript\" as N", index + 1)
            },
        );
    }
    let scope = std::iter::repeat_n("N", 16).collect::<Vec<_>>().join("::");
    req.source.push_str(&format!("call n {scope}::f"));
    assert_eq!(
        execute_script_request(&document(), &req, None)
            .unwrap()
            .variables["n"],
        1
    );
    req.modules.insert(
        "m15.fobscript".into(),
        "import \"m16.fobscript\" as N".into(),
    );
    req.modules
        .insert("m16.fobscript".into(), "typedef Word u8".into());
    assert!(req.validate_imports(None).is_err());
    for definitions in [
        serde_json::json!({"A::T":{"kind":"alias","target":"A::U"},"A::U":{"kind":"alias","target":"A::T"}}),
        serde_json::json!({"A::T":{"kind":"record","fields":[{"name":"bad::field","type":"u8"}]}}),
        serde_json::json!({"A:::T":{"kind":"alias","target":"u8"}}),
    ] {
        let types = serde_json::from_value(definitions).unwrap();
        assert!(NamedTypeRegistry::compile(&types).is_err());
    }
}

#[test]
fn namespace_plans_are_still_snapshot_bound_and_untrusted_json_is_bounded() {
    let mut doc = document();
    let req = request(
        "import \"lib.fobscript\" as N\ncall n N::f",
        &[(
            "lib.fobscript",
            "function f\nwrite 0 FF\nreturn 1\nendfunction",
        )],
    );
    let loaded = load_script_request_json(&serde_json::to_string(&req).unwrap()).unwrap();
    assert_eq!(loaded, req);
    let result = execute_script_request(&doc, &loaded, None).unwrap();
    doc.overwrite(2, &[9]).unwrap();
    assert!(apply_script_execution(&mut doc, &result).is_err());
    assert_eq!(doc.read(0, 3).unwrap(), [1, 2, 9]);
    let cancel = std::sync::atomic::AtomicBool::new(true);
    assert!(matches!(
        req.validate_imports(Some(&cancel)),
        Err(ScriptError::Cancelled)
    ));
}

#[test]
fn namespace_calls_share_recursion_statement_and_access_limits() {
    let mut req = request(
        "import \"lib.fobscript\" as N\ncall n N::again",
        &[(
            "lib.fobscript",
            "function again\ncall n again\nreturn $n\nendfunction",
        )],
    );
    req.limits.statements = 4;
    assert!(matches!(
        execute_script_request(&document(), &req, None),
        Err(ScriptError::StatementLimit { limit: 4 })
    ));
    req.limits = ScriptLimits::default();
    assert!(
        matches!(execute_script_request(&document(), &req, None), Err(ScriptError::Module { error, .. }) if matches!(*error, ScriptError::CallDepthLimit { .. }))
    );
    let mut req = request(
        "import \"lib.fobscript\" as N\ncall a N::read\nseek 0\ncall b N::read",
        &[(
            "lib.fobscript",
            "typedef Word u16le\nfunction read\nlet n read_typed Word\nreturn $n\nendfunction",
        )],
    );
    req.limits.bytes_accessed = 3;
    assert!(matches!(
        execute_script_request(&document(), &req, None),
        Err(ScriptError::AccessLimit { limit: 3 })
    ));
}

#[test]
fn paired_external_namespace_examples_share_the_exact_type_catalog() {
    let base = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/scripts/namespaces/"
    );
    let req = request(
        &std::fs::read_to_string(format!("{base}record-inspector.fobscript")).unwrap(),
        &[
            (
                "lib/common.fobscript",
                &std::fs::read_to_string(format!("{base}lib/common.fobscript")).unwrap(),
            ),
            (
                "lib/little.fobscript",
                &std::fs::read_to_string(format!("{base}lib/little.fobscript")).unwrap(),
            ),
            (
                "lib/big.fobscript",
                &std::fs::read_to_string(format!("{base}lib/big.fobscript")).unwrap(),
            ),
        ],
    );
    let doc = Document::new(Arc::new(MemorySource::new(vec![1, 2, 3])));
    let result = execute_script_request(&doc, &req, None).unwrap();
    let compiled =
        load_template_json(include_str!("../../../templates/namespaced-record.json")).unwrap();
    assert_eq!(result.types, compiled.document().types);
    assert_eq!(result.variables["little_width"], 3);
    assert!(result.output.contains("Little=513, Big=258"));
    let fields = parse_document_with_template(&doc, &compiled, Default::default()).fields;
    assert_eq!(fields[0].children[0].value, "513");
    assert_eq!(fields[1].children[0].value, "258");
}
