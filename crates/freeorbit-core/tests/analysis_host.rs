use freeorbit_core::*;
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

const TEMPLATE: &str = include_str!("../../../templates/layout-deferred-array.json");
const DATA: &[u8] = include_bytes!("../../../examples/layout-array/deferred/data.txt");
const ARRAY: &str = "frame.packet.records";
#[path = "analysis_host/conditions.rs"]
mod conditions;
#[path = "analysis_host/template_arrays.rs"]
mod template_arrays;

#[derive(Default)]
struct Signals {
    generation: AtomicU64,
    reads: Mutex<Vec<(u64, usize)>>,
    cancel: AtomicBool,
    cancel_on_trailer: AtomicBool,
}

impl Signals {
    fn reads(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut *self.reads.lock().unwrap())
    }
}

struct Probe {
    id: SourceId,
    bytes: Vec<u8>,
    signals: Arc<Signals>,
}

impl ByteView for Probe {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn revision(&self) -> u64 {
        0
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        self.signals.generation.load(Ordering::Relaxed)
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        let start = usize::try_from(offset).map_err(|_| DocumentError::OutOfBounds)?;
        let end = start
            .checked_add(output.len())
            .ok_or(DocumentError::OutOfBounds)?;
        output.copy_from_slice(
            self.bytes
                .get(start..end)
                .ok_or(DocumentError::OutOfBounds)?,
        );
        self.signals
            .reads
            .lock()
            .unwrap()
            .push((offset, output.len()));
        if offset == 6 && self.signals.cancel_on_trailer.load(Ordering::Relaxed) {
            self.signals.cancel.store(true, Ordering::Relaxed);
        }
        Ok(output.len())
    }
}

fn session(capabilities: SessionCapabilities) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities,
        display_name: "probe".into(),
        source_generation: 0,
    }
}

fn host(data: &[u8]) -> (AnalysisHost<Probe>, Arc<Signals>) {
    let signals = Arc::new(Signals::default());
    let view = Probe {
        id: SourceId::new(),
        bytes: data.to_vec(),
        signals: signals.clone(),
    };
    (
        AnalysisHost::new(view, session(SessionCapabilities::READ)).unwrap(),
        signals,
    )
}

fn call(
    host: &mut AnalysisHost<Probe>,
    operation: Value,
    cancel: Option<&AtomicBool>,
) -> AnalysisOutcome {
    let request = json!({"version": 1, "operation": operation});
    let reply = host.handle_json(request.to_string().as_bytes(), cancel);
    assert_eq!(reply.version, 1);
    // Actual adapters serialize the reply; make the v1 envelope round-trip.
    let bytes = serde_json::to_vec(&reply).unwrap();
    let decoded: AnalysisHostResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(reply, decoded);
    decoded.outcome
}

fn success(outcome: AnalysisOutcome) -> AnalysisHostResult {
    match outcome {
        AnalysisOutcome::Ok(result) => result,
        AnalysisOutcome::Error(error) => panic!("unexpected fault: {error:?}"),
    }
}
fn code(outcome: AnalysisOutcome) -> AnalysisErrorCode {
    match outcome {
        AnalysisOutcome::Error(error) => error.code,
        AnalysisOutcome::Ok(result) => panic!("unexpected result: {result:?}"),
    }
}
fn open(host: &mut AnalysisHost<Probe>, template: Value) -> (u64, Box<StructureAnalysis>) {
    let result = success(call(
        host,
        json!({"kind":"parse_template","request":{"template": template}}),
        None,
    ));
    let AnalysisHostResult::Analysis {
        analysis_id,
        analysis,
    } = result
    else {
        panic!()
    };
    (analysis_id, analysis)
}
fn deferred(host: &mut AnalysisHost<Probe>) -> (u64, Box<StructureAnalysis>) {
    open(host, serde_json::from_str(TEMPLATE).unwrap())
}
fn seek(id: u64, start: u64) -> Value {
    json!({"kind":"read_array_page","request":{"analysis_id":id,"path":ARRAY,"start":start,"page_size":1,
        "budget":{"records":1,"statements":1000,"bytes_read":64}}})
}
fn get(host: &mut AnalysisHost<Probe>, id: u64) -> AnalysisOutcome {
    call(
        host,
        json!({"kind":"get_analysis","request":{"analysis_id":id}}),
        None,
    )
}

#[test]
fn wire_batches_resume_and_publish_dependent_fields_without_decoding_records_twice() {
    let (mut host, signals) = host(DATA);
    let (id, initial) = deferred(&mut host);
    assert_eq!(initial.status, FieldStatus::Deferred);
    assert_eq!(signals.reads(), [(7, 1)]);
    let AnalysisHostResult::ArrayPage {
        page,
        analysis_changed: false,
        ..
    } = success(call(&mut host, seek(id, 2), None))
    else {
        panic!()
    };
    let AnalysisPageResult::Layout(first) = *page else {
        panic!()
    };
    assert_eq!(first.state, LayoutArrayReadState::Seeking);
    assert_eq!((first.position.index, first.position.offset), (1, 2));
    assert_eq!(signals.reads(), [(0, 1), (1, 1)]);
    let AnalysisHostResult::ArrayPage {
        page,
        analysis_changed: true,
        ..
    } = success(call(&mut host, seek(id, 2), None))
    else {
        panic!()
    };
    let AnalysisPageResult::Layout(last) = *page else {
        panic!()
    };
    assert_eq!(last.state, LayoutArrayReadState::ArrayEnd);
    assert_eq!(last.array.index_id, first.array.index_id);
    assert_eq!(last.position.offset, 6);
    assert_eq!(signals.reads(), [(2, 3), (5, 1), (6, 1), (7, 1)]);
    let AnalysisHostResult::Analysis { analysis, .. } = success(get(&mut host, id)) else {
        panic!()
    };
    assert_eq!(analysis.status, FieldStatus::Complete);
    let fields = &analysis.fields[0].children[0].children;
    assert_eq!(
        (fields[0].size, fields[1].offset, fields[1].value.as_str()),
        (6, 6, "33")
    );
    assert!(signals.reads().is_empty());
    let AnalysisHostResult::ArrayPage {
        page,
        analysis_changed: false,
        ..
    } = success(call(&mut host, seek(id, 1), None))
    else {
        panic!()
    };
    let AnalysisPageResult::Layout(page) = *page else {
        panic!()
    };
    assert_eq!(page.items[0].field.children[0].value, "BCD");
    assert_eq!(signals.reads(), [(2, 3), (5, 1)]);
}

#[test]
fn failed_or_canceled_replacement_does_not_destroy_the_current_analysis() {
    let (mut first, signals) = host(DATA);
    let (mut second, other_signals) = host(DATA);
    let (id, _) = deferred(&mut first);
    let (other_id, _) = deferred(&mut second);
    assert_ne!(id, other_id);
    signals.reads();
    other_signals.reads();
    assert_eq!(
        code(get(&mut second, id)),
        AnalysisErrorCode::UnknownAnalysis
    );
    let mut invalid = serde_json::from_str::<Value>(TEMPLATE).unwrap();
    invalid["schema_version"] = json!(99);
    assert_eq!(
        code(call(
            &mut first,
            json!({"kind":"parse_template","request":{"template":invalid}}),
            None
        )),
        AnalysisErrorCode::TemplateError
    );
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        code(call(&mut first, seek(id, 2), Some(&cancelled))),
        AnalysisErrorCode::Cancelled
    );
    assert!(signals.reads().is_empty());
    assert!(other_signals.reads().is_empty());
    success(get(&mut first, id));
    let (new_id, _) = deferred(&mut first);
    assert_eq!(
        code(get(&mut first, id)),
        AnalysisErrorCode::UnknownAnalysis
    );
    let closed = success(call(
        &mut first,
        json!({"kind":"close_analysis","request":{"analysis_id":new_id}}),
        None,
    ));
    assert_eq!(
        closed,
        AnalysisHostResult::Closed {
            analysis_id: new_id
        }
    );
    assert_eq!(
        code(get(&mut first, new_id)),
        AnalysisErrorCode::UnknownAnalysis
    );
}

#[test]
fn cancellation_during_metadata_replay_publishes_no_new_extent() {
    let (mut host, signals) = host(DATA);
    let (id, _) = deferred(&mut host);
    signals.reads();
    success(call(&mut host, seek(id, 2), None));
    signals.reads();
    signals.cancel_on_trailer.store(true, Ordering::Relaxed);
    let result = call(&mut host, seek(id, 2), Some(&signals.cancel));
    assert_eq!(code(result), AnalysisErrorCode::Cancelled);
    assert_eq!(signals.reads(), [(2, 3), (5, 1), (6, 1)]);
    let AnalysisHostResult::Analysis { analysis, .. } = success(get(&mut host, id)) else {
        panic!()
    };
    assert_eq!(analysis.status, FieldStatus::Deferred);
    signals.cancel_on_trailer.store(false, Ordering::Relaxed);
    signals.cancel.store(false, Ordering::Relaxed);
    assert!(matches!(
        success(call(&mut host, seek(id, 2), Some(&signals.cancel))),
        AnalysisHostResult::ArrayPage {
            analysis_changed: true,
            ..
        }
    ));
    assert_eq!(signals.reads(), [(6, 1), (7, 1)]);
    signals.generation.store(1, Ordering::Relaxed);
    assert_eq!(code(get(&mut host, id)), AnalysisErrorCode::StaleSource);
    assert!(signals.reads().is_empty());
}

#[test]
fn packed_request_uses_only_retained_type_and_range_metadata() {
    let (mut host, signals) = host(&[10, 0, 20, 0, 30, 0]);
    let mut template =
        serde_json::from_str::<Value>(include_str!("../../../templates/paged-word-array.json"))
            .unwrap();
    template["fields"][0]["kind"]["count"] = json!(3);
    let (id, _) = open(&mut host, template);
    assert!(signals.reads().is_empty());
    let request = json!({"kind":"read_array_page","request":{"analysis_id":id,"path":"words","start":2,"page_size":1}});
    let AnalysisHostResult::ArrayPage {
        page,
        analysis_changed: false,
        ..
    } = success(call(&mut host, request.clone(), None))
    else {
        panic!()
    };
    let AnalysisPageResult::Packed(page) = *page else {
        panic!()
    };
    assert_eq!(page.page.values.len(), 1);
    assert_eq!(
        (
            page.fields[0].path.as_str(),
            page.fields[0].offset,
            page.fields[0].children[0].value.as_str()
        ),
        ("words[2]", 4, "30")
    );
    assert_eq!(signals.reads(), [(4, 2)]);
    for key in ["offset", "checkpoints", "binding", "source_path", "types"] {
        let mut forged = request.clone();
        forged["request"][key] = json!(0);
        assert_eq!(
            code(call(&mut host, forged, None)),
            AnalysisErrorCode::InvalidRequest
        );
    }
    assert!(signals.reads().is_empty());
}

#[test]
fn layout_index_cache_is_bounded_and_reopens_evicted_arrays() {
    let (mut host, signals) = host(b"123456789");
    let fields: Vec<_> = (0..9).map(|i| json!({"id":format!("row{i}"),"name":format!("Row {i}"),"at":i,
        "kind":{"type":"layout_array","count":1,"span":1,"program":{"source":"layout Row\nfield byte u8\nendlayout","layout":"Row"}}})).collect();
    let (id, _) = open(
        &mut host,
        json!({"schema_version":1,"id":"many","name":"Many","fields":fields}),
    );
    let read = |host: &mut AnalysisHost<Probe>, i| {
        let request = json!({"kind":"read_array_page","request":{"analysis_id":id,"path":format!("row{i}"),"start":0,"page_size":1}});
        let AnalysisHostResult::ArrayPage { page, .. } = success(call(host, request, None)) else {
            panic!()
        };
        let AnalysisPageResult::Layout(page) = *page else {
            panic!()
        };
        page.array.index_id
    };
    let first = read(&mut host, 0);
    assert_eq!(read(&mut host, 0), first);
    for i in 1..=MAX_ANALYSIS_HOST_LAYOUT_INDICES {
        read(&mut host, i);
    }
    assert_ne!(read(&mut host, 0), first);
    assert_eq!(signals.reads().len(), 11);
}

#[test]
fn versioned_faults_distinguish_bad_wire_syntax_permissions_and_limits() {
    let signals = Arc::new(Signals::default());
    let view = Probe {
        id: SourceId::new(),
        bytes: vec![0],
        signals: signals.clone(),
    };
    let denied = AnalysisHost::new(view, session(SessionCapabilities::empty()));
    assert_eq!(denied.err().unwrap().code, AnalysisErrorCode::ReadDenied);
    assert!(signals.reads().is_empty());
    let (mut host, signals) = host(DATA);
    assert_eq!(
        code(host.handle_json(b"{", None).outcome),
        AnalysisErrorCode::InvalidJson
    );
    assert_eq!(
        code(
            host.handle_json(br#"{"version":2,"operation":{"kind":"describe"}}"#, None)
                .outcome
        ),
        AnalysisErrorCode::UnsupportedVersion
    );
    assert_eq!(
        code(
            host.handle_json(&vec![b' '; MAX_ANALYSIS_HOST_LINE_BYTES + 1], None)
                .outcome
        ),
        AnalysisErrorCode::LimitExceeded
    );
    let write = json!({"kind":"run_script","request":{"source":"write 0 00"}});
    assert_eq!(
        code(call(&mut host, write, None)),
        AnalysisErrorCode::PermissionDenied
    );
    assert!(signals.reads().is_empty());
    let script = include_str!("../../../examples/scripts/lazy-arrays/read.fobscript");
    let sample_data = include_bytes!("../../../examples/scripts/lazy-arrays/data.txt");
    let (mut scripts, _) = self::host(sample_data);
    let AnalysisHostResult::Script(plan) = success(call(
        &mut scripts,
        json!({"kind":"run_script","request":{"source":script}}),
        None,
    )) else {
        panic!()
    };
    assert_eq!(plan.structure[0].children[1].value, "DEF");
    assert!(!plan.values.contains_key("records"));
    assert!(plan.edits.is_empty());
}

#[test]
fn byte_ranges_and_template_validation_are_strict_and_preserve_the_active_tree() {
    let (mut h, signals) = host(DATA);
    let (id, _) = deferred(&mut h);
    signals.reads();
    let mut doc: Value =
        serde_json::from_str(include_str!("../../../templates/checked-packet.json")).unwrap();
    let ready = success(call(
        &mut h,
        json!({"kind":"validate_template","request":{"template":doc}}),
        None,
    ));
    assert!(matches!(
        ready,
        AnalysisHostResult::TemplateValid { fields: 1, .. }
    ));
    doc["fields"][0]["kind"]["fields"][2]["kind"]["condition"]["expr"] = json!("0 && bad(5)");
    assert_eq!(
        code(call(
            &mut h,
            json!({"kind":"validate_template","request":{"template":doc}}),
            None
        )),
        AnalysisErrorCode::TemplateError
    );
    for request in [
        json!({"offset":0,"length":0}),
        json!({"offset":0,"length":4097}),
        json!({"offset":u64::MAX,"length":2}),
        json!({"offset":0,"length":1,"path":"other"}),
    ] {
        assert_eq!(
            code(call(
                &mut h,
                json!({"kind":"read_bytes","request":request}),
                None
            )),
            AnalysisErrorCode::InvalidRequest
        );
    }
    assert!(signals.reads().is_empty());
    let range = success(call(
        &mut h,
        json!({"kind":"read_bytes","request":{"offset":1,"length":3}}),
        None,
    ));
    assert!(
        matches!(range,AnalysisHostResult::Bytes{hex,ascii,..} if hex=="334243" && ascii=="3BC")
    );
    assert_eq!(signals.reads(), [(1, 3)]);
    success(call(
        &mut h,
        json!({"kind":"analyze_static","request":{}}),
        None,
    ));
    success(call(
        &mut h,
        json!({"kind":"get_analysis","request":{"analysis_id":id}}),
        None,
    ));
}

#[test]
fn static_inspection_reuses_one_report_and_pages_filtered_unicode_without_rereading() {
    let (mut h, signals) = host("示例文字\0Example Test\0OTHER\0eXample two\0".as_bytes());
    let summary = success(call(
        &mut h,
        json!({"kind":"analyze_static","request":{}}),
        None,
    ));
    let AnalysisHostResult::Static(info) = summary else {
        panic!()
    };
    assert_eq!(info.sha256.len(), 64);
    assert!(info.string_count >= 4);
    assert!(!signals.reads().is_empty());
    for (start, value, next) in [(0, "Example Test", Some(1)), (1, "eXample two", None)] {
        let result = success(call(
            &mut h,
            json!({"kind":"search_strings","request":{"contains":"EXAMPLE","encoding":"utf8","kind":"generic","start":start,"page_size":1}}),
            None,
        ));
        let AnalysisHostResult::Strings {
            items,
            total,
            next_start,
            ..
        } = result
        else {
            panic!()
        };
        assert_eq!((total, next_start), (2, next));
        assert_eq!(items[0].value, value);
    }
    let absent = success(call(
        &mut h,
        json!({"kind":"search_strings","request":{"region":"RT_MENU"}}),
        None,
    ));
    assert!(matches!(
        absent,
        AnalysisHostResult::Strings { total: 0, .. }
    ));
    let page = success(call(
        &mut h,
        json!({"kind":"search_strings","request":{"contains":"示例"}}),
        None,
    ));
    assert!(
        matches!(page,AnalysisHostResult::Strings{items,..} if items[0].offset==0 && items[0].byte_length==12)
    );
    for request in [
        json!({"page_size":0}),
        json!({"page_size":65}),
        json!({"minimum_characters":1}),
        json!({"contains":"文".repeat(171)}),
        json!({"region":"x".repeat(513)}),
        json!({"kind":"unknown"}),
        json!({"path":"C:/other"}),
    ] {
        assert_eq!(
            code(call(
                &mut h,
                json!({"kind":"search_strings","request":request}),
                None
            )),
            AnalysisErrorCode::InvalidRequest
        );
    }
    assert!(signals.reads().is_empty());
    success(call(
        &mut h,
        json!({"kind":"search_strings","request":{"minimum_characters":6}}),
        None,
    ));
    assert!(!signals.reads().is_empty());
    let search = json!({"kind":"search_strings","request":{"minimum_characters":6}});
    assert_eq!(
        code(call(&mut h, search.clone(), Some(&AtomicBool::new(true)))),
        AnalysisErrorCode::Cancelled
    );
    signals.generation.store(1, Ordering::Relaxed);
    assert_eq!(
        code(call(&mut h, search, None)),
        AnalysisErrorCode::StaleSource
    );
    assert!(signals.reads().is_empty());
}
