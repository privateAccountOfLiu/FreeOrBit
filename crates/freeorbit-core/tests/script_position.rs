use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: BTreeMap::new(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn environment(view: &impl ByteView, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        view,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "position".into(),
            source_generation: 0,
        },
        permissions,
    )
}
struct Probe {
    id: SourceId,
    len: u64,
    reads: Mutex<Vec<(u64, usize)>>,
}
impl Probe {
    fn new(len: u64) -> Self {
        Self {
            id: SourceId::new(),
            len,
            reads: Mutex::new(Vec::new()),
        }
    }
}
impl ByteView for Probe {
    fn len(&self) -> u64 {
        self.len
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
    fn read_into(&self, at: u64, bytes: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((at, bytes.len()));
        Err(DocumentError::Source(SourceError::Unreadable))
    }
}

#[test]
fn external_count_free_packets_have_exact_ranges_without_edits() {
    let doc = document(&[2, 65, 66, 1, 67]);
    let env = environment(
        &doc,
        ScriptPermissions {
            read_bytes: true,
            ..Default::default()
        },
    );
    let result = execute_script_request_in_environment(
        &doc,
        &request(include_str!(
            "../../../examples/scripts/bounded-stream.fobscript"
        )),
        &env,
        None,
    )
    .unwrap();
    assert_eq!(result.values["packet_count"], ScriptValue::from(2));
    assert_eq!(result.values["payload_bytes"], ScriptValue::from(3));
    assert_eq!(result.cursor, 5);
    assert_eq!(
        result.structure[0]
            .children
            .iter()
            .map(|field| (field.offset, field.size))
            .collect::<Vec<_>>(),
        [(0, 3), (3, 2)]
    );
    assert_eq!(result.structure[0].children[1].children[1].offset, 4);
    assert!(result.planned_edits().is_empty());
    assert!(!doc.can_undo());
}

#[test]
fn position_queries_are_read_free_u64_exact_and_not_session_metadata() {
    let view = Probe::new(u64::MAX);
    let env = environment(&view, ScriptPermissions::default());
    let mut req = request(
        "assert_value tell()==view_end()-1 && remaining()==1 && !eof()\nskip 1\nassert_value eof() && remaining()==0 && tell()==18446744073709551615\nseek 0\nlet size remaining()\nassert_value $size==18446744073709551615",
    );
    req.initial_cursor = u64::MAX - 1;
    let result = execute_script_request_in_environment(&view, &req, &env, None).unwrap();
    assert_eq!(result.values["size"], ScriptValue::from(u64::MAX));
    assert!(view.reads.lock().unwrap().is_empty());
    assert!(matches!(
        execute_script_request_in_environment(
            &view,
            &request("let size session_length"),
            &env,
            None
        ),
        Err(ScriptError::PermissionDenied {
            capability: "inspect_session",
            ..
        })
    ));
    assert!(matches!(
        execute_script_request_in_environment(&view, &request("read_u8"), &env, None),
        Err(ScriptError::PermissionDenied {
            capability: "read_bytes",
            ..
        })
    ));
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn empty_sources_and_initial_cursor_clamping_use_logical_eof() {
    for (len, initial) in [(0, 0), (0, u64::MAX), (7, u64::MAX)] {
        let view = Probe::new(len);
        let mut req = request(
            "assert_value eof() && !remaining() && tell()==view_end()\nwhile !eof()\nread_u8\nendwhile",
        );
        req.initial_cursor = initial;
        let result = execute_script_request(&view, &req, None).unwrap();
        assert_eq!(result.cursor, len);
        assert!(view.reads.lock().unwrap().is_empty());
    }
}

#[test]
fn functions_imports_returns_and_backward_seeks_refresh_the_shared_position() {
    let doc = document(&[0; 8]);
    let mut req = request(
        "import \"lib/position.fobscript\" as lib\nseek 2\ncall after lib::advance remaining()\nassert_value $after==4 && tell()==4\nseek 1\nassert_value tell()==1 && remaining()==7",
    );
    req.modules.insert("lib/position.fobscript".into(), "function advance count\nassert_value $count==remaining()\nskip 2\nreturn tell()\nendfunction".into());
    let result = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(result.cursor, 1);
}

#[test]
fn expression_arguments_short_circuit_and_legacy_tell_are_preserved() {
    let doc = document(&[1, 2, 3]);
    let result = execute_script_request(&doc, &request("let tell 99\nlet remaining 77\nlet legacy tell\nassert_value $tell==99 && $remaining==77 && $legacy==tell()\nassert_value 1 || eof(9)\nread_next remaining()-1\ntell\nassert_value tell()==2 && remaining()==1\nread_next remaining()\nassert_value eof()"), None).unwrap();
    assert_eq!(result.cursor, 3);
    for name in ["tell", "remaining", "view_end", "eof"] {
        let err = execute_script_request(&doc, &request(&format!("let invalid {name}(1)")), None)
            .unwrap_err();
        assert_eq!(err.diagnostic().line, Some(1));
        assert!(err.to_string().contains("expects no arguments"));
    }
}

#[test]
fn eof_does_not_hide_sparse_holes_or_incomplete_packets() {
    let view = Probe::new(1);
    let err =
        execute_script_request(&view, &request("assert_value !eof()\nread_u8"), None).unwrap_err();
    assert_eq!(err.diagnostic().kind, ScriptDiagnosticKind::Read);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
    let doc = document(&[3, 65]);
    let err = execute_script_request(
        &doc,
        &request(
            "write 0 03\nfield size u8\nassert_value $size<=remaining()\nfield_bytes body $size",
        ),
        None,
    )
    .unwrap_err();
    assert!(matches!(err, ScriptError::ConditionFailed { line: 3 }));
    assert_eq!(doc.read(0, 2).unwrap(), [3, 65]);
    assert!(!doc.can_undo());
}

const TEMPLATE: &str = include_str!("../../../examples/layout-array/bounded-stream/template.json");
const DATA: &[u8] = include_bytes!("../../../examples/layout-array/bounded-stream/data.txt");
fn window_definition(doc: &Document) -> LayoutArrayDefinition {
    let template = load_template_json(TEMPLATE).unwrap();
    let analysis = parse_document_with_template(doc, &template, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[2].offset, 6);
    assert_eq!(analysis.fields[0].children[2].value, "63");
    analysis.layout_arrays["frame.packets"].definition.clone()
}
fn page(index: &mut LayoutArrayView, doc: &Document) -> Result<LayoutArrayRead, LayoutArrayError> {
    let request = LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start: 0,
        page_size: 1,
        budget: Default::default(),
    };
    index.read(doc, &request, None)
}

#[test]
fn json_eof_respects_the_reserved_window_and_keeps_following_fields_outside() {
    assert_eq!(DATA, b"!2AB1C?\n");
    let doc = document(DATA);
    let definition = window_definition(&doc);
    assert_eq!((definition.offset, definition.byte_len), (1, Some(5)));
    let mut index = LayoutArrayView::open(&doc, &definition).unwrap();
    let result = page(&mut index, &doc).unwrap();
    assert_eq!((result.items[0].offset, result.items[0].size), (1, 5));
    let records = &result.items[0].field.children[0].children;
    assert_eq!(
        records
            .iter()
            .map(|f| (f.offset, f.size))
            .collect::<Vec<_>>(),
        [(1, 3), (4, 2)]
    );
    assert_eq!(records[1].children[1].value, "C");
    assert_eq!(result.bytes_read, 5);
    assert_eq!(index.indexed_byte_len(), Some(5));
}

#[test]
fn script_local_window_reads_do_not_replace_the_callers_position() {
    let doc = document(DATA);
    let definition = window_definition(&doc);
    let source = format!(
        "{}\nseek 7\nlayout_view packets PacketWindow 1 1 5\nlet item read_item packets 0\nassert_value tell()==7 && remaining()==1 && view_end()==8\nlet records $item.records\nassert_value len($records)==2\n",
        definition.source
    );
    let execution = execute_script_request(&doc, &request(&source), None).unwrap();
    assert_eq!(execution.cursor, 7);
    let ScriptValue::Array { values } = &execution.values["records"] else {
        panic!("expected records")
    };
    assert_eq!(values.len(), 2);
    assert!(execution.planned_edits().is_empty());
}

#[test]
fn layout_checks_fail_before_crossing_the_window_and_roll_back_index_state() {
    let doc = document(b"!9AB1C?\n");
    let definition = window_definition(&doc);
    let mut index = LayoutArrayView::open(&doc, &definition).unwrap();
    let err = page(&mut index, &doc).unwrap_err();
    let LayoutArrayError::Item { index: 0, error } = err else {
        panic!("expected first-item failure")
    };
    assert_eq!(error.diagnostic().kind, ScriptDiagnosticKind::Assertion);
    assert_eq!(error.diagnostic().line, Some(7));
    assert_eq!(index.indexed_byte_len(), None);
    assert_eq!(index.checkpoint_count(), 1);
}

#[test]
fn value_only_reducers_cannot_inherit_position_from_the_completed_layout() {
    let doc = document(DATA);
    for body in [
        "return tell()",
        "let n remaining()\nreturn $n",
        "if eof()\nreturn 0\nendif\nreturn 1",
        "call n Inner\nreturn $n",
    ] {
        let mut definition = window_definition(&doc);
        definition.source =
            definition
                .source
                .replacen("layout PacketWindow", "layout PacketWindow state", 1);
        definition.source.push_str(&format!("\nfunction Next state item index\n{body}\nendfunction\nfunction Inner\nreturn view_end()\nendfunction\n"));
        definition.carry = Some(LayoutArrayCarry {
            initial: ScriptValue::from(0),
            reducer: "Next".into(),
        });
        let mut index = LayoutArrayView::open(&doc, &definition).unwrap();
        let err = page(&mut index, &doc).unwrap_err();
        assert!(
            err.to_string().contains("parser position is unavailable"),
            "{body}: {err}"
        );
        assert_eq!(index.checkpoint_count(), 1);
        assert_eq!(index.indexed_byte_len(), None);
    }
}

#[test]
fn debugger_and_frame_watches_observe_current_position_without_extra_reads() {
    let doc = document(&[1, 2, 3]);
    let env = environment(&doc, ScriptPermissions::READ_ONLY);
    let req = request(
        "function consume\nread_u8\nreturn tell()\nendfunction\ncall next consume\nassert_value $next==1 && remaining()==2",
    );
    let normal = execute_script_request_in_environment(&doc, &req, &env, None).unwrap();
    let mut cursors = Vec::new();
    let debug = debug_script_with_progress_in_environment(
        &doc,
        &req,
        &env,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(state.evaluate_watch("tell()")?, state.cursor);
                assert_eq!(state.evaluate_watch("remaining()")?, 3 - state.cursor);
                assert_eq!(state.evaluate_watch("view_end()")?, 3);
                for frame in 0..state.frames.len() {
                    assert_eq!(state.evaluate_frame_watch(frame, "tell()")?, state.cursor);
                }
                let restored: ScriptDebugState =
                    serde_json::from_value(serde_json::to_value(&state).unwrap()).unwrap();
                assert_eq!(restored.evaluate_watch("tell()")?, state.cursor);
                let mut invalid = state.clone();
                invalid.cursor = 4;
                assert!(invalid.evaluate_watch("remaining()").is_err());
                cursors.push(state.cursor);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(normal, debug);
    assert!(cursors.contains(&0) && cursors.contains(&1));
}

#[test]
fn position_predicate_loops_still_obey_statement_and_cancellation_limits() {
    let view = Probe::new(1);
    let source = "while remaining()\nendwhile";
    let error = execute_script(
        &view,
        source,
        0,
        ScriptLimits {
            statements: 7,
            ..Default::default()
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, ScriptError::StatementLimit { limit: 7 }));
    let cancel = AtomicBool::new(false);
    let error = execute_script_with_progress(
        &view,
        source,
        0,
        ScriptLimits::default(),
        Some(&cancel),
        |done, _| {
            if done == 3 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap_err();
    assert!(matches!(error, ScriptError::Cancelled));
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn overlay_reads_use_the_same_fixed_view_bounds_and_commit_as_one_undo() {
    let mut doc = document(&[0, 65, 66]);
    let execution = execute_script_request(&doc, &request("write_u8 0 remaining()-1\nfield size u8\nassert_value $size==remaining()\nfield_bytes data $size\nassert_value eof() && view_end()==3"), None).unwrap();
    assert_eq!(doc.read(0, 3).unwrap(), [0, 65, 66]);
    assert!(!doc.can_undo());
    apply_script_execution(&mut doc, &execution).unwrap();
    assert_eq!(doc.read(0, 3).unwrap(), [2, 65, 66]);
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 3).unwrap(), [0, 65, 66]);
    assert!(!doc.can_undo());
}
