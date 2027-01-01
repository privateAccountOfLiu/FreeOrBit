use freeorbit_core::*;
use std::collections::BTreeMap;
use std::sync::{Arc, atomic::AtomicBool};

fn request(source: &str, modules: &[(&str, &str)]) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: modules
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn document() -> Document {
    Document::new(Arc::new(MemorySource::new(vec![1, 2, 0, 0])))
}
fn environment(doc: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(doc, metadata(doc), permissions)
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "record.bin".into(),
        source_generation: doc.source_generation(),
    }
}
fn run(source: &str, modules: &[(&str, &str)]) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&document(), &request(source, modules), None)
}
fn debug(
    req: &ScriptRequest,
    options: &ScriptDebugOptions,
    mut pause: impl FnMut(ScriptDebugState) -> ScriptDebugCommand,
) -> Result<ScriptExecution, ScriptError> {
    let doc = document();
    let mut callback = |state| Ok(pause(state));
    debug_script_with_progress_in_environment(
        &doc,
        req,
        &environment(&doc, ScriptPermissions::DESKTOP),
        None,
        ScriptDebugControl {
            options,
            pause_requested: None,
            on_pause: &mut callback,
        },
        |_, _| {},
    )
}

#[test]
fn imports_are_metadata_and_functions_types_and_constants_link_forward() {
    let result = run("import \"lib/record.fobscript\"\ncall state read_record\npublish_value answer $state", &[
        ("lib/record.fobscript", "import \"types.fobscript\"\nfunction read_record\nfield state State\nreturn $state\nendfunction"),
        ("lib/types.fobscript", "enum State u16le\nmember Ready 0x0201\nendenum")]).unwrap();
    assert_eq!(
        result.modules,
        ["lib/types.fobscript", "lib/record.fobscript"]
    );
    assert_eq!(result.values["state"], ScriptValue::Unsigned { value: 513 });
    assert_eq!(result.structure[0].r#type, "State");
    assert_eq!(result.structure[0].value, "513 (State.Ready)");
    assert_eq!(result.statements, 4);
    assert_eq!(result.plan().modules, result.modules);
}

#[test]
fn diamond_and_repeated_imports_link_each_library_once_deterministically() {
    let result = run(
        "import \"a.fobscript\"\nimport \"b.fobscript\"\nimport \"a.fobscript\"\ncall n twice 3",
        &[
            ("a.fobscript", "import \"common.fobscript\""),
            ("b.fobscript", "import \"common.fobscript\""),
            (
                "common.fobscript",
                "function twice x\nreturn $x*2\nendfunction",
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        result.modules,
        ["common.fobscript", "a.fobscript", "b.fobscript"]
    );
    assert_eq!(result.variables["n"], 6);
}

#[test]
fn libraries_cannot_run_top_level_reads_writes_messages_or_branches() {
    for body in [
        "write 0 FF",
        "message surprise",
        "let x 1",
        "if_eq 0 1\nwrite 0 FF\nendif",
        "struct record\nendstruct",
        "return 1",
    ] {
        let error = run("import \"bad.fobscript\"", &[("bad.fobscript", body)]).unwrap_err();
        assert!(
            matches!(error, ScriptError::Module { ref module, line: 1, .. } if module == "bad.fobscript")
        );
    }
    let result = run(
        "import \"safe.fobscript\"\nmessage main",
        &[("safe.fobscript", "function hidden\nwrite 0 FF\nendfunction")],
    )
    .unwrap();
    assert!(result.planned_edits().is_empty());
    assert_eq!(result.output, "main");
}

#[test]
fn imports_are_rejected_in_all_blocks_including_inactive_branches() {
    for source in [
        "function f\nimport \"a.fobscript\"\nendfunction",
        "if_eq 0 1\nimport \"a.fobscript\"\nendif",
        "enum E u8\nimport \"a.fobscript\"\nendenum",
        "repeat 0\nimport \"a.fobscript\"\nendrepeat",
    ] {
        assert!(matches!(
            run(source, &[("a.fobscript", "")]),
            Err(ScriptError::Syntax { line: 2, .. })
        ));
    }
}

#[test]
fn module_paths_have_one_portable_spelling_and_no_traversal_or_native_access() {
    for path in [
        "../a.fobscript",
        "./a.fobscript",
        "/a.fobscript",
        "C:/a.fobscript",
        "a\\b.fobscript",
        "a//b.fobscript",
        "a /b.fobscript",
        "a.py",
        "a.fobscript\n",
        "a/../../b.fobscript",
    ] {
        assert!(validate_script_module_path(path).is_err(), "{path:?}");
    }
    assert!(validate_script_module_path("库/record-v1.fobscript").is_ok());
    for source in [
        "import a.fobscript",
        "import \"a.fobscript\" trailing",
        "import \"a.fobscript\" # comment",
    ] {
        assert!(script_imports(source).is_err());
    }
    assert!(
        run("import \"missing.fobscript\"", &[])
            .unwrap_err()
            .to_string()
            .contains("not provided by the host")
    );
}

#[test]
fn cycles_and_missing_nested_imports_report_the_importing_file_and_local_line() {
    let error = run(
        "import \"a.fobscript\"",
        &[
            ("a.fobscript", "# library\nimport \"b.fobscript\""),
            ("b.fobscript", "import \"a.fobscript\""),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(error, ScriptError::Module { ref module, line: 1, .. } if module == "b.fobscript")
    );
    let error = run(
        "import \"lib/a.fobscript\"",
        &[("lib/a.fobscript", "# library\nimport \"missing.fobscript\"")],
    )
    .unwrap_err();
    assert!(
        matches!(error, ScriptError::Module { ref module, line: 2, .. } if module == "lib/a.fobscript")
    );
    assert!(error.to_string().contains("lib/missing.fobscript"));
}

#[test]
fn cached_dependencies_cannot_bypass_import_depth_bound() {
    let mut req = request("", &[]);
    // Load deepest leaves first, then parents. A visited-set-only check is wrong.
    for index in (0..17).rev() {
        req.source
            .push_str(&format!("import \"m{index}.fobscript\"\n"));
        req.modules.insert(
            format!("m{index}.fobscript"),
            if index == 16 {
                String::new()
            } else {
                format!("import \"m{}.fobscript\"", index + 1)
            },
        );
    }
    assert!(
        execute_script_request(&document(), &req, None)
            .unwrap_err()
            .to_string()
            .contains("depth exceeds 16")
    );
    req.source = "import \"m1.fobscript\"".into();
    assert_eq!(
        execute_script_request(&document(), &req, None)
            .unwrap()
            .modules
            .len(),
        16
    );
}

#[test]
fn source_count_and_unused_source_bytes_share_request_limits() {
    let mut req = request("message ok", &[]);
    req.modules
        .insert("unused.fobscript".into(), "#".repeat(64 * 1024));
    assert!(matches!(
        execute_script_request(&document(), &req, None),
        Err(ScriptError::SourceLimit { .. })
    ));
    req.modules = (0..33)
        .map(|i| (format!("m{i}.fobscript"), String::new()))
        .collect();
    assert!(req.validate().is_err());
    let req = request(&format!("#{}", "x".repeat(65535)), &[]);
    assert_eq!(
        execute_script_request(&document(), &req, None)
            .unwrap()
            .statements,
        0
    );
}

#[test]
fn duplicate_exports_are_errors_not_silent_overrides() {
    for declaration in ["function duplicate\nendfunction", "typedef Count u8"] {
        let error = run(
            "import \"a.fobscript\"\nimport \"b.fobscript\"",
            &[("a.fobscript", declaration), ("b.fobscript", declaration)],
        )
        .unwrap_err();
        assert!(error.to_string().contains("duplicate"));
        assert!(matches!(error, ScriptError::Module { ref module, .. } if module == "b.fobscript"));
    }
}

#[test]
fn runtime_and_compile_errors_keep_library_origin() {
    let error = run(
        "import \"bad.fobscript\"\ncall value f",
        &[("bad.fobscript", "# x\nfunction f\nread 100 1\nendfunction")],
    )
    .unwrap_err();
    assert!(
        matches!(error, ScriptError::Module { ref module, line: 3, .. } if module == "bad.fobscript")
    );
    assert!(error.to_string().contains("line 3:"));
    let error = run(
        "import \"bad.fobscript\"",
        &[("bad.fobscript", "# x\nfunction f\nreturn 1")],
    )
    .unwrap_err();
    assert!(matches!(error, ScriptError::Module { line: 2, .. }));
}

#[test]
fn library_writes_share_host_grants_and_atomic_one_undo_planning() {
    let req = request(
        "import \"edit.fobscript\"\ncall n edit",
        &[(
            "edit.fobscript",
            "function edit\nwrite 0 FF\nwrite 1 EE\nreturn 2\nendfunction",
        )],
    );
    let mut doc = document();
    let denied = execute_script_request_in_environment(
        &doc,
        &req,
        &environment(&doc, ScriptPermissions::READ_ONLY),
        None,
    )
    .unwrap_err();
    assert!(
        matches!(denied, ScriptError::Module { line: 2, error, .. } if matches!(*error, ScriptError::PermissionDenied { .. }))
    );
    let execution = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(doc.read(0, 2).unwrap(), [1, 2]);
    apply_script_execution(&mut doc, &execution).unwrap();
    assert_eq!(doc.read(0, 2).unwrap(), [255, 238]);
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 2).unwrap(), [1, 2]);
}

#[test]
fn recursion_and_statements_are_not_reset_by_module_calls() {
    let mut req = request(
        "import \"recursive.fobscript\"\ncall n again",
        &[(
            "recursive.fobscript",
            "function again\ncall n again\nreturn $n\nendfunction",
        )],
    );
    req.limits.statements = 4;
    assert!(matches!(
        execute_script_request(&document(), &req, None),
        Err(ScriptError::StatementLimit { limit: 4 })
    ));
    req.limits.statements = 1000;
    assert!(
        matches!(execute_script_request(&document(), &req, None), Err(ScriptError::Module { error, .. }) if matches!(*error, ScriptError::CallDepthLimit { .. }))
    );
}

#[test]
fn library_debug_breakpoints_and_frames_keep_source_locations_and_watches() {
    let req = request(
        "import \"lib.fobscript\"\ncall n plus 2\nmessage_value $n",
        &[(
            "lib.fobscript",
            "# reusable\nfunction plus x\nlet y $x+1\nreturn $y\nendfunction",
        )],
    );
    let options = ScriptDebugOptions {
        pause_on_entry: false,
        module_breakpoints: BTreeMap::from([("lib.fobscript".into(), vec![4])]),
        ..Default::default()
    };
    let mut states = Vec::new();
    let result = debug(&req, &options, |state| {
        states.push(state);
        ScriptDebugCommand::Continue
    })
    .unwrap();
    assert_eq!(result.variables["n"], 3);
    assert_eq!(states.len(), 1);
    let state = &states[0];
    assert_eq!(state.reason, ScriptDebugReason::Breakpoint);
    assert_eq!(state.source.as_deref(), Some("lib.fobscript"));
    assert_eq!(state.line, 4);
    assert_eq!(state.frames[0].source, None);
    assert_eq!(state.frames[0].line, 2);
    assert_eq!(
        state.frames[1].definition_source.as_deref(),
        Some("lib.fobscript")
    );
    assert_eq!(state.frames[1].definition_line, Some(2));
    assert_eq!(state.evaluate_frame_watch(1, "$x+$y").unwrap(), 5);
    assert_eq!(state.sources["lib.fobscript"], req.modules["lib.fobscript"]);
    let roundtrip: ScriptDebugState =
        serde_json::from_str(&serde_json::to_string(state).unwrap()).unwrap();
    assert_eq!(&roundtrip, state);
}

#[test]
fn stepping_into_and_out_of_libraries_preserves_root_lines() {
    let req = request(
        "import \"lib.fobscript\"\ncall n plus 2\nmessage_value $n",
        &[("lib.fobscript", "function plus x\nreturn $x+1\nendfunction")],
    );
    let mut locations = Vec::new();
    debug(&req, &ScriptDebugOptions::default(), |state| {
        locations.push((state.source, state.line));
        if locations.len() == 1 {
            ScriptDebugCommand::Step
        } else {
            ScriptDebugCommand::StepOut
        }
    })
    .unwrap();
    assert_eq!(
        locations,
        [(None, 2), (Some("lib.fobscript".into()), 2), (None, 3)]
    );
}

#[test]
fn root_breakpoints_cannot_accidentally_point_into_appended_library_lines() {
    let req = request(
        "import \"lib.fobscript\"\ncall n plus",
        &[("lib.fobscript", "function plus\nreturn 1\nendfunction")],
    );
    assert!(
        debug(
            &req,
            &ScriptDebugOptions {
                breakpoints: vec![4],
                ..Default::default()
            },
            |_| ScriptDebugCommand::Continue
        )
        .is_err()
    );
    for (module, line) in [
        ("lib.fobscript", 1),
        ("lib.fobscript", 9),
        ("missing.fobscript", 2),
    ] {
        assert!(
            debug(
                &req,
                &ScriptDebugOptions {
                    module_breakpoints: BTreeMap::from([(module.into(), vec![line])]),
                    ..Default::default()
                },
                |_| ScriptDebugCommand::Continue
            )
            .is_err()
        );
    }
}

#[test]
fn legacy_requests_and_plans_load_without_modules() {
    let req = load_script_request_json(r#"{"source":"message ok"}"#).unwrap();
    assert!(req.modules.is_empty());
    let result = execute_script_request(&document(), &req, None).unwrap();
    let json = serde_json::to_value(result.plan()).unwrap();
    assert!(json.get("modules").is_none());
    let plan: ScriptPlan = serde_json::from_value(json).unwrap();
    assert!(plan.modules.is_empty());
    let req = request(
        "import \"库.fobscript\"\ncall n f",
        &[("库.fobscript", "function f\nreturn 1\nendfunction")],
    );
    assert_eq!(
        load_script_request_json(&serde_json::to_string(&req).unwrap()).unwrap(),
        req
    );
}

#[test]
fn structured_analysis_accepts_bundles_but_never_library_write_authority() {
    let mut operation = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::RunScript(request(
            "import \"lib.fobscript\"\ncall n f",
            &[(
                "lib.fobscript",
                "function f\npublish_scalar b 0 u8\nreturn 1\nendfunction",
            )],
        )),
    };
    let doc = document();
    let session = metadata(&doc);
    let result = execute_structured_analysis(&doc, session.clone(), &operation, None).unwrap();
    assert!(
        matches!(result, StructuredAnalysisResult::Script(plan) if plan.modules == ["lib.fobscript"])
    );
    if let StructuredAnalysisOperation::RunScript(req) = &mut operation.operation {
        req.modules.insert(
            "lib.fobscript".into(),
            "function f\nwrite 0 FF\nendfunction".into(),
        );
    }
    assert!(execute_structured_analysis(&doc, session, &operation, None).is_err());
}

#[test]
fn cancelled_bundles_stop_before_linking_or_reading_bytes() {
    let cancellation = AtomicBool::new(true);
    assert!(matches!(
        execute_script_request(
            &document(),
            &request("import \"lib.fobscript\"", &[("lib.fobscript", "")]),
            Some(&cancellation)
        ),
        Err(ScriptError::Cancelled)
    ));
}

#[test]
fn external_modular_record_example_runs_without_production_format_branches() {
    let req = request(
        include_str!("../../../examples/scripts/modules/record-inspector.fobscript"),
        &[
            (
                "lib/record.fobscript",
                include_str!("../../../examples/scripts/modules/lib/record.fobscript"),
            ),
            (
                "lib/types.fobscript",
                include_str!("../../../examples/scripts/modules/lib/types.fobscript"),
            ),
        ],
    );
    let doc = Document::new(Arc::new(MemorySource::new(vec![255, 255, 0, 3])));
    let result = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(result.output, "Error");
    assert_eq!(
        result.structure[0].children[0].value,
        "-1 (RecordState.Error)"
    );
    assert_eq!(result.structure[0].children[1].value, "3");
    assert!(result.planned_edits().is_empty());
}

#[test]
fn import_edge_and_breakpoint_budgets_are_global() {
    let source = "import \"a.fobscript\"\n".repeat(128);
    assert!(
        run(
            &source,
            &[
                ("a.fobscript", "import \"b.fobscript\""),
                ("b.fobscript", "")
            ]
        )
        .unwrap_err()
        .to_string()
        .contains("import edges")
    );
    let req = request(
        "import \"a.fobscript\"\ncall n f",
        &[("a.fobscript", "function f\nreturn 1\nendfunction")],
    );
    let options = ScriptDebugOptions {
        breakpoints: vec![2; 32],
        module_breakpoints: BTreeMap::from([("a.fobscript".into(), vec![2; 33])]),
        ..Default::default()
    };
    assert!(debug(&req, &options, |_| ScriptDebugCommand::Continue).is_err());
}

#[test]
fn utf8_bom_does_not_change_module_or_root_line_numbers() {
    let req = request(
        "\u{feff}import \"lib.fobscript\"\ncall n f",
        &[("lib.fobscript", "\u{feff}function f\nreturn 7\nendfunction")],
    );
    let result = execute_script_request(&document(), &req, None).unwrap();
    assert_eq!(result.variables["n"], 7);
    assert_eq!(
        execute_script(
            &document(),
            "\u{feff}let n 4",
            0,
            ScriptLimits::default(),
            None
        )
        .unwrap()
        .variables["n"],
        4
    );
    for path in [
        "NUL.fobscript",
        "CON/record.fobscript",
        "lib/COM1.fobscript",
        "LPT².fobscript",
    ] {
        assert!(validate_script_module_path(path).is_err());
    }
}

#[test]
fn source_only_entrypoints_cannot_hide_imports_in_inactive_branches() {
    for source in [
        "import \"lib.fobscript\"",
        "if_eq 0 1\nimport \"lib.fobscript\"\nendif",
    ] {
        assert!(execute_script(&document(), source, 0, ScriptLimits::default(), None).is_err());
    }
}

#[test]
fn type_resolution_errors_do_not_blame_the_last_unrelated_library() {
    let error = run(
        "import \"a.fobscript\"\nimport \"b.fobscript\"",
        &[
            ("a.fobscript", "# Bad alias\ntypedef Broken Missing"),
            ("b.fobscript", "typedef Good u8"),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(error, ScriptError::Module { ref module, line: 2, .. } if module == "a.fobscript")
    );
    let error = run(
        "import \"a.fobscript\"\nimport \"b.fobscript\"",
        &[
            ("a.fobscript", "enum E u8\nmember TooLarge 300\nendenum"),
            ("b.fobscript", "typedef Good u8"),
        ],
    )
    .unwrap_err();
    assert!(
        matches!(error, ScriptError::Module { ref module, line: 1, .. } if module == "a.fobscript")
    );
}
