use freeorbit_core::*;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

const SAMPLE: &str = include_str!("../../../examples/scripts/lazy-arrays/read.fobscript");
const DATA: &[u8] = include_bytes!("../../../examples/scripts/lazy-arrays/data.txt");
const ROW: &str =
    "layout Row\nfield length_ascii u8\nfield_utf8 text ($length_ascii - 48)\nendlayout\n";

struct Probe<'a> {
    data: Option<&'a [u8]>,
    source: SourceId,
    reads: Mutex<Vec<(u64, usize)>>,
    generation: AtomicU64,
    invalidate: bool,
    sparse: bool,
}

impl<'a> Probe<'a> {
    fn new(data: Option<&'a [u8]>) -> Self {
        Self {
            data,
            source: SourceId::new(),
            reads: Mutex::new(Vec::new()),
            generation: AtomicU64::new(0),
            invalidate: false,
            sparse: false,
        }
    }
    fn reads(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut *self.reads.lock().unwrap())
    }
}

impl ByteView for Probe<'_> {
    fn len(&self) -> u64 {
        self.data.map_or(u64::MAX, |data| data.len() as u64)
    }
    fn revision(&self) -> u64 {
        0
    }
    fn source_id(&self) -> SourceId {
        self.source
    }
    fn source_generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((offset, output.len()));
        let end = offset
            .checked_add(output.len() as u64)
            .filter(|end| *end <= self.len())
            .ok_or(DocumentError::OutOfBounds)?;
        if let Some(data) = self.data {
            output.copy_from_slice(&data[offset as usize..end as usize]);
        } else {
            output.fill(42);
        }
        if self.invalidate {
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
        Ok(output.len())
    }
    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        let mut bytes = vec![0; length];
        self.read_into(offset, &mut bytes)?;
        Ok((bytes, vec![!self.sparse; length]))
    }
}

fn run(view: &impl ByteView, source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script(view, source, 0, Default::default(), None)
}

#[test]
fn structured_read_only_request_returns_records_not_handles_and_requires_read_grant() {
    let view = Probe::new(Some(DATA));
    let session = |capabilities| SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities,
        display_name: "sample".into(),
        source_generation: 0,
    };
    let json = serde_json::json!({"version":1,"operation":{"kind":"run_script","request":{"source":SAMPLE}}});
    let request = load_structured_analysis_request_json(&json.to_string()).unwrap();
    let denied =
        execute_structured_analysis(&view, session(SessionCapabilities::empty()), &request, None);
    assert!(matches!(denied, Err(StructuredAnalysisError::ReadDenied)));
    assert!(view.reads().is_empty());
    let result =
        execute_structured_analysis(&view, session(SessionCapabilities::READ), &request, None)
            .unwrap();
    let wire = serde_json::to_value(&result).unwrap();
    assert_eq!(wire["kind"], "script");
    let StructuredAnalysisResult::Script(plan) = result else {
        panic!("script plan")
    };
    assert!(plan.edits.is_empty());
    assert!(!plan.values.contains_key("records"));
    assert_eq!(plan.structure[0].offset, 5);
    assert_eq!(plan.structure[0].children[1].value, "DEF");
    let template = serde_json::json!({"version":1,"operation":{"kind":"parse_template","request":{
        "template": {"schema_version":1,"id":"probe","name":"Probe","fields":[{"id":"byte","name":"Byte","at":0,"kind":{"type":"scalar","dtype":"u8"}}]}
    }}});
    let template = load_structured_analysis_request_json(&template.to_string()).unwrap();
    view.reads();
    assert!(matches!(
        execute_structured_analysis(
            &view,
            session(SessionCapabilities::empty()),
            &template,
            None
        ),
        Err(StructuredAnalysisError::ReadDenied)
    ));
    assert!(view.reads().is_empty());
}

#[test]
fn huge_packed_view_has_metadata_only_open_and_exact_u64_indexing() {
    let view = Probe::new(None);
    let open = "packed_view bytes u8 0 18446744073709551615\nlet n array_count bytes\nlet span array_extent bytes";
    let metadata = run(&view, open).unwrap();
    assert_eq!(metadata.variables["n"], u64::MAX);
    assert_eq!(metadata.variables["span"], u64::MAX);
    assert!(!metadata.values.contains_key("bytes"));
    assert!(view.reads().is_empty());
    let result = run(
        &view,
        &format!("{open}\nfield_item tail bytes 18446744073709551614"),
    )
    .unwrap();
    assert_eq!(result.variables["tail"], 42);
    assert_eq!(result.structure[0].offset, u64::MAX - 1);
    assert_eq!(result.cursor, 0);
    assert_eq!(view.reads(), [(u64::MAX - 1, 1)]);
    assert!(run(&view, "packed_view invalid u16le 0 18446744073709551615").is_err());
    assert!(view.reads().is_empty());
}

#[test]
fn zero_width_records_cross_work_batches_without_backend_reads() {
    let view = Probe::new(Some(b""));
    let source = "record_type Empty\nendrecord\npacked_view packed Empty 0 2\nlet a read_item packed 0 + 1\nlayout Row\nendlayout\nlayout_view records Row 0 301 *\nlet b read_item records 300\nlet extent array_extent records";
    let mut progress = Vec::new();
    let result =
        execute_script_with_progress(&view, source, 0, Default::default(), None, |done, _| {
            progress.push(done)
        })
        .unwrap();
    let empty = ScriptValue::Record {
        fields: Default::default(),
    };
    assert_eq!(result.values["a"], empty);
    assert_eq!(result.values["b"], empty);
    assert_eq!(result.variables["extent"], 0);
    assert_eq!(result.statements, 306);
    assert_eq!(progress, [1, 2, 3, 4, 260, 305, 306]);
    assert!(view.reads().is_empty());
}

#[test]
fn executable_script_reads_only_prefix_and_target_then_publishes_exact_ranges() {
    let view = Probe::new(Some(DATA));
    let open = format!("{ROW}layout_view rows Row 0 3 9\nlet n array_count rows");
    assert_eq!(run(&view, &open).unwrap().variables["n"], 3);
    assert!(view.reads().is_empty());
    assert!(
        run(&view, &format!("{open}\nlet extent array_extent rows"))
            .unwrap_err()
            .to_string()
            .contains("not indexed")
    );
    assert!(view.reads().is_empty());

    let execution = run(&view, SAMPLE).unwrap();
    assert_eq!(execution.cursor, 0);
    assert_eq!(execution.variables["extent"], 9);
    assert_eq!(execution.variables["trailer"], u64::from(b'!'));
    assert!(!execution.values.contains_key("records"));
    assert!(execution.planned_edits().is_empty());
    let last = &execution.structure[0];
    assert_eq!(
        (last.path.as_str(), last.offset, last.size),
        ("script.fields.last[0]", 5, 4)
    );
    assert_eq!(last.children[1].value, "DEF");
    assert!(last.children[1].path.starts_with(&last.path));
    assert_eq!(
        view.reads(),
        [
            (0, 1),
            (1, 2),
            (3, 1),
            (4, 1),
            (5, 1),
            (6, 3),
            (0, 1),
            (1, 2),
            (9, 1)
        ]
    );
    assert_eq!(execution.statements, 20);
}

#[test]
fn checkpoints_reuse_target_boundary_and_are_invalidated_by_planned_edits() {
    let view = Probe::new(Some(b"1A1B1C"));
    let source = format!(
        "{ROW}layout_view rows Row 0 2 *\nlet before read_item rows 1\nlet again read_item rows 1\nwrite 0 33\nlet after read_item rows 1\nlet extent array_extent rows"
    );
    let execution = run(&view, &source).unwrap();
    let text = |name| match &execution.values[name] {
        ScriptValue::Record { fields } => fields["text"].clone(),
        _ => panic!("expected record"),
    };
    assert_eq!(text("before"), ScriptValue::Text { value: "B".into() });
    assert_eq!(text("again"), text("before"));
    assert_eq!(text("after"), ScriptValue::Text { value: "C".into() });
    assert_eq!(execution.variables["extent"], 6);
    // The second lookup starts at the cached second row. After the write it
    // must decode the new first row and place the second at offset four.
    assert_eq!(
        view.reads(),
        [
            (0, 1),
            (1, 1),
            (2, 1),
            (3, 1),
            (2, 1),
            (3, 1),
            (0, 1),
            (1, 3),
            (4, 1),
            (5, 1)
        ]
    );
}

#[test]
fn lazy_work_shares_budgets_and_refuses_sparse_stale_or_canceled_reads() {
    let view = Probe::new(Some(DATA));
    let source = format!("{ROW}layout_view rows Row 0 3 9\nlet row read_item rows 2");
    let budget = ScriptLimits {
        bytes_accessed: 6,
        ..Default::default()
    };
    assert!(matches!(
        execute_script(&view, &source, 0, budget, None),
        Err(ScriptError::AccessLimit { limit: 6 })
    ));
    assert_eq!(view.reads(), [(0, 1), (1, 2), (3, 1), (4, 1), (5, 1)]);
    let budget = ScriptLimits {
        statements: 2,
        ..Default::default()
    };
    assert!(matches!(
        execute_script(&view, &source, 0, budget, None),
        Err(ScriptError::StatementLimit { limit: 2 })
    ));
    assert!(view.reads().is_empty());
    let mut stale = Probe::new(Some(DATA));
    stale.invalidate = true;
    assert!(matches!(
        run(&stale, &source),
        Err(ScriptError::StaleDocument)
    ));
    let mut sparse = Probe::new(Some(DATA));
    sparse.sparse = true;
    assert!(run(&sparse, "packed_view bytes u8 0 2\nlet x read_item bytes 1").is_err());
    assert!(run(&sparse, &source).is_err());
    let cancel = AtomicBool::new(false);
    let result = execute_script_with_progress(
        &view,
        &source,
        0,
        Default::default(),
        Some(&cancel),
        |done, _| {
            if done > 2 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
}

#[test]
fn record_scope_cannot_escape_its_read_fence_or_open_more_views_or_plan_writes() {
    let view = Probe::new(Some(DATA));
    let source = format!("{ROW}layout_view rows Row 0 3 6\nlet row read_item rows 2");
    assert!(run(&view, &source).is_err());
    assert_eq!(view.reads(), [(0, 1), (1, 2), (3, 1), (4, 1), (5, 1)]);
    for (body, grant) in [
        ("packed_view recursive u8 0 1", "nested_array_view"),
        ("write 0 00", "edit_overlay"),
    ] {
        let source = format!(
            "function Helper\n{body}\nendfunction\nlayout Bad\ncall ignored Helper\nendlayout\nlayout_view rows Bad 0 1 *\nlet row read_item rows 0"
        );
        assert!(
            matches!(run(&view, &source), Err(ScriptError::PermissionDenied { capability, .. }) if capability == grant)
        );
        assert!(view.reads().is_empty());
    }
}

#[test]
fn views_are_local_and_bounded_across_calls_and_namespaced_layouts_keep_original_index() {
    let view = Probe::new(Some(b"ABC"));
    let request = ScriptRequest {
        source: "import \"lib.fobscript\" as Wire\nlayout_view_indexed rows Wire::Row 0 3 *\nlet last read_item rows 2\nlet final_byte $last.byte\nclose_view rows\nlet rows 7".into(),
        modules: [("lib.fobscript".into(), "layout Row index\nif_eq $index 2\nfield byte u8\nelse\nskip 1\nendif\nendlayout".into())].into(),
        initial_cursor: 0,
        limits: Default::default(),
    };
    let result = execute_script_request(&view, &request, None).unwrap();
    assert_eq!(result.variables["final_byte"], u64::from(b'C'));
    assert_eq!(result.variables["rows"], 7);
    assert_eq!(view.reads(), [(2, 1)]);

    let eight = (0..8)
        .map(|i| format!("packed_view a{i} u8 0 1\n"))
        .collect::<String>();
    let function = "function Extra\npacked_view ninth u8 0 1\nreturn 1\nendfunction\n";
    assert!(
        run(&view, &format!("{function}{eight}call x Extra"))
            .unwrap_err()
            .to_string()
            .contains("at most 8")
    );
    assert_eq!(
        run(
            &view,
            &format!("{function}{eight}close_view a0\ncall x Extra\npacked_view a0 u8 0 1")
        )
        .unwrap()
        .variables["x"],
        1
    );
    assert!(run(&view, "function Get\nlet n array_count a\nreturn $n\nendfunction\npacked_view a u8 0 1\ncall x Get").unwrap_err().to_string().contains("unknown array view"));
    assert!(view.reads().is_empty());
}
