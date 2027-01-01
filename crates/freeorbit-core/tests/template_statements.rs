use freeorbit_core::*;
use serde_json::{Value, json};
use std::sync::Mutex;
#[path = "template_statements/control.rs"]
mod control;
#[path = "template_statements/lazy.rs"]
mod lazy;
#[path = "template_statements/loops.rs"]
mod loops;
struct Trace {
    id: SourceId,
    len: u64,
    reads: Mutex<Vec<(u64, usize)>>,
}
impl Trace {
    fn new(len: u64) -> Self {
        Self {
            id: SourceId::new(),
            len,
            reads: Mutex::new(vec![]),
        }
    }
}
impl ByteView for Trace {
    fn len(&self) -> u64 {
        self.len
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        0
    }
    fn revision(&self) -> u64 {
        0
    }
    fn read_into(&self, at: u64, out: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((at, out.len()));
        if at + out.len() as u64 > self.len {
            return Err(DocumentError::OutOfBounds);
        }
        for (i, b) in out.iter_mut().enumerate() {
            *b = (at + i as u64) as u8;
        }
        Ok(out.len())
    }
}
fn field(id: &str, kind: Value) -> Value {
    json!({"id":id,"name":id,"at":0,"kind":kind})
}
fn scalar(id: &str, dtype: &str) -> Value {
    field(id, json!({"type":"scalar","dtype":dtype}))
}
fn value(expr: &str) -> Value {
    json!({"at":0,"dtype":"u64le","view_length":true,"expr":expr})
}
fn local(id: &str, dtype: &str, value: Value) -> Value {
    field(id, json!({"type":"local","dtype":dtype,"value":value}))
}
fn assign(id: &str, target: &str, value: Value) -> Value {
    field(id, json!({"type":"assign","target":target,"value":value}))
}
fn seek(value: Value, relative: bool) -> Value {
    field(
        "seek",
        json!({"type":"seek","value":value,"relative":relative}),
    )
}
fn named(id: &str, dtype: &str) -> Value {
    json!({"at":0,"dtype":dtype,"field":id})
}
fn sequence(id: &str, fields: Vec<Value>) -> Value {
    field(id, json!({"type":"sequence","fields":fields}))
}
fn parse(view: &Trace, fields: Vec<Value>) -> StructureAnalysis {
    let document = serde_json::from_value(
        json!({"schema_version":1,"id":"statements","name":"Statements","fields":fields}),
    )
    .unwrap();
    let compiled = compile_template(document).unwrap();
    parse_document_with_template(view, &compiled, ParseLimits::default())
}
fn cursor() -> Value {
    let mut input = value("$pos");
    input["sources"] = json!({"pos":{"at":0,"dtype":"u64le","cursor":true}});
    input
}

#[test]
fn locals_and_absolute_seek_restore_stream_position_without_losing_far_fields() {
    let view = Trace::new(32);
    let mut back = seek(named("saved", "u64le"), false);
    back["id"] = json!("back");
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                local("saved", "u64le", cursor()),
                seek(value("8"), false),
                scalar("far", "u16le"),
                back,
                scalar("first", "u8"),
                scalar("next", "u8"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let root = &analysis.fields[0];
    assert_eq!((root.offset, root.size, root.children.len()), (0, 10, 3));
    assert_eq!(
        root.children
            .iter()
            .map(|f| (f.name.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [("far", 8, 2), ("first", 0, 1), ("next", 1, 1)]
    );
    assert_eq!(*view.reads.lock().unwrap(), [(8, 2), (0, 1), (1, 1)]);
}
#[test]
fn signed_local_offsets_move_backwards_without_unsigned_wrap() {
    let view = Trace::new(16);
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                scalar("head", "u32le"),
                local("delta", "i16le", value("-2")),
                seek(named("delta", "i16le"), true),
                scalar("again", "u8"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(
        (
            analysis.fields[0].size,
            analysis.fields[0].children[1].offset
        ),
        (4, 2)
    );
    assert_eq!(*view.reads.lock().unwrap(), [(0, 4), (2, 1)]);
}
#[test]
fn nested_sequence_returns_final_cursor_not_its_high_watermark() {
    let view = Trace::new(32);
    let mut back = seek(value("0"), false);
    back["id"] = json!("back");
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                sequence(
                    "inner",
                    vec![
                        seek(value("8"), false),
                        scalar("far", "u16le"),
                        back,
                        scalar("first", "u8"),
                    ],
                ),
                scalar("tail", "u8"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].children[1].offset, 1);
    assert_eq!(analysis.fields[0].size, 10);
}
#[test]
fn locals_shadow_lexically_and_do_not_consume_byte_storage() {
    let array = |id: &str| {
        field(
            id,
            json!({"type":"paged_array","element":"u8","count":10,"count_from":named("n","u16le")}),
        )
    };
    let view = Trace::new(32);
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                local("n", "u16le", value("2")),
                sequence(
                    "inner",
                    vec![local("n", "u16le", value("3")), array("bytes")],
                ),
                array("bytes"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(
        (
            analysis.paged_arrays["root.inner.bytes"].count,
            analysis.paged_arrays["root.bytes"].count
        ),
        (3, 2)
    );
    assert_eq!(analysis.fields[0].size, 5);
    assert!(view.reads.lock().unwrap().is_empty());
}
#[test]
fn invalid_local_ranges_and_seek_targets_stop_before_following_reads() {
    for first in [
        local("n", "u8", value("256")),
        local("n", "i8", value("-129")),
        seek(value("-1"), false),
        seek(value("33"), false),
        seek(value("1/0"), false),
    ] {
        let view = Trace::new(32);
        let analysis = parse(
            &view,
            vec![sequence("root", vec![first, scalar("unreachable", "u8")])],
        );
        assert_eq!(
            analysis.status,
            FieldStatus::Invalid,
            "{:?}",
            analysis.diagnostics
        );
        assert!(view.reads.lock().unwrap().is_empty());
        assert_eq!(analysis.fields[0].children.len(), 1);
    }
}
#[test]
fn uniform_records_allow_metadata_computed_locals_but_not_cursor_driven_extents() {
    let view = Trace::new(200_000);
    let item = sequence(
        "row",
        vec![
            local("n", "u8", value("2")),
            field(
                "bytes",
                json!({"type":"paged_array","element":"u8","count":2,"count_from":named("n","u8")}),
            ),
        ],
    );
    let analysis = parse(
        &view,
        vec![field(
            "rows",
            json!({"type":"record_array","count":100000,"item":item}),
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.record_arrays["rows"].descriptor.stride, 2);
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn local_text_uses_typed_observations_without_inventing_byte_fields() {
    let view = Trace::new(8);
    let mut record = sequence(
        "root",
        vec![local("delta", "i16be", value("-2")), scalar("byte", "u8")],
    );
    record["presentation"] = json!({"value":[{"kind":"signed_decimal","field":"delta"}]});
    let analysis = parse(&view, vec![record]);
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert!(analysis.diagnostics.is_empty());
    assert_eq!(analysis.fields[0].value, "-2");
    assert_eq!(analysis.fields[0].children.len(), 1);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
}
#[test]
fn local_raw_signed_reads_preserve_their_type_and_do_not_move_the_cursor() {
    let view = Trace::new(256);
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                scalar("head", "u32le"),
                local(
                    "delta",
                    "i16le",
                    json!({"at":255,"dtype":"i8","base":"document"}),
                ),
                seek(named("delta", "i16le"), true),
                scalar("tail", "u8"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].children[1].offset, 3);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 4), (255, 1), (3, 1)]);
}
#[test]
fn seek_and_read_cannot_escape_a_fixed_parent_storage_window() {
    for steps in [
        vec![seek(value("9"), false), scalar("tail", "u8")],
        vec![seek(value("7"), false), scalar("tail", "u16le")],
    ] {
        let view = Trace::new(32);
        let analysis = parse(
            &view,
            vec![field(
                "frame",
                json!({"type":"struct","size":8,"fields":[sequence("body",steps)]}),
            )],
        );
        assert_ne!(analysis.status, FieldStatus::Complete);
        assert!(view.reads.lock().unwrap().is_empty());
    }
}
#[test]
fn template_debugger_observes_local_values_without_publishing_them_as_storage() {
    let view = Trace::new(32);
    let request = TemplateParseRequest {
        template: serde_json::from_value(json!({"schema_version":1,"id":"debug","name":"Debug",
        "fields":[sequence("root",vec![local("n","u8",value("7")),scalar("byte","u8")])]}))
        .unwrap(),
        limits: ParseLimits::default(),
    };
    let mut pauses = Vec::new();
    let mut on_pause = |state: TemplateDebugState| {
        pauses.push(state);
        Ok(TemplateDebugCommand::Continue)
    };
    let options = TemplateDebugOptions {
        pause_on_entry: false,
        breakpoints: vec!["root.byte".into()],
    };
    let analysis = debug_document_with_template_request(
        &view,
        &request,
        None,
        TemplateDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut on_pause,
        },
    )
    .unwrap();
    assert_eq!(analysis.fields[0].children.len(), 1);
    let observed = pauses[0]
        .observed
        .iter()
        .find(|node| node.path == "root.n")
        .unwrap();
    assert_eq!(
        (
            observed.kind.as_str(),
            observed.size,
            observed.unsigned_value
        ),
        ("local", 0, Some(7))
    );
}

#[test]
fn completed_hidden_local_at_the_exact_node_limit_is_not_treated_as_budget_failure() {
    let view = Trace::new(8);
    let request = TemplateParseRequest {
        template: serde_json::from_value(json!({"schema_version":1,"id":"limit","name":"Limit",
        "fields":[sequence("root",vec![local("n","u8",value("42"))])]}))
        .unwrap(),
        limits: ParseLimits {
            max_nodes: 2,
            ..ParseLimits::default()
        },
    };
    let analysis = parse_document_with_template_request_cancellable(&view, &request, None).unwrap();
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert!(analysis.fields[0].children.is_empty());
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn json_assignment_uses_the_nearest_local_without_registering_its_statement_id_as_a_binding() {
    let view = Trace::new(32);
    let analysis = parse(
        &view,
        vec![sequence(
            "root",
            vec![
                local("n", "u8", value("2")),
                sequence(
                    "change",
                    vec![assign("n", "n", value("3")), seek(named("n", "u8"), false)],
                ),
                sequence(
                    "inner",
                    vec![local("n", "u8", value("8")), assign("set", "n", value("1"))],
                ),
                scalar("tail", "u8"),
            ],
        )],
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(*view.reads.lock().unwrap(), [(3, 1)]);
    assert!(
        analysis.fields[0]
            .children
            .iter()
            .all(|node| node.path != "root.n")
    );
}

#[test]
fn json_assignment_rejects_mapped_shadowing_unknown_targets_and_out_of_range_values() {
    for steps in [
        vec![
            scalar("n", "u8"),
            assign("set", "n", value("2")),
            scalar("tail", "u8"),
        ],
        vec![assign("set", "missing", value("2")), scalar("tail", "u8")],
        vec![
            local("n", "i8", value("127")),
            assign("set", "n", value("128")),
            scalar("tail", "u8"),
        ],
        vec![
            local("n", "u8", value("3")),
            sequence(
                "inner",
                vec![scalar("n", "u8"), assign("set", "n", value("2"))],
            ),
            scalar("tail", "u8"),
        ],
    ] {
        let view = Trace::new(32);
        let analysis = parse(&view, vec![sequence("root", steps)]);
        assert_eq!(analysis.status, FieldStatus::Invalid);
        assert!(view.reads.lock().unwrap().len() <= 1);
    }
}

#[test]
fn assignments_update_retained_debug_watches_and_remain_zero_storage_events() {
    let view = Trace::new(8);
    let request = TemplateParseRequest {
        template: serde_json::from_value(json!({"schema_version":1,"id":"debug","name":"Debug",
            "fields":[sequence("root", vec![local("n","u8",value("2")),
                sequence("child",vec![assign("set","n",value("7"))]),scalar("tail","u8")])]}))
        .unwrap(),
        limits: ParseLimits::default(),
    };
    let mut pauses = Vec::new();
    let mut on_pause = |state: TemplateDebugState| {
        pauses.push(state);
        Ok(TemplateDebugCommand::Continue)
    };
    let options = TemplateDebugOptions {
        pause_on_entry: false,
        breakpoints: vec!["root.tail".into()],
    };
    let analysis = debug_document_with_template_request(
        &view,
        &request,
        None,
        TemplateDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut on_pause,
        },
    )
    .unwrap();
    assert_eq!(analysis.status, FieldStatus::Complete);
    let observations = &pauses[0].observed;
    assert_eq!(
        observations
            .iter()
            .find(|n| n.path == "root.n")
            .unwrap()
            .unsigned_value,
        Some(7)
    );
    let assignment = observations.iter().find(|n| n.kind == "assign").unwrap();
    assert_eq!((assignment.size, assignment.unsigned_value), (0, Some(7)));
}

#[test]
fn assertion_is_a_zero_width_guard_and_stops_the_sequence_before_following_io() {
    for (expr, valid) in [
        ("bits($raw,0,2) == 0 && ceil_div(9,4)==3", true),
        ("$raw != 0", false),
    ] {
        let view = Trace::new(8);
        let mut condition = named("tag", "u8");
        condition["expr"] = json!(expr);
        let guard = field(
            "guard",
            json!({"type":"assert","condition":condition,"message":"invalid packet tag"}),
        );
        let report = parse(
            &view,
            vec![sequence(
                "root",
                vec![scalar("tag", "u8"), guard, scalar("next", "u8")],
            )],
        );
        if valid {
            assert_eq!(
                report.status,
                FieldStatus::Complete,
                "{:?}",
                report.diagnostics
            );
            assert_eq!(report.fields[0].children.len(), 2);
            assert_eq!(report.fields[0].children[1].offset, 1);
            assert_eq!(*view.reads.lock().unwrap(), [(0, 1), (1, 1)]);
        } else {
            assert_ne!(report.status, FieldStatus::Complete);
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.offset == 1 && d.message == "invalid packet tag")
            );
            assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
        }
    }
}

#[test]
fn checked_packet_parses_padding_or_rejects_truncation_with_a_named_diagnostic() {
    let source = include_str!("../../../templates/checked-packet.json");
    let compiled = load_template_json(source).unwrap();
    for bytes in [
        vec![0x82, 65, 66, 0, 33],
        vec![0x82, 65, 66, 0],
        vec![0x80, 65, 66, 0, 33],
    ] {
        let pass = bytes[0] == 0x82 && bytes.len() == 5;
        let view = Document::new(std::sync::Arc::new(MemorySource::new(bytes)));
        let report = parse_document_with_template(&view, &compiled, ParseLimits::default());
        if pass {
            assert_eq!(
                report.status,
                FieldStatus::Complete,
                "{:?}",
                report.diagnostics
            );
            let fields = &report.fields[0].children;
            assert_eq!(fields.len(), 4);
            assert_eq!(fields[1].size, 2);
            assert_eq!(fields[3].offset, 4);
        } else {
            assert_ne!(report.status, FieldStatus::Complete);
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("Payload, padding or trailer"))
            );
        }
    }
    for invalid in ["", "bad\ntext", &"坏".repeat(171)] {
        let mut document: Value = serde_json::from_str(source).unwrap();
        document["fields"][0]["kind"]["fields"][2]["kind"]["message"] = json!(invalid);
        assert!(load_template_json(&document.to_string()).is_err());
    }
}
