use freeorbit_core::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

const EXAMPLE: &str = include_str!("../../../examples/scripts/dynamic-record-array.fobscript");
const FIXTURE: &[u8] = &[2, 100, 0, 1, 10, 0, 200, 0, 3, 20, 0];
const ENTRY: &str = "record_type Entry\nmember code u16le\nmember state i8\nendrecord\n";
fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: Default::default(),
        initial_cursor: 0,
        limits: Default::default(),
    }
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "layout.bin".into(),
        source_generation: doc.source_generation(),
    }
}
fn environment(doc: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(doc, metadata(doc), permissions)
}
fn nodes(fields: &[StructureField]) -> usize {
    fields.iter().map(|f| 1 + nodes(&f.children)).sum()
}

#[test]
fn external_dynamic_array_and_json_share_layouts_ranges_and_values() {
    let doc = document(FIXTURE);
    let mut req = request(EXAMPLE);
    req.limits.bytes_accessed = FIXTURE.len();
    let execution = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(execution.cursor, 11);
    // An exact storage-sized access budget also covers every overlapping view.
    req.limits.bytes_accessed -= 1;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::AccessLimit { limit: 10 })
    ));
    assert_eq!(execution.values["entries"].type_name(), "array");
    let array = &execution.structure[0].children[1];
    assert_eq!(
        (array.offset, array.size, array.r#type.as_str()),
        (1, 10, "Entry[2]")
    );
    assert_eq!(array.children[0].children[0].value, "100");
    assert_eq!(array.children[1].children[0].value, "200");
    assert_eq!(
        array.children[1].children[0].path,
        "script.fields.packet[0].entries[1][1].code[0]"
    );
    assert_eq!(
        array.children[1].children[1].value,
        "3 (Access.Read | Access.Write)"
    );
    let payload = &array.children[0].children[2];
    assert_eq!((payload.offset, payload.size), (4, 2));
    assert_eq!(payload.children[0].offset, payload.children[1].offset);
    assert_eq!(payload.children[1].r#type, "BytePair");
    assert_eq!(payload.children[1].children[1].value, "0");
    let template =
        load_template_json(include_str!("../../../templates/dynamic-record-array.json")).unwrap();
    assert_eq!(template.document().types, execution.types);
    let json = parse_document_with_template(&doc, &template, Default::default());
    assert_eq!(json.status, FieldStatus::Complete);
    // JSON counted_repeat includes its prefix; its item ranges match the DSL.
    assert_eq!((json.fields[1].offset, json.fields[1].size), (0, 11));
    assert_eq!(json.fields[1].children[0].offset, array.children[0].offset);
    assert_eq!(json.fields[1].children[1].children[0].value, "200");
    assert!(!doc.can_undo());
}

#[test]
fn field_accepts_records_fixed_arrays_and_aliases_in_declaration_order() {
    let doc = document(&[1, 2, 255, 3, 4, 254]);
    let req = request(&format!(
        "{ENTRY}array_type Rows Entry 2\ntypedef Packet Rows\nfield rows Packet\nlet last $rows[1].state"
    ));
    let result = execute_script_request(&doc, &req, None).unwrap();
    let rows = &result.structure[0];
    assert_eq!(rows.r#type, "Packet");
    assert_eq!(
        (rows.offset, rows.size, nodes(&result.structure)),
        (0, 6, 7)
    );
    assert_eq!(rows.children[0].children[0].name, "code");
    assert_eq!(rows.children[0].children[1].name, "state");
    assert_eq!(result.values["last"], ScriptValue::Signed { value: -2 });
    assert!(result.results.is_empty());
}

#[test]
fn array_counts_use_checked_complete_expressions_and_functions_keep_local_values() {
    let doc = document(&[2, 1, 2, 3, 4]);
    let source = "function decode count\nfield_array words u16be $count + len([1]) - 1\nreturn $words\nendfunction\nstruct root\nfield count u8\ncall rows decode $count\nendstruct\nlet last $rows[1]";
    let result = execute_script_request(&doc, &request(source), None).unwrap();
    assert_eq!(result.variables["last"], 0x0304);
    assert!(!result.values.contains_key("words"));
    assert_eq!(result.structure[0].children[1].children[1].offset, 3);
    assert_eq!(result.cursor, 5);
}

#[test]
fn zero_length_arrays_keep_an_empty_value_and_do_not_move_the_cursor() {
    let doc = document(&[]);
    for source in [
        "field_array none u16le 0",
        "array_type Empty u8 0\nfield none Empty",
    ] {
        let mut req = request(source);
        req.limits.bytes_accessed = 0;
        let result = execute_script_request(&doc, &req, None).unwrap();
        assert_eq!(result.cursor, 0);
        assert_eq!(result.values["none"], ScriptValue::Array { values: vec![] });
        assert_eq!(result.structure.len(), 1);
        assert_eq!(result.structure[0].size, 0);
        assert!(result.structure[0].children.is_empty());
    }
    assert!(execute_script_request(&doc, &request("field_array none Unknown 0"), None).is_err());
}

#[test]
fn aliases_and_library_relative_type_names_preserve_hygiene() {
    let doc = document(&[1, 2, 255]);
    let mut req = request(
        "import \"lib.fobscript\" as A\nimport \"lib.fobscript\" as B\ncall rows A::decode\nseek 0\nfield direct B::Entry\nlet last $rows[0].code",
    );
    req.modules.insert(
        "lib.fobscript".into(),
        format!("{ENTRY}function decode\nfield_array rows Entry 1\nreturn $rows\nendfunction"),
    );
    let result = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(result.structure[0].children[0].r#type, "A::Entry");
    assert_eq!(result.structure[1].r#type, "B::Entry");
    assert_eq!(result.variables["last"], 513);
}

#[test]
fn generated_nested_fields_are_readonly_and_keep_exact_deepest_ranges() {
    let doc = document(FIXTURE);
    let result = execute_script_request(&doc, &request(EXAMPLE), None).unwrap();
    fn readonly(fields: &[StructureField]) {
        for field in fields {
            assert!(field.dtype.is_none() && field.display.is_none() && field.bit_slice.is_none());
            assert_eq!(field.status, FieldStatus::Complete);
            readonly(&field.children);
        }
    }
    readonly(&result.structure);
    let (field, _) = deepest_field_at(&result.structure, 10).unwrap();
    assert_eq!(
        (field.offset, field.size, field.name.as_str()),
        (9, 2, "count")
    );
    // Hover chooses the first declared overlapping view, while both views keep
    // exact ranges for explicit navigation through the tree.
    let byte = &result.structure[0].children[1].children[1].children[2].children[1].children[1];
    assert_eq!((byte.offset, byte.size), (10, 1));
}

struct Counted {
    reads: AtomicUsize,
    id: SourceId,
}
impl ByteView for Counted {
    fn len(&self) -> u64 {
        4096
    }
    fn revision(&self) -> u64 {
        0
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        0
    }
    fn read_into(&self, _: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        output.fill(0);
        Ok(output.len())
    }
}

#[test]
fn expanded_nodes_and_previous_publications_share_one_pre_io_budget() {
    let view = Counted {
        reads: AtomicUsize::new(0),
        id: SourceId::new(),
    };
    for source in [
        "field_array rows u8 0",
        "record_type Empty\nendrecord\nfield row Empty",
    ] {
        execute_script_request(&view, &request(source), None).unwrap();
        assert_eq!(view.reads.load(Ordering::Relaxed), 0);
    }
    let ok = execute_script_request(&view, &request("field_array rows u8 255"), None).unwrap();
    assert_eq!(nodes(&ok.structure), MAX_SCRIPT_RESULTS);
    view.reads.store(0, Ordering::Relaxed);
    for source in [
        "field_array rows u8 256",
        "publish n 1\nfield_array rows u8 255",
        "array_type Rows u8 256\nfield rows Rows",
    ] {
        assert!(matches!(
            execute_script_request(&view, &request(source), None),
            Err(ScriptError::ResultCountLimit {
                limit: MAX_SCRIPT_RESULTS
            })
        ));
        assert_eq!(view.reads.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn composite_metadata_and_scoped_values_keep_their_existing_byte_limits() {
    let doc = document(&[0; 1024]);
    let mut req = request("field_array rows u8 4");
    req.limits.output_bytes = 160;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::ResultBytesLimit { limit: 160 })
    ));
    let name = "x".repeat(127);
    let source = format!(
        "record_type Entry\n{}endrecord\nfield_array rows Entry 45",
        (0..4)
            .map(|i| format!("member {name}{i} u8\n"))
            .collect::<String>()
    );
    // 226 nodes fit; long paths/type metadata, not raw storage, exceed the cap.
    assert!(matches!(
        execute_script_request(&doc, &request(&source), None),
        Err(ScriptError::ResultBytesLimit {
            limit: MAX_SCRIPT_RESULT_BYTES
        })
    ));
    assert!(!doc.can_undo());
}

#[test]
fn composite_fields_share_open_structure_depth_without_counting_aliases_as_nodes() {
    let doc = document(&[1, 2, 3]);
    for (groups, succeeds) in [(31, true), (32, false)] {
        let source = format!(
            "{ENTRY}typedef Alias Entry\n{}field row Alias\n{}",
            "struct g\n".repeat(groups),
            "endstruct\n".repeat(groups)
        );
        let result = execute_script_request(&doc, &request(&source), None);
        if succeeds {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert!(matches!(
                result,
                Err(ScriptError::StructureDepthLimit { .. })
            ));
        }
    }
}

#[test]
fn invalid_counts_names_truncation_and_permissions_never_mutate_the_document() {
    let doc = document(&[1, 2, 3]);
    for source in [
        "field_array rows u8 -1",
        "field_array rows u8 1.5",
        "field_array rows u8 1025",
        "field_array rows u8 18446744073709551615",
        "field_array bad.name u8 1",
        "field_array rows u16le 2",
        "field_array rows u8 (1 / 0)",
    ] {
        assert!(
            execute_script_request(&doc, &request(&format!("write 0 FF\n{source}")), None).is_err(),
            "{source}"
        );
        assert_eq!(doc.read(0, 3).unwrap(), [1, 2, 3]);
        assert!(!doc.can_undo());
    }
    let mut permissions = ScriptPermissions::READ_ONLY;
    permissions.read_bytes = false;
    for source in [
        format!("{ENTRY}field row Entry"),
        "field_array rows u8 0".into(),
    ] {
        assert!(matches!(
            execute_script_request_in_environment(
                &doc,
                &request(&source),
                &environment(&doc, permissions),
                None
            ),
            Err(ScriptError::PermissionDenied {
                capability: "read_bytes",
                ..
            })
        ));
    }
    let mut req = request("field_array rows u8 3");
    req.limits.bytes_accessed = 2;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::AccessLimit { limit: 2 })
    ));
}

#[test]
fn overlay_fields_apply_as_one_undo_and_stale_plans_are_rejected() {
    let mut doc = document(&[1, 2, 255]);
    let result = execute_script_request(
        &doc,
        &request(&format!("{ENTRY}write 0 03 04 FE\nfield row Entry")),
        None,
    )
    .unwrap();
    assert_eq!(result.structure[0].children[0].value, "1027");
    assert_eq!(doc.read(0, 3).unwrap(), [1, 2, 255]);
    apply_script_execution(&mut doc, &result).unwrap();
    assert_eq!(doc.read(0, 3).unwrap(), [3, 4, 254]);
    doc.undo().unwrap();
    assert!(!doc.can_undo());
    assert!(matches!(
        apply_script_execution(&mut doc, &result),
        Err(ScriptError::StaleDocument)
    ));
}

#[test]
fn debugger_watches_see_whole_array_after_one_statement_and_keep_json_roundtrips() {
    let doc = document(FIXTURE);
    let req = request(EXAMPLE);
    let mut states = Vec::new();
    let debugged = debug_script_with_progress_in_environment(
        &doc,
        &req,
        &environment(&doc, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.values.contains_key("entries") {
                    assert_eq!(
                        state.evaluate_watch("$entries[1].payload.count").unwrap(),
                        20
                    );
                    let decoded: ScriptDebugState =
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
                    assert_eq!(decoded, state);
                }
                states.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(debugged, execute_script_request(&doc, &req, None).unwrap());
    assert!(
        states
            .iter()
            .any(|state| state.values.contains_key("entries"))
    );
    assert!(
        states
            .iter()
            .filter(|state| !state.values.contains_key("entries"))
            .all(|state| nodes(&state.structure) <= 2)
    );
}

#[test]
fn cancellation_and_inactive_branches_never_create_partial_arrays() {
    let doc = document(&[1, 2]);
    let source = "if_eq 0 1\nfield_array hidden Unknown 100000\nendif\nfield_array rows u8 2";
    let normal = execute_script_request(&doc, &request(source), None).unwrap();
    assert_eq!(normal.structure.len(), 1);
    let cancellation = AtomicBool::new(false);
    let result = debug_script_with_progress_in_environment(
        &doc,
        &request("field_array rows u8 2\ntell"),
        &environment(&doc, ScriptPermissions::READ_ONLY),
        Some(&cancellation),
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.values.contains_key("rows") {
                    cancellation.store(true, Ordering::Relaxed);
                }
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert!(!doc.can_undo());
}

#[test]
fn structured_readonly_clients_receive_nested_ranges_without_new_authority() {
    let doc = document(FIXTURE);
    let json = serde_json::json!({ "version": 1, "operation": { "kind": "run_script", "request": { "source": EXAMPLE } } });
    let req = load_structured_analysis_request_json(&json.to_string()).unwrap();
    let result = execute_structured_analysis(&doc, metadata(&doc), &req, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = &result else {
        panic!("script plan expected")
    };
    assert!(plan.edits.is_empty());
    assert_eq!(plan.structure[0].children[1].children[1].offset, 6);
    assert_eq!(
        serde_json::from_str::<StructuredAnalysisResult>(&serde_json::to_string(&result).unwrap())
            .unwrap(),
        result
    );
    let req = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::RunScript(request(&format!(
            "{EXAMPLE}\nwrite 0 FF"
        ))),
    };
    assert!(matches!(
        execute_structured_analysis(&doc, metadata(&doc), &req, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied {
                capability: "edit_overlay",
                ..
            }
        ))
    ));
}

#[test]
fn nested_float_observations_and_zero_width_members_keep_shape_and_stride() {
    let doc = document(&[0, 0, 192, 63, 0, 0, 192, 127]);
    let source = "record_type Empty\nendrecord\nrecord_type Entry\nmember empty Empty\nmember fraction f32le\nendrecord\nfield_array rows Entry 2";
    let result = execute_script_request(&doc, &request(source), None).unwrap();
    let rows = &result.structure[0];
    assert_eq!(rows.children[0].children[0].size, 0);
    assert_eq!(rows.children[0].children[1].value, "1.5");
    assert_eq!(rows.children[1].offset, 4);
    assert_eq!(rows.children[1].children[1].value, "NaN");
    let plan = result.plan();
    assert_eq!(
        serde_json::from_str::<ScriptPlan>(&serde_json::to_string(&plan).unwrap()).unwrap(),
        plan
    );
}
