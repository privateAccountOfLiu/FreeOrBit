use freeorbit_core::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

fn fixture() -> (Document, TemplateParseRequest) {
    let template = load_template_json(
        r#"{
      "schema_version":1,"id":"debug.example","name":"Generic records",
      "fields":[
        {"id":"records","name":"Records","at":0,"kind":{"type":"repeat","count":3,"stride":2,
          "item":{"id":"item","name":"Record","at":0,"kind":{"type":"struct","fields":[
            {"id":"a","name":"A","at":0,"kind":{"type":"scalar","dtype":"u8"}},
            {"id":"b","name":"B","at":1,"kind":{"type":"scalar","dtype":"u8"}}]}}}},
        {"id":"end","name":"End","at":6,"kind":{"type":"scalar","dtype":"u8"}}]
    }"#,
    )
    .unwrap();
    (
        Document::new(Arc::new(MemorySource::new((0..64).collect()))),
        TemplateParseRequest {
            template: template.document().clone(),
            limits: ParseLimits::default(),
        },
    )
}

fn run(
    document: &Document,
    request: &TemplateParseRequest,
    options: &TemplateDebugOptions,
    callback: &mut dyn FnMut(TemplateDebugState) -> Result<TemplateDebugCommand, TemplateError>,
) -> Result<StructureAnalysis, TemplateError> {
    debug_document_with_template_request(
        document,
        request,
        None,
        TemplateDebugControl {
            options,
            pause_requested: None,
            on_pause: callback,
        },
    )
}

#[test]
fn stepping_and_normal_parsing_are_identical_and_repeat_paths_are_canonical() {
    let (document, request) = fixture();
    let normal = parse_document_with_template_request(&document, &request).unwrap();
    let mut states = Vec::new();
    let stepped = run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |state| {
            assert!(state.is_current(&document));
            states.push(state);
            Ok(TemplateDebugCommand::StepInto)
        },
    )
    .unwrap();
    assert_eq!(normal, stepped);
    let paths: Vec<_> = states.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "records",
            "records[0]",
            "records[0].a",
            "records[0].b",
            "records[1]",
            "records[1].a",
            "records[1].b",
            "records[2]",
            "records[2].a",
            "records[2].b",
            "end"
        ]
    );
    assert_eq!(
        states
            .last()
            .unwrap()
            .evaluate_watch("$value + $offset")
            .unwrap(),
        11
    );
    assert_eq!(states[0].reason, TemplateDebugReason::Entry);
    assert!(!document.can_undo());
    for state in states {
        let json = serde_json::to_string(&state).unwrap();
        assert_eq!(
            state,
            serde_json::from_str::<TemplateDebugState>(&json).unwrap()
        );
    }
}

#[test]
fn over_and_out_skip_descendants_but_breakpoints_override_them() {
    let (document, request) = fixture();
    let mut paths = Vec::new();
    run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |state| {
            paths.push(state.path);
            Ok(TemplateDebugCommand::StepOver)
        },
    )
    .unwrap();
    assert_eq!(paths, ["records", "end"]);
    let options = TemplateDebugOptions {
        breakpoints: vec!["records[1].a".into()],
        pause_on_entry: true,
    };
    let mut states = Vec::new();
    run(&document, &request, &options, &mut |state| {
        let command = if state.path == "records" {
            TemplateDebugCommand::StepOver
        } else {
            TemplateDebugCommand::StepOut
        };
        states.push(state);
        Ok(command)
    })
    .unwrap();
    assert_eq!(
        states.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
        ["records", "records[1].a", "records[2]", "end"]
    );
    assert_eq!(states[1].reason, TemplateDebugReason::Breakpoint);
}

#[test]
fn wildcard_breakpoints_hit_each_index_and_exact_paths_do_not_match_prefixes() {
    let (document, request) = fixture();
    let options = TemplateDebugOptions {
        breakpoints: vec!["records[*].b".into(), "record".into()],
        pause_on_entry: false,
    };
    let mut offsets = Vec::new();
    run(&document, &request, &options, &mut |state| {
        assert_eq!(state.reason, TemplateDebugReason::Breakpoint);
        offsets.push(state.offset);
        Ok(TemplateDebugCommand::Continue)
    })
    .unwrap();
    assert_eq!(offsets, [1, 3, 5]);
}

#[test]
fn stopped_or_cancelled_execution_never_returns_a_partial_analysis() {
    let (document, request) = fixture();
    assert!(matches!(
        run(
            &document,
            &request,
            &TemplateDebugOptions::default(),
            &mut |_| Ok(TemplateDebugCommand::Stop)
        ),
        Err(TemplateError::Cancelled)
    ));
    let cancellation = AtomicBool::new(false);
    let result = debug_document_with_template_request(
        &document,
        &request,
        Some(&cancellation),
        TemplateDebugControl {
            options: &TemplateDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |_| {
                cancellation.store(true, Ordering::Relaxed);
                Ok(TemplateDebugCommand::Continue)
            },
        },
    );
    assert!(matches!(result, Err(TemplateError::Cancelled)));
    assert!(matches!(
        parse_document_with_template_request_cancellable(&document, &request, Some(&cancellation)),
        Err(TemplateError::Cancelled)
    ));
}

#[test]
fn pause_request_is_consumed_and_observations_and_watch_are_bounded() {
    let (document, mut request) = fixture();
    request.template.fields = vec![request.template.fields[0].clone()];
    if let TemplateFieldKind::Repeat { count, .. } = &mut request.template.fields[0].kind {
        *count = 20;
    }
    let flag = AtomicBool::new(true);
    let mut count = 0;
    debug_document_with_template_request(
        &document,
        &request,
        None,
        TemplateDebugControl {
            options: &TemplateDebugOptions {
                breakpoints: vec![],
                pause_on_entry: false,
            },
            pause_requested: Some(&flag),
            on_pause: &mut |state| {
                if count == 0 {
                    assert_eq!(state.reason, TemplateDebugReason::Pause);
                    assert!(state.evaluate_watch("$value").is_err());
                }
                assert!(state.observed.len() <= MAX_TEMPLATE_OBSERVED_FIELDS);
                assert!(state.evaluate_watch("read_u8 0").is_err());
                assert!(state.evaluate_watch(&"1".repeat(1025)).is_err());
                count += 1;
                Ok(TemplateDebugCommand::StepInto)
            },
        },
    )
    .unwrap();
    assert_eq!(count, 61);
    assert!(!flag.load(Ordering::Relaxed));
}

#[test]
fn malformed_and_excessive_breakpoint_lists_are_rejected() {
    let (document, request) = fixture();
    for path in [
        "",
        "records[]",
        "records[*",
        "records.*",
        "records[x]",
        "records]",
        "a;read",
    ] {
        assert!(matches!(
            run(
                &document,
                &request,
                &TemplateDebugOptions {
                    breakpoints: vec![path.into()],
                    pause_on_entry: false
                },
                &mut |_| panic!("invalid path must not execute")
            ),
            Err(TemplateError::Validation(_))
        ));
    }
    assert!(
        run(
            &document,
            &request,
            &TemplateDebugOptions {
                breakpoints: vec!["records".into(); 65],
                pause_on_entry: false
            },
            &mut |_| panic!()
        )
        .is_err()
    );
}

#[test]
fn named_packed_layouts_have_the_same_paths_in_debugger_and_final_tree() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        2, b'x', 0, 3, 0, b'y', 0, 4, 0,
    ])));
    let template =
        load_template_json(include_str!("../../../templates/reusable-sequence.json")).unwrap();
    let request = TemplateParseRequest {
        template: template.document().clone(),
        limits: ParseLimits::default(),
    };
    let mut paths = Vec::new();
    let result = run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |state| {
            paths.push(state.path);
            Ok(TemplateDebugCommand::StepInto)
        },
    )
    .unwrap();
    assert_eq!(
        result,
        parse_document_with_template_request(&document, &request).unwrap()
    );
    assert_eq!(
        paths,
        [
            "records",
            "records[0]",
            "records[0].label",
            "records[0].code",
            "records[1]",
            "records[1].label",
            "records[1].code"
        ]
    );
}

#[test]
fn inactive_conditions_do_not_pause_and_pointer_offsets_are_resolved_before_pause() {
    let (document, _) = fixture();
    let conditional =
        load_template_json(include_str!("../../../templates/conditional-header.json")).unwrap();
    let request = TemplateParseRequest {
        template: conditional.document().clone(),
        limits: ParseLimits::default(),
    };
    let mut paths = Vec::new();
    run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |state| {
            paths.push(state.path);
            Ok(TemplateDebugCommand::StepInto)
        },
    )
    .unwrap();
    assert_eq!(paths, ["flags"]);
    let document = Document::new(Arc::new(MemorySource::new(vec![
        8, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4,
    ])));
    let pointer =
        load_template_json(include_str!("../../../templates/pointer-header.json")).unwrap();
    let request = TemplateParseRequest {
        template: pointer.document().clone(),
        limits: ParseLimits::default(),
    };
    let options = TemplateDebugOptions {
        breakpoints: vec!["header.payload".into()],
        pause_on_entry: false,
    };
    let mut hits = 0;
    run(&document, &request, &options, &mut |state| {
        assert_eq!(state.offset, 8);
        assert_eq!(state.bytes_read, 8);
        assert_eq!(state.base, 0);
        hits += 1;
        Ok(TemplateDebugCommand::Continue)
    })
    .unwrap();
    assert_eq!(hits, 1);
}

struct ChangingSource {
    inner: MemorySource,
    generation: AtomicU64,
}
impl ByteSource for ChangingSource {
    fn capabilities(&self) -> SourceCapabilities {
        self.inner.capabilities()
    }
    fn id(&self) -> SourceId {
        self.inner.id()
    }
    fn len(&self) -> u64 {
        self.inner.len()
    }
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        self.inner.read_at(offset, output)
    }
}

#[test]
fn source_generation_changes_during_suspension_discard_all_results_on_resume() {
    let source = Arc::new(ChangingSource {
        inner: MemorySource::new(vec![0; 64]),
        generation: AtomicU64::new(0),
    });
    let document = Document::new(source.clone());
    let (_, request) = fixture();
    let result = run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |_| {
            source.generation.fetch_add(1, Ordering::Relaxed);
            Ok(TemplateDebugCommand::Continue)
        },
    );
    assert!(matches!(result, Err(TemplateError::StaleDocument)));
    assert!(!document.can_undo());
}

#[test]
fn snapshot_keeps_captured_identity_but_checks_backing_source_freshness() {
    let source = Arc::new(ChangingSource {
        inner: MemorySource::new(vec![0; 64]),
        generation: AtomicU64::new(0),
    });
    let document = Document::new(source.clone());
    let snapshot = document.snapshot();
    let binding = AnalysisDocumentBinding::capture(&snapshot);
    let (_, request) = fixture();
    let result = debug_document_with_template_request(
        &snapshot,
        &request,
        None,
        TemplateDebugControl {
            options: &TemplateDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |_| {
                source.generation.fetch_add(1, Ordering::Relaxed);
                Ok(TemplateDebugCommand::Continue)
            },
        },
    );
    assert!(matches!(result, Err(TemplateError::StaleDocument)));
    assert_eq!(AnalysisDocumentBinding::capture(&snapshot), binding);
    assert!(!binding.is_current(&snapshot));
    assert!(matches!(
        parse_document_with_template_request(&snapshot, &request),
        Err(TemplateError::StaleDocument)
    ));
}

#[test]
fn debugger_never_bypasses_parse_budgets_and_invalid_fields_match_normal_results() {
    let (document, mut request) = fixture();
    request.limits.max_total_read = 3;
    let normal = parse_document_with_template_request(&document, &request).unwrap();
    let debug = run(
        &document,
        &request,
        &TemplateDebugOptions::default(),
        &mut |state| {
            assert!(state.bytes_read <= 3);
            Ok(TemplateDebugCommand::StepInto)
        },
    )
    .unwrap();
    assert_eq!(normal, debug);
    assert_eq!(debug.status, FieldStatus::Invalid);
    request.limits.max_nodes = 2;
    assert_eq!(
        parse_document_with_template_request(&document, &request).unwrap(),
        run(
            &document,
            &request,
            &TemplateDebugOptions::default(),
            &mut |_| Ok(TemplateDebugCommand::StepInto)
        )
        .unwrap()
    );
}
