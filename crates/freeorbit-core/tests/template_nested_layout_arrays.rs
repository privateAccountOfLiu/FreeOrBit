use freeorbit_core::*;
use serde_json::{Value, json};
use std::sync::Mutex;

const TEMPLATE: &str = include_str!("../../../templates/layout-nested-array.json");
const DATA: &[u8] = include_bytes!("../../../examples/layout-array/nested/data.txt");
const PATH: &str = "frame.packet.records";
const DEFERRED: &str = include_str!("../../../templates/layout-deferred-array.json");
const DEFERRED_DATA: &[u8] = include_bytes!("../../../examples/layout-array/deferred/data.txt");

struct Probe {
    data: Vec<u8>,
    id: SourceId,
    reads: Mutex<Vec<(u64, usize)>>,
}
impl Probe {
    fn new(data: &[u8]) -> Self {
        Self {
            data: data.into(),
            id: SourceId::new(),
            reads: Mutex::new(Vec::new()),
        }
    }
    fn take_reads(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut *self.reads.lock().unwrap())
    }
}
impl ByteView for Probe {
    fn len(&self) -> u64 {
        self.data.len() as u64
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
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((offset, output.len()));
        let start = usize::try_from(offset).map_err(|_| DocumentError::OutOfBounds)?;
        let data = self
            .data
            .get(start..start + output.len())
            .ok_or(DocumentError::OutOfBounds)?;
        output.copy_from_slice(data);
        Ok(data.len())
    }
}

fn parse(view: &impl ByteView, template: Value) -> StructureAnalysis {
    let request = TemplateParseRequest {
        template: serde_json::from_value(template).unwrap(),
        limits: Default::default(),
    };
    parse_document_with_template_request(view, &request).unwrap()
}
fn request(index: &LayoutArrayView, start: u64, page_size: usize) -> LayoutArrayReadRequest {
    LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start,
        page_size,
        budget: Default::default(),
    }
}
fn nested() -> Value {
    serde_json::from_str(TEMPLATE).unwrap()
}
fn plain() -> Value {
    serde_json::from_str(include_str!("../../../templates/layout-record-array.json")).unwrap()
}

#[test]
fn deferred_replay_rebuilds_bindings_before_and_after_verified_extent() {
    let view = Probe::new(&[2, b'A', b'3', b'B', b'C', b'D', b'0', 1, 0xA5, b'Z']);
    let mut json: Value = serde_json::from_str(DEFERRED).unwrap();
    json["fields"][0]["kind"]["size"] = json!(9);
    json["fields"][1]["at"] = json!(9);
    let fields = json["fields"][0]["kind"]["fields"][0]["kind"]["fields"]
        .as_array_mut()
        .unwrap();
    fields[0]["kind"]["count_from"] = json!({"at":0, "dtype":"u8", "field":"n"});
    fields.insert(
        0,
        json!({"id":"n","name":"Count","at":0,"kind":{"type":"scalar","dtype":"u8"}}),
    );
    fields.push(json!({
        "id":"payload","name":"Payload","at":0,
        "kind":{"type":"bytes","display":"hex","length":2,
            "length_from":{"at":0,"dtype":"u8","field":"trailer"}}
    }));
    let template = load_template_json(&json.to_string()).unwrap();
    let replay = |extents: &TemplateExtents| {
        continue_document_template(&view, &template, ParseLimits::default(), extents, None).unwrap()
    };
    let mut extents = TemplateExtents::default();
    let deferred = replay(&extents);
    assert_eq!(deferred.status, FieldStatus::Deferred);
    assert_eq!(view.take_reads(), [(0, 1), (9, 1)]);
    let declaration = &deferred.layout_arrays[PATH];
    assert_eq!(
        (declaration.definition.offset, declaration.definition.count),
        (1, 2)
    );
    let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
    let end = index.read(&view, &request(&index, 2, 1), None).unwrap();
    assert_eq!(end.state, LayoutArrayReadState::ArrayEnd);
    assert!(extents.record(&index).unwrap());
    view.take_reads();
    let complete = replay(&extents);
    assert_eq!(complete.status, FieldStatus::Complete);
    let packet = &complete.fields[0].children[0].children;
    assert_eq!(
        (packet[2].offset, packet[3].offset, packet[3].size),
        (7, 8, 1)
    );
    assert_eq!(view.take_reads(), [(0, 1), (7, 1), (8, 1), (9, 1)]);
}

#[test]
fn repeated_records_resume_from_verified_nested_extents_with_a_stable_path() {
    let view = Probe::new(DEFERRED_DATA);
    let mut document: Value = serde_json::from_str(DEFERRED).unwrap();
    let frame_fields = &mut document["fields"][0]["kind"]["fields"];
    let packet = frame_fields[0].take();
    frame_fields[0] = json!({
        "id":"packets","name":"Packets","at":0,
        "kind":{"type":"repeat_records","max_count":2,"item":packet}
    });
    let template = load_template_json(&document.to_string()).unwrap();
    let replay = |extents: &TemplateExtents| {
        continue_document_template(&view, &template, ParseLimits::default(), extents, None).unwrap()
    };
    let mut extents = TemplateExtents::default();
    let pending = replay(&extents);
    assert_eq!(pending.status, FieldStatus::Deferred);
    let path = "frame.packets[0].records";
    let declaration = &pending.layout_arrays[path];
    assert_eq!(declaration.read_end, Some(7));
    assert_eq!(view.take_reads(), [(7, 1)]);
    let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
    let end = index.read(&view, &request(&index, 2, 1), None).unwrap();
    assert_eq!(end.state, LayoutArrayReadState::ArrayEnd);
    assert!(extents.record(&index).unwrap());
    view.take_reads();
    let complete = replay(&extents);
    assert_eq!(complete.status, FieldStatus::Complete);
    assert_eq!(complete.layout_arrays[path], *declaration);
    let repeat = &complete.fields[0].children[0];
    assert_eq!((repeat.children.len(), repeat.size), (1, 7));
    assert_eq!(repeat.children[0].children[1].offset, 6);
    assert_eq!(view.take_reads(), [(6, 1), (7, 1)]);
}

#[test]
fn deferred_boundary_releases_trailer_only_after_verified_end_without_record_replay() {
    let view = Probe::new(DEFERRED_DATA);
    let template = load_template_json(DEFERRED).unwrap();
    let mut extents = TemplateExtents::default();
    let replay = |extents: &TemplateExtents| {
        continue_document_template(&view, &template, ParseLimits::default(), extents, None).unwrap()
    };
    let pending = replay(&extents);
    assert_eq!(pending.status, FieldStatus::Deferred);
    assert_eq!(pending.fields[0].status, FieldStatus::Complete); // Fixed frame size is known.
    assert_eq!(pending.fields[0].children[0].children.len(), 1);
    assert_eq!(pending.fields[1].value, "90");
    assert_eq!(view.take_reads(), [(7, 1)]);
    let declaration = &pending.layout_arrays[PATH];
    assert_eq!(declaration.read_end, Some(7));
    assert_eq!(declaration.definition.byte_len, None);
    let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
    let mut req = request(&index, 2, 1);
    req.budget.records = 1;
    let first = index.read(&view, &req, None).unwrap();
    assert_eq!(first.state, LayoutArrayReadState::Seeking);
    assert_eq!((first.position.index, first.position.offset), (1, 2));
    assert_eq!(view.take_reads(), [(0, 1), (1, 1)]);
    assert!(!extents.record(&index).unwrap());
    assert_eq!(replay(&extents), pending);
    assert_eq!(view.take_reads(), [(7, 1)]);
    let end = index.read(&view, &req, None).unwrap();
    assert_eq!(end.state, LayoutArrayReadState::ArrayEnd);
    assert!(end.items.is_empty());
    assert_eq!(view.take_reads(), [(2, 3), (5, 1)]);
    assert!(extents.record(&index).unwrap());
    assert!(!extents.record(&index).unwrap());
    let resolved = replay(&extents);
    assert_eq!(resolved.status, FieldStatus::Complete);
    assert_eq!(resolved.layout_arrays[PATH], *declaration);
    let fields = &resolved.fields[0].children[0].children;
    assert_eq!(
        (fields[0].size, fields[1].offset, fields[1].value.as_str()),
        (6, 6, "33")
    );
    assert_eq!(view.take_reads(), [(6, 1), (7, 1)]);
    let cancel = std::sync::atomic::AtomicBool::new(true);
    assert!(matches!(
        continue_document_template(
            &view,
            &template,
            ParseLimits::default(),
            &extents,
            Some(&cancel)
        ),
        Err(TemplateError::Cancelled)
    ));
    assert!(view.take_reads().is_empty());
}

#[test]
fn deferred_proof_is_not_reused_for_different_code_or_a_different_source() {
    let view = Probe::new(DEFERRED_DATA);
    let template = load_template_json(DEFERRED).unwrap();
    let pending = parse_document_with_template(&view, &template, ParseLimits::default());
    let declaration = &pending.layout_arrays[PATH];
    let mut extents = TemplateExtents::default();
    let mut standalone = LayoutArrayView::open(&view, &declaration.definition).unwrap();
    let req = request(&standalone, 2, 1);
    standalone.read(&view, &req, None).unwrap();
    assert!(!extents.record(&standalone).unwrap());
    let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
    let req = request(&index, 2, 1);
    index.read(&view, &req, None).unwrap();
    assert!(extents.record(&index).unwrap());

    let different_view = Probe::new(DEFERRED_DATA);
    assert!(matches!(
        continue_document_template(
            &different_view,
            &template,
            ParseLimits::default(),
            &extents,
            None
        ),
        Err(TemplateError::StaleDocument)
    ));
    assert!(different_view.take_reads().is_empty());
    let mut changed = serde_json::from_str::<Value>(DEFERRED).unwrap();
    changed["fields"][0]["kind"]["fields"][0]["kind"]["fields"][0]["kind"]["program"]["source"] = json!(
        "layout Row width\nfield byte u8\nendlayout\nfunction Next state item index\nreturn $state\nendfunction"
    );
    let changed = load_template_json(&changed.to_string()).unwrap();
    let result =
        continue_document_template(&view, &changed, ParseLimits::default(), &extents, None)
            .unwrap();
    assert_eq!(result.status, FieldStatus::Deferred);
    assert_eq!(result.fields[0].children[0].children.len(), 1);
}

#[test]
fn deferred_reads_and_released_suffix_stay_inside_the_container() {
    for limit in [5, 6] {
        let mut value = serde_json::from_str::<Value>(DEFERRED).unwrap();
        value["fields"][0]["kind"]["size"] = json!(limit);
        let template = load_template_json(&value.to_string()).unwrap();
        let view = Probe::new(DEFERRED_DATA);
        let pending = parse_document_with_template(&view, &template, ParseLimits::default());
        let mut index =
            LayoutArrayView::open_declaration(&view, &pending.layout_arrays[PATH]).unwrap();
        let req = request(&index, 2, 1);
        view.take_reads();
        let read = index.read(&view, &req, None);
        let mut extents = TemplateExtents::default();
        if limit == 5 {
            assert!(matches!(read, Err(LayoutArrayError::Item { index: 1, .. })));
            assert!(!extents.record(&index).unwrap());
            assert_eq!(view.take_reads(), [(0, 1), (1, 1), (2, 3)]);
        } else {
            read.unwrap();
            assert!(extents.record(&index).unwrap());
            assert_eq!(view.take_reads(), [(0, 1), (1, 1), (2, 3), (5, 1)]);
            let result = continue_document_template(
                &view,
                &template,
                ParseLimits::default(),
                &extents,
                None,
            )
            .unwrap();
            assert_eq!(result.status, FieldStatus::Truncated);
            assert_eq!(
                result.fields[0].children[0].children[1].status,
                FieldStatus::Truncated
            );
            assert_eq!(view.take_reads(), [(7, 1)]); // Never read the trailer outside the frame.
        }
    }
}

#[test]
fn packed_repeat_releases_one_array_at_a_time_instead_of_guessing_item_origins() {
    let item = json!({"id":"item","name":"Item","at":0,"kind":{
        "type":"layout_array","count":1,"program":{"source":"layout Row\nfield byte u8\nendlayout","layout":"Row"}
    }});
    let template = load_template_json(&json!({"schema_version":1,"id":"packed-deferred","name":"Packed deferred","fields":[
        {"id":"packet","name":"Packet","at":0,"kind":{"type":"sequence","fields":[
            {"id":"blocks","name":"Blocks","at":0,"kind":{"type":"counted_repeat","max_count":2,"count_dtype":"u8","item":item}},
            {"id":"trailer","name":"Trailer","at":0,"kind":{"type":"scalar","dtype":"u8"}}
        ]}}
    ]}).to_string()).unwrap();
    let view = Probe::new(b"\x02AB!");
    let mut extents = TemplateExtents::default();
    let replay = |extents: &TemplateExtents| {
        continue_document_template(&view, &template, ParseLimits::default(), extents, None).unwrap()
    };
    let mut analysis = replay(&extents);
    assert_eq!(view.take_reads(), [(0, 1)]);
    for n in 0..2 {
        let key = format!("packet.blocks[{n}]");
        assert_eq!(analysis.layout_arrays.len(), n + 1);
        assert_eq!(analysis.fields[0].children.len(), 1);
        let declaration = &analysis.layout_arrays[&key];
        assert_eq!(declaration.definition.offset, n as u64 + 1);
        let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
        let req = request(&index, 1, 1);
        index.read(&view, &req, None).unwrap();
        assert_eq!(view.take_reads(), [(n as u64 + 1, 1)]);
        assert!(extents.record(&index).unwrap());
        analysis = replay(&extents);
        if n == 0 {
            assert_eq!(view.take_reads(), [(0, 1)]);
        }
    }
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[1].offset, 3);
    assert_eq!(view.take_reads(), [(0, 1), (3, 1)]);
}

#[test]
fn fixed_stride_sets_independent_read_fences_but_not_the_last_item_end() {
    let mut template = json!({"schema_version":1,"id":"stride-deferred","name":"Stride deferred","fields":[
        {"id":"packet","name":"Packet","at":0,"kind":{"type":"sequence","fields":[
            {"id":"blocks","name":"Blocks","at":0,"kind":{"type":"repeat","count":2,"stride":3,"item":{
                "id":"item","name":"Item","at":1,"kind":{"type":"layout_array","count":1,
                    "program":{"source":"layout Row\nfield byte u8\nendlayout","layout":"Row"}}
            }}},
            {"id":"trailer","name":"Trailer","at":0,"kind":{"type":"scalar","dtype":"u8"}}
        ]}}
    ]});
    let compiled = load_template_json(&template.to_string()).unwrap();
    template["fields"][0]["kind"]["fields"][0]["kind"]
        .as_object_mut()
        .unwrap()
        .remove("stride");
    assert!(
        load_template_json(&template.to_string())
            .unwrap_err()
            .to_string()
            .contains("explicit stride")
    );
    let view = Probe::new(b".A..B!Z");
    let mut extents = TemplateExtents::default();
    let replay = |extents: &TemplateExtents| {
        continue_document_template(&view, &compiled, ParseLimits::default(), extents, None).unwrap()
    };
    let mut analysis = replay(&extents);
    assert_eq!(analysis.layout_arrays.len(), 2);
    for (n, origin, bound) in [(1, 4, 6), (0, 1, 3)] {
        assert_eq!(analysis.status, FieldStatus::Deferred);
        assert_eq!(analysis.fields[0].children.len(), 1);
        assert!(view.take_reads().is_empty());
        let declaration = &analysis.layout_arrays[&format!("packet.blocks[{n}]")];
        assert_eq!(
            (declaration.definition.offset, declaration.read_end),
            (origin, Some(bound))
        );
        let mut index = LayoutArrayView::open_declaration(&view, declaration).unwrap();
        let req = request(&index, 1, 1);
        index.read(&view, &req, None).unwrap();
        assert_eq!(view.take_reads(), [(origin, 1)]);
        assert!(extents.record(&index).unwrap());
        analysis = replay(&extents);
    }
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[1].offset, 5);
    assert_eq!(view.take_reads(), [(5, 1)]);
}

#[test]
fn nested_sequence_places_trailer_without_reading_the_payload_or_padding() {
    let view = Probe::new(DATA);
    let analysis = parse(&view, nested());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(view.take_reads(), [(0, 1), (8, 1), (9, 1)]);
    let packet = &analysis.fields[0].children[0];
    assert_eq!(packet.size, 9);
    assert_eq!((packet.children[0].offset, packet.children[0].size), (1, 7));
    assert!(packet.children[0].children.is_empty());
    assert_eq!(
        (packet.children[1].offset, packet.children[1].value.as_str()),
        (8, "33")
    );
    assert_eq!(analysis.fields[0].children[1].offset, 9);
    let declaration = &analysis.layout_arrays[PATH];
    assert_eq!(declaration.definition.byte_len, Some(7));
    assert_eq!(
        declaration.definition,
        load_layout_array_definition_json(include_str!(
            "../../../examples/layout-array/nested/definition.json"
        ))
        .unwrap()
    );
    let mut index = LayoutArrayView::open(&view, &declaration.definition).unwrap();
    assert!(view.take_reads().is_empty());
    assert_eq!(index.descriptor().byte_len, Some(7));
    let req = request(&index, 1, 1);
    let page = index.read(&view, &req, None).unwrap();
    assert_eq!(page.state, LayoutArrayReadState::ArrayEnd);
    assert_eq!((page.items[0].offset, page.items[0].size), (3, 4));
    assert_eq!(page.items[0].field.children[0].value, "BCD");
    assert_eq!(index.indexed_byte_len(), Some(6));
    assert_eq!(view.take_reads(), [(1, 1), (2, 1), (3, 3), (6, 1)]);
}

#[test]
fn overflowing_or_short_storage_is_rejected_before_payload_access() {
    let view = Probe::new(b"A3BCD0!");
    let mut def = load_layout_array_definition_json(include_str!(
        "../../../examples/layout-array/carry/definition.json"
    ))
    .unwrap();
    def.count = 2;
    def.byte_len = Some(3);
    let mut index = LayoutArrayView::open(&view, &def).unwrap();
    let req = request(&index, 1, 1);
    assert!(matches!(
        index.read(&view, &req, None),
        Err(LayoutArrayError::Item { index: 1, .. })
    ));
    assert_eq!(view.take_reads(), [(0, 1), (1, 1)]);
    assert_eq!(index.checkpoint_count(), 1);
    def.offset = 1;
    def.byte_len = Some(u64::MAX);
    assert!(LayoutArrayView::open(&view, &def).is_err());
    def.byte_len = Some(view.len());
    assert!(LayoutArrayView::open(&view, &def).is_err());
    assert!(view.take_reads().is_empty());
}

#[test]
fn absolute_record_probes_and_cursor_moves_cannot_cross_storage_end() {
    let view = Probe::new(b"ABCD");
    for command in ["let x read_u8_at 2", "seek 3", "skip 3", "align 4"] {
        let def = load_layout_array_definition_json(
            &json!({
                "source":format!("layout Row\nfield x u8\n{command}\nendlayout"),
                "layout":"Row","offset":0,"count":1,"byte_len":2,
            })
            .to_string(),
        )
        .unwrap();
        let mut index = LayoutArrayView::open(&view, &def).unwrap();
        let req = request(&index, 0, 1);
        assert!(
            matches!(
                index.read(&view, &req, None),
                Err(LayoutArrayError::Item { index: 0, .. })
            ),
            "{command}"
        );
        assert_eq!(view.take_reads(), [(0, 1)]);
    }
}

#[test]
fn explicit_ancestor_window_cannot_be_escaped_by_nested_pointers() {
    let view = Probe::new(&[3, 0, 0, 0, 0, 0, 0, 0]);
    let mut template = plain();
    let mut rows = template["fields"][0].clone();
    rows["kind"]["span"] = json!(2);
    let mut external = rows.clone();
    external["id"] = json!("external");
    external["at"] = json!(6);
    template["fields"] = json!([
        {"id":"outer","name":"Outer","at":0,"kind":{"type":"struct","size":4,"fields":[
            {"id":"inner","name":"Inner","at":0,"at_from":{"at":0,"dtype":"u8","base":"document"},
             "kind":{"type":"struct","size":4,"fields":[rows]}}
        ]}},
        external
    ]);
    let analysis = parse(&view, template);
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert_eq!(analysis.layout_arrays.len(), 1);
    assert_eq!(analysis.layout_arrays["external"].definition.offset, 6);
    assert_eq!(view.take_reads(), [(0, 1)]);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|d| d.path == "outer.inner.records")
    );
}

#[test]
fn invalid_runtime_span_does_not_publish_a_trailer_at_a_guessed_offset() {
    let view = Probe::new(b"9A3BCD0.!Z");
    let analysis = parse(&view, nested());
    let packet = &analysis.fields[0].children[0];
    assert_eq!(packet.children.len(), 1);
    assert_eq!(packet.children[0].status, FieldStatus::Invalid);
    assert!(analysis.layout_arrays.is_empty());
    assert_eq!(view.take_reads(), [(0, 1), (9, 1)]);
}

#[test]
fn fixed_span_arrays_inside_repeats_and_switches_keep_distinct_paths() {
    let view = Probe::new(b"\x01ABCD");
    let mut template = plain();
    let mut item = template["fields"][0].clone();
    item["kind"]["span"] = json!(2);
    template["fields"] = json!([{"id":"choice","name":"Choice","at":0,"kind":{
        "type":"switch","size":5,"selector":{"at":0,"dtype":"u8"},"cases":[{"value":1,"fields":[
            {"id":"blocks","name":"Blocks","at":1,"kind":{"type":"repeat","count":2,"item":item}}
        ]}]
    }}]);
    let analysis = parse(&view, template);
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(
        analysis
            .layout_arrays
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["choice.blocks[0]", "choice.blocks[1]"]
    );
    assert_eq!(
        analysis.layout_arrays["choice.blocks[1]"].definition.offset,
        3
    );
    assert_eq!(
        analysis.layout_arrays["choice.blocks[1]"]
            .definition
            .byte_len,
        Some(2)
    );
    assert_eq!(view.take_reads(), [(0, 1)]);
}

#[test]
fn span_sources_require_a_checked_maximum_and_compile_with_known_container_sizes() {
    let mut template = nested();
    let field = &mut template["fields"][0]["kind"]["fields"][0]["kind"]["fields"][0]["kind"];
    field.as_object_mut().unwrap().remove("span");
    assert!(load_template_json(&template.to_string()).is_err());
    let mut template = nested();
    template["fields"][0]["kind"]["size"] = json!(9);
    assert!(load_template_json(&template.to_string()).is_err());
    let mut template = plain();
    template["fields"][0]["at"] = json!(1);
    template["fields"][0]["kind"]["span"] = json!(u64::MAX);
    assert!(load_template_json(&template.to_string()).is_err());
}

#[test]
fn count_and_span_reads_share_the_parser_metadata_budget() {
    let mut template = nested();
    template["fields"][0]["kind"]["fields"][0]["kind"]["fields"][0]["kind"]["count_from"] =
        json!({"at":0,"dtype":"u8","expr":"$raw - 53"});
    let view = Probe::new(DATA);
    let analysis = parse_document_with_template_request(
        &view,
        &TemplateParseRequest {
            template: serde_json::from_value(template).unwrap(),
            limits: ParseLimits {
                max_total_read: 1,
                ..Default::default()
            },
        },
    )
    .unwrap();
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(analysis.layout_arrays.is_empty());
    assert_eq!(view.take_reads(), [(0, 1)]);
}

#[test]
fn repeated_program_metadata_is_bounded_even_without_transport_limits() {
    let view = Probe::new(&[0; 500]);
    let mut template = plain();
    let mut item = template["fields"][0].clone();
    item["kind"]["span"] = json!(1);
    item["kind"]["program"]["source"] = json!(format!(
        "#{}\nlayout Entry index version\nendlayout",
        "x".repeat(50_000)
    ));
    template["fields"] = json!([{"id":"blocks","name":"Blocks","at":0,"kind":{
        "type":"repeat","count":500,"item":item
    }}]);
    let compiled = load_template_json(&template.to_string()).unwrap();
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert!(!analysis.layout_arrays.is_empty());
    assert!(analysis.layout_arrays.len() < 400);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|d| d.message.contains("metadata bytes"))
    );
    let wire = TemplateParseRequest {
        template: serde_json::from_value(template).unwrap(),
        limits: Default::default(),
    };
    assert!(matches!(
        parse_document_with_template_request(&view, &wire),
        Err(TemplateError::ResultLimit { .. })
    ));
    assert!(view.take_reads().is_empty());
}
