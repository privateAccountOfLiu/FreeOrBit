use freeorbit_core::*;
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const EXAMPLE: &str = include_str!("../../../examples/scripts/structured-records.fobscript");
fn document(bytes: &[u8]) -> Document {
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
    execute_script_request(&document(&[1; 64]), &request(source), None)
}
fn environment(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "records.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}
fn nodes(fields: &[StructureField]) -> usize {
    fields.iter().map(|field| 1 + nodes(&field.children)).sum()
}

#[test]
fn external_record_example_uses_functions_locals_and_dynamic_lengths() {
    let document = document(b"\x02\x64\x00\x03One\xC8\x00\x03Two");
    let execution = execute_script_request(&document, &request(EXAMPLE), None).unwrap();
    assert_eq!(execution.cursor, 13);
    assert_eq!(execution.variables["count"], 2);
    assert_eq!(execution.variables["code"], 200);
    assert!(!execution.variables.contains_key("name_bytes"));
    assert_eq!(execution.results.len(), 1);
    let root = &execution.structure[0];
    assert_eq!(
        (root.offset, root.size, nodes(&execution.structure)),
        (0, 13, 10)
    );
    assert_eq!(root.path, "script.fields.header[0]");
    assert_eq!(root.children[1].children[2].value, "One");
    assert_eq!(root.children[2].children[2].value, "Two");
    assert_eq!(
        root.children[2].children[2].path,
        "script.fields.header[0].record[2].name[2]"
    );
    assert_eq!(execution.plan().structure, execution.structure);
    assert!(!document.can_undo());
}

#[test]
fn scalar_bytes_and_strict_text_fields_share_the_cursor() {
    let document = document(b"\xFF\x00\x00\xC0?ABhello\0Z\0\0\0");
    let execution = execute_script_request(&document, &request("struct data\nfield signed i8\nfield fraction f32le\nfield_bytes marker 2\nfield_utf8_z label 8\nfield_utf16le_z wide 2\nendstruct"), None).unwrap();
    let fields = &execution.structure[0].children;
    assert_eq!(
        fields
            .iter()
            .map(|field| field.value.as_str())
            .collect::<Vec<_>>(),
        ["-1", "1.5", "4142", "hello", "Z"]
    );
    assert_eq!(execution.cursor, 17);
    assert_eq!(fields[3].size, 6);
    assert_eq!(fields[4].size, 4);
    assert!(
        fields
            .iter()
            .all(|field| field.dtype.is_none() && field.display.is_none())
    );
}

#[test]
fn early_return_closes_callee_groups_and_preserves_caller_group() {
    let execution = run("function item\nstruct nested\nfield value u8\nreturn $value\nendstruct\nendfunction\nstruct root\ncall value item\nfield after u8\nendstruct").unwrap();
    let root = &execution.structure[0];
    assert_eq!(root.children.len(), 2);
    assert_eq!(root.children[0].children[0].name, "value");
    assert_eq!(root.children[1].name, "after");
    assert_eq!((root.offset, root.size), (0, 2));
}

#[test]
fn loop_jumps_unwind_only_groups_opened_inside_the_loop() {
    for jump in ["continue", "break"] {
        let source = format!(
            "struct root\nrepeat 3 index\nstruct item\nfield value u8\n{jump}\nendstruct\nendrepeat\nfield after u8\nendstruct"
        );
        let execution = run(&source).unwrap();
        let root = &execution.structure[0];
        let count = if jump == "continue" { 3 } else { 1 };
        assert_eq!(root.children.len(), count + 1);
        assert_eq!(root.children[count].name, "after");
        assert_eq!(root.size, (count + 1) as u64);
        let paths: BTreeSet<_> = root.children.iter().map(|field| &field.path).collect();
        assert_eq!(paths.len(), root.children.len());
    }
}

#[test]
fn inactive_and_zero_count_blocks_emit_nothing() {
    let execution = run("if_eq 0 1\nstruct never\nfield unreachable unknown_dtype\nendstruct\nendif\nrepeat 0 index\nstruct skipped\nfield absent u8\nendstruct\nendrepeat\nfield visible u8").unwrap();
    assert_eq!(execution.structure.len(), 1);
    assert_eq!(execution.structure[0].name, "visible");
    assert_eq!(execution.cursor, 1);
}

#[test]
fn group_extent_encloses_backward_seeks_and_consumed_gaps() {
    let execution =
        run("seek 10\nstruct root\nfield later u8\nseek 2\nfield earlier u8\nseek 15\nendstruct")
            .unwrap();
    let root = &execution.structure[0];
    assert_eq!((root.offset, root.size), (2, 13));
    let analysis = StructureAnalysis {
        paged_arrays: Default::default(),
        layout_arrays: Default::default(),
        record_arrays: Default::default(),
        format: StructureFormat::Unknown,
        fields: execution.structure,
        template: None,
        status: FieldStatus::Complete,
        diagnostics: vec![],
    };
    assert_eq!(
        deepest_field_at(&analysis.fields, 2).unwrap().0.name,
        "earlier"
    );
}

#[test]
fn malformed_structures_are_rejected_even_in_inactive_code() {
    for source in [
        "endstruct",
        "struct root",
        "struct root\nif_eq 1 1\nendstruct\nendif",
        "if_eq 0 1\nstruct invalid.name\nendstruct\nendif",
        "struct root\nfunction inner\nendfunction\nendstruct",
    ] {
        assert!(
            matches!(run(source), Err(ScriptError::Syntax { .. })),
            "accepted {source}"
        );
    }
}

#[test]
fn recursive_groups_share_a_global_depth_limit() {
    assert!(matches!(
        run(
            "function nested\nstruct node\ncall result nested\nendstruct\nendfunction\nstruct root\ncall result nested\nendstruct"
        ),
        Err(ScriptError::StructureDepthLimit {
            limit: MAX_SCRIPT_STRUCTURE_DEPTH,
            ..
        })
    ));
}

#[test]
fn flat_results_groups_and_fields_share_one_count_budget() {
    for source in [
        "repeat 128 index\npublish value 1\nfield value u8\nendrepeat",
        "repeat 129 index\nstruct item\nendstruct\npublish value 1\nendrepeat",
    ] {
        // Use a large view so the result budget, not byte bounds, is exercised.
        let document = document(&[1; 300]);
        let result = execute_script_request(&document, &request(source), None);
        if source.starts_with("repeat 128") {
            let execution = result.unwrap();
            assert_eq!(
                execution.results.len() + nodes(&execution.structure),
                MAX_SCRIPT_RESULTS
            );
        } else {
            assert!(matches!(
                result,
                Err(ScriptError::ResultCountLimit {
                    limit: MAX_SCRIPT_RESULTS
                })
            ));
        }
    }
}

#[test]
fn tree_metadata_shares_retained_bytes_budget() {
    let mut request = request("publish_text message abc\nstruct root\nfield value u8\nendstruct");
    request.limits.output_bytes = 230;
    assert!(matches!(
        execute_script_request(&document(&[1]), &request, None),
        Err(ScriptError::ResultBytesLimit { limit: 230 })
    ));
}

#[test]
fn field_reads_honor_host_permissions_and_read_limits() {
    let document = document(&[1; 8]);
    let mut permissions = ScriptPermissions::READ_ONLY;
    permissions.read_bytes = false;
    for command in [
        "field value u8",
        "field_bytes value 1",
        "field_utf8 value 1",
        "field_utf16le_z value 2",
    ] {
        assert!(matches!(
            execute_script_request_in_environment(
                &document,
                &request(command),
                &environment(&document, permissions),
                None
            ),
            Err(ScriptError::PermissionDenied {
                capability: "read_bytes",
                ..
            })
        ));
    }
    let mut request = request("struct root\nfield value u64le\nendstruct");
    request.limits.bytes_accessed = 7;
    assert!(matches!(
        execute_script_request(&document, &request, None),
        Err(ScriptError::AccessLimit { limit: 7 })
    ));
}

#[test]
fn field_errors_return_no_completed_analysis_or_mutation() {
    for source in [
        "struct root\nwrite 0 FF\nfield_utf8 label 1\nendstruct",
        "struct root\nfield value u64le\nendstruct",
        "struct root\nfield_ascii_z value 1\nendstruct",
    ] {
        let document = document(&[1; 4]);
        assert!(execute_script_request(&document, &request(source), None).is_err());
        assert_eq!(document.read(0, 4).unwrap(), [1; 4]);
        assert!(!document.can_undo());
    }
}

#[test]
fn debugger_observes_open_groups_and_finishes_like_normal_execution() {
    let document = document(&[1; 8]);
    let request = request("struct root\nstruct nested\nfield value u8\nendstruct\nendstruct");
    let normal = execute_script_request(&document, &request, None).unwrap();
    let mut snapshots = Vec::new();
    let debugged = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment(&document, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                snapshots.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(debugged.structure, normal.structure);
    let observed = &snapshots[3].structure[0];
    assert_eq!(observed.value, "open");
    assert_eq!(observed.children[0].value, "open");
    assert_eq!(observed.children[0].children[0].value, "1");
    assert_eq!(observed.size, 1);
    let decoded: ScriptDebugState =
        serde_json::from_str(&serde_json::to_string(&snapshots[3]).unwrap()).unwrap();
    assert_eq!(decoded, snapshots[3]);
}

#[test]
fn cancellation_while_paused_does_not_publish_a_partial_execution() {
    let document = document(&[1; 8]);
    let cancellation = AtomicBool::new(false);
    let result = debug_script_with_progress_in_environment(
        &document,
        &request("struct root\nfield value u8\nendstruct"),
        &environment(&document, ScriptPermissions::READ_ONLY),
        Some(&cancellation),
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                module_breakpoints: Default::default(),
                breakpoints: vec![3],
                pause_on_entry: false,
            },
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(state.structure[0].children.len(), 1);
                cancellation.store(true, Ordering::Relaxed);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert!(!document.can_undo());
}

#[test]
fn generated_fields_observe_overlay_and_apply_as_one_undo_step() {
    let mut document = document(&[0; 8]);
    let execution = execute_script_request(
        &document,
        &request("write 0 AA BB\nstruct root\nfield first u8\nfield second u8\nendstruct"),
        None,
    )
    .unwrap();
    assert_eq!(execution.structure[0].children[0].value, "170");
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0xAA, 0xBB]);
    document.undo().unwrap();
    assert!(!document.can_undo());
}

#[test]
fn legacy_plans_without_structure_still_load() {
    let execution = run("publish value 1").unwrap();
    let json = serde_json::to_string(&execution.plan()).unwrap();
    assert!(!json.contains("structure"));
    let plan: ScriptPlan = serde_json::from_str(&json).unwrap();
    assert!(plan.structure.is_empty());
}
