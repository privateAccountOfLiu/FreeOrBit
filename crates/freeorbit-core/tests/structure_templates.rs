use std::sync::atomic::{AtomicUsize, Ordering};
use std::{collections::BTreeMap, path::Path, sync::Arc};

use freeorbit_core::{
    BitSliceRange, BitSliceValueError, ByteSource, ByteView, BytesDisplay, ComparisonOp, Document,
    DocumentError, FieldStatus, MAX_TEMPLATE_JSON_BYTES, MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES,
    MemorySource, ParseLimits, RepeatCountSource, ScalarType, SourceCapabilities, SourceError,
    SourceId, StructureAnalysis, TEMPLATE_VALUE_PREVIEW_BYTES, TemplateBitSlice, TemplateCondition,
    TemplateDocument, TemplateField, TemplateFieldKind, TemplateMatcher, TemplateOffsetBase,
    TemplateOffsetSource, TemplateParseRequest, TemplateSwitchCase, compile_template,
    deepest_field_at, encode_bit_slice_value, encode_bytes_value, encode_scalar_value,
    load_template_json, load_template_parse_request_json, match_template,
    parse_document_with_template, parse_document_with_template_request,
};

fn document(data: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(data)))
}

struct CStringHoleSource {
    id: SourceId,
    data: Vec<u8>,
    hole: usize,
    masked: bool,
}

struct CountedTemplateSource {
    id: SourceId,
    data: Vec<u8>,
    reads: Arc<AtomicUsize>,
}

impl ByteSource for CountedTemplateSource {
    fn id(&self) -> SourceId {
        self.id
    }
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            writable: false,
            resizable: false,
            refreshable: false,
        }
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        let start = usize::try_from(offset).map_err(|_| SourceError::OutOfBounds)?;
        if start > self.data.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min(self.data.len() - start);
        output[..count].copy_from_slice(&self.data[start..start + count]);
        self.reads.fetch_add(count, Ordering::Relaxed);
        Ok(count)
    }
}

impl ByteSource for CStringHoleSource {
    fn id(&self) -> SourceId {
        self.id
    }
    fn len(&self) -> u64 {
        self.data.len() as u64
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            writable: false,
            resizable: false,
            refreshable: false,
        }
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        let start = usize::try_from(offset).map_err(|_| SourceError::OutOfBounds)?;
        if start > self.data.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min(self.data.len() - start);
        if (start..start + count).contains(&self.hole) {
            return Err(SourceError::Unreadable);
        }
        output[..count].copy_from_slice(&self.data[start..start + count]);
        Ok(count)
    }
    fn read_at_masked(
        &self,
        offset: u64,
        output: &mut [u8],
        available: &mut [bool],
    ) -> Result<usize, SourceError> {
        if !self.masked {
            let count = self.read_at(offset, output)?;
            available[..count].fill(true);
            return Ok(count);
        }
        let start = usize::try_from(offset).map_err(|_| SourceError::OutOfBounds)?;
        if start > self.data.len() || output.len() != available.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min(self.data.len() - start);
        output[..count].copy_from_slice(&self.data[start..start + count]);
        available[..count].fill(true);
        if (start..start + count).contains(&self.hole) {
            available[self.hole - start] = false;
        }
        Ok(count)
    }
}

fn scalar(id: &str, at: u64, dtype: ScalarType) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: id.into(),
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Scalar { dtype },
    }
}

fn cstring(id: &str, max_bytes: u64, display: BytesDisplay) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: id.into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::CString { max_bytes, display },
    }
}

fn assert_bytes(id: &str, hex: &str) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: id.into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::AssertBytes { hex: hex.into() },
    }
}

fn assert_scalar(
    id: &str,
    dtype: ScalarType,
    equals: u64,
    op: ComparisonOp,
    mask: Option<u64>,
) -> TemplateField {
    TemplateField {
        kind: TemplateFieldKind::AssertScalar {
            dtype,
            equals,
            op,
            mask,
        },
        ..scalar(id, 0, dtype)
    }
}

fn template(fields: Vec<TemplateField>) -> TemplateDocument {
    TemplateDocument {
        schema_version: 1,
        id: "test.template".into(),
        name: "Test".into(),
        matchers: Vec::new(),
        definitions: Default::default(),
        types: Default::default(),
        fields,
    }
}

#[test]
fn named_layouts_expand_for_repeated_records_without_rewriting_the_source_template() {
    let json = include_str!("../../../templates/reusable-record.json");
    let compiled = load_template_json(json).unwrap();
    assert!(matches!(
        compiled.document().fields[0].kind,
        TemplateFieldKind::Repeat { .. }
    ));
    assert!(json.contains("\"type\": \"use\""));

    let bytes = vec![1, 0x34, 0x12, 2, 0x78, 0x56, 3, 0xBC, 0x9A];
    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children.len(), 3);
    assert_eq!(analysis.fields[0].children[1].path, "records[1]");
    assert_eq!(
        analysis.fields[0].children[1].children[1].path,
        "records[1].value"
    );
    assert_eq!(analysis.fields[0].children[1].children[1].value, "22136");

    let request = TemplateParseRequest {
        template: compiled.document().clone(),
        limits: ParseLimits::default(),
    };
    let via_request = parse_document_with_template_request(&document(bytes), &request).unwrap();
    assert_eq!(via_request.fields, analysis.fields);
}

#[test]
fn named_sequence_layouts_follow_actual_variable_length_items() {
    let json = include_str!("../../../templates/reusable-sequence.json");
    let compiled = load_template_json(json).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![2, b'A', 0, 0x34, 0x12, b'B', b'C', 0, 0x78, 0x56]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].size, 10);
    let item = &analysis.fields[0].children[0];
    assert_eq!(item.r#type, "sequence");
    assert_eq!(item.size, 4);
    assert_eq!(item.children[0].value, "A");
    assert_eq!(item.children[1].offset, 3);
    assert_eq!(item.children[1].value, "4660");
    let second = &analysis.fields[0].children[1];
    assert_eq!(second.offset, 5);
    assert_eq!(second.size, 5);
    assert_eq!(second.children[0].value, "BC");
    assert_eq!(second.children[1].offset, 8);
    assert_eq!(second.children[1].value, "22136");
    assert!(
        serde_json::to_string(compiled.document())
            .unwrap()
            .contains("\"layout\":\"sequence\"")
    );

    let mut invalid: serde_json::Value = serde_json::from_str(json).unwrap();
    invalid["fields"][0]["kind"]["item"]["kind"]["size"] = serde_json::json!(8);
    assert!(
        load_template_json(&invalid.to_string())
            .unwrap_err()
            .to_string()
            .contains("cannot set size")
    );
}

#[test]
fn named_layouts_reject_unknown_cyclic_and_unbounded_references() {
    let missing = r#"{"schema_version":1,"id":"test.missing","name":"Missing","fields":[{"id":"x","name":"X","at":0,"kind":{"type":"use","definition":"absent"}}]}"#;
    assert!(
        load_template_json(missing)
            .unwrap_err()
            .to_string()
            .contains("unknown definition")
    );

    let cycle = r#"{"schema_version":1,"id":"test.cycle","name":"Cycle","definitions":{"a":[{"id":"b","name":"B","at":0,"kind":{"type":"use","definition":"b"}}],"b":[{"id":"a","name":"A","at":0,"kind":{"type":"use","definition":"a"}}]},"fields":[]}"#;
    assert!(
        load_template_json(cycle)
            .unwrap_err()
            .to_string()
            .contains("circular definition")
    );

    let mut definitions = BTreeMap::new();
    definitions.insert(
        "level0".to_owned(),
        vec![scalar("value", 0, ScalarType::U8)],
    );
    for level in 1..16 {
        let previous = format!("level{}", level - 1);
        definitions.insert(
            format!("level{level}"),
            ["left", "right"]
                .map(|id| TemplateField {
                    kind: TemplateFieldKind::Use {
                        definition: previous.clone(),
                        layout: Default::default(),
                        size: None,
                    },
                    ..scalar(id, 0, ScalarType::U8)
                })
                .to_vec(),
        );
    }
    let mut large = template(vec![TemplateField {
        kind: TemplateFieldKind::Use {
            definition: "level15".into(),
            layout: Default::default(),
            size: None,
        },
        ..scalar("root", 0, ScalarType::U8)
    }]);
    large.definitions = definitions;
    assert!(
        compile_template(large)
            .unwrap_err()
            .to_string()
            .contains("max_nodes")
    );
}

#[test]
fn named_layout_expansion_has_a_retained_size_limit() {
    let mut layout = template(
        (0..5_000)
            .map(|index| TemplateField {
                kind: TemplateFieldKind::Use {
                    definition: "record".into(),
                    layout: Default::default(),
                    size: None,
                },
                ..scalar(&format!("item_{index}"), index as u64, ScalarType::U8)
            })
            .collect(),
    );
    layout.definitions.insert(
        "record".into(),
        vec![TemplateField {
            description: Some("D".repeat(4_096)),
            ..scalar("payload", 0, ScalarType::U8)
        }],
    );
    assert!(matches!(
        compile_template(layout),
        Err(freeorbit_core::TemplateError::ExpansionLimit { .. })
    ));
}

#[test]
fn template_view_api_accepts_snapshots_and_keeps_their_original_revision() {
    let compiled = compile_template(template(vec![scalar("value", 0, ScalarType::U16le)])).unwrap();
    let mut data = document(vec![1, 2]);
    let snapshot = data.snapshot();
    let original = parse_document_with_template(&data, &compiled, ParseLimits::default());
    assert_eq!(
        parse_document_with_template(&snapshot, &compiled, ParseLimits::default()),
        original
    );
    data.overwrite(0, &[3]).unwrap();
    assert_ne!(
        parse_document_with_template(&data, &compiled, ParseLimits::default()),
        original
    );
    assert_eq!(
        parse_document_with_template(&snapshot, &compiled, ParseLimits::default()),
        original
    );
    let request = TemplateParseRequest {
        template: template(vec![scalar("value", 0, ScalarType::U16le)]),
        limits: ParseLimits::default(),
    };
    assert_eq!(
        parse_document_with_template_request(&snapshot, &request).unwrap(),
        original
    );
}

#[test]
fn template_view_api_reports_partial_reads_without_zero_padding() {
    struct PartialView(SourceId);
    impl ByteView for PartialView {
        fn len(&self) -> u64 {
            8
        }
        fn revision(&self) -> u64 {
            0
        }
        fn source_id(&self) -> SourceId {
            self.0
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
            if output.is_empty() {
                return Ok(0);
            }
            output[0] = 0xAB;
            Ok(1)
        }
    }
    let compiled = compile_template(template(vec![scalar("value", 0, ScalarType::U16le)])).unwrap();
    let analysis = parse_document_with_template(
        &PartialView(SourceId::new()),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.status, FieldStatus::Truncated);
    assert!(analysis.fields[0].value.is_empty());
    assert!(
        analysis.diagnostics[0]
            .message
            .contains("truncated or unreadable")
    );
}

#[test]
fn asserted_bytes_validate_nested_sequence_markers_and_stop_on_mismatch() {
    let sequence = TemplateField {
        kind: TemplateFieldKind::Sequence {
            fields: vec![
                assert_bytes("marker", "ABCD"),
                scalar("value", 0, ScalarType::U8),
            ],
        },
        ..scalar("record", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![sequence])).unwrap();
    assert_eq!(compiled.span(), 3);

    let valid = parse_document_with_template(
        &document(vec![0xAB, 0xCD, 0x2A]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(valid.status, FieldStatus::Complete);
    assert_eq!(valid.fields[0].children[0].value, "matched 2 bytes");
    assert_eq!(valid.fields[0].children[1].offset, 2);
    assert_eq!(valid.fields[0].children[1].value, "42");

    let mismatch = parse_document_with_template(
        &document(vec![0xAB, 0xEE, 0x2A]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(mismatch.status, FieldStatus::Invalid);
    assert_eq!(mismatch.fields[0].children.len(), 1);
    assert_eq!(mismatch.fields[0].children[0].value, "mismatch at +1");
    assert!(
        mismatch
            .diagnostics
            .iter()
            .any(|d| d.offset == 1 && d.message.contains("expected CD, found EE"))
    );

    let short =
        parse_document_with_template(&document(vec![0xAB]), &compiled, ParseLimits::default());
    assert_eq!(short.status, FieldStatus::Truncated);
    assert_eq!(short.fields[0].children.len(), 1);
}

#[test]
fn asserted_bytes_validate_json_definition_and_runtime_read_limit() {
    let json = r#"{"schema_version":1,"id":"test.asserted","name":"Asserted","fields":[{"id":"signature","name":"Signature","at":0,"kind":{"type":"assert_bytes","hex":"ABCD"}}]}"#;
    assert_eq!(load_template_json(json).unwrap().span(), 2);
    for invalid in ["", "A", "GG", "A B"] {
        assert!(
            compile_template(template(vec![assert_bytes("marker", invalid)])).is_err(),
            "{invalid}"
        );
    }
    let compiled = compile_template(template(vec![assert_bytes("marker", "ABCD")])).unwrap();
    let limits = ParseLimits {
        max_field_bytes: 1,
        ..ParseLimits::default()
    };
    let limited = parse_document_with_template(&document(vec![0xAB, 0xCD]), &compiled, limits);
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|d| d.message.contains("max_field_bytes"))
    );
    let total_limit = ParseLimits {
        max_total_read: 1,
        ..ParseLimits::default()
    };
    let limited = parse_document_with_template(&document(vec![0xAB, 0xCD]), &compiled, total_limit);
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|d| d.message.contains("max_total_read"))
    );

    let request = TemplateParseRequest {
        template: template(vec![assert_bytes("marker", "ABCD")]),
        limits: ParseLimits::default(),
    };
    assert_eq!(
        parse_document_with_template_request(&document(vec![0xAB, 0xCD]), &request)
            .unwrap()
            .status,
        FieldStatus::Complete
    );
}

#[test]
fn asserted_scalars_check_version_ranges_and_stop_a_sequence_on_failure() {
    let record = TemplateField {
        kind: TemplateFieldKind::Sequence {
            fields: vec![
                assert_scalar("version", ScalarType::U16le, 3, ComparisonOp::Ge, None),
                scalar("payload", 0, ScalarType::U8),
            ],
        },
        ..scalar("record", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![record])).unwrap();
    assert_eq!(compiled.span(), 3);

    let valid = parse_document_with_template(
        &document(vec![3, 0, 0x2A]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(valid.status, FieldStatus::Complete);
    assert_eq!(valid.fields[0].children[0].value, "3");
    assert_eq!(valid.fields[0].children[1].offset, 2);

    let mismatch = parse_document_with_template(
        &document(vec![2, 0, 0x2A]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(mismatch.status, FieldStatus::Invalid);
    assert_eq!(mismatch.fields[0].children.len(), 1);
    assert!(mismatch.diagnostics.iter().any(|diagnostic| {
        diagnostic.offset == 0 && diagnostic.message.contains("assert_scalar mismatch")
    }));

    let short = parse_document_with_template(&document(vec![3]), &compiled, ParseLimits::default());
    assert_eq!(short.status, FieldStatus::Truncated);
    assert_eq!(short.fields[0].children.len(), 1);
}

#[test]
fn asserted_scalar_masks_validate_and_charge_the_read_budget() {
    let field = assert_scalar("flags", ScalarType::U8, 0x20, ComparisonOp::Eq, Some(0xF0));
    let json = serde_json::to_string(&template(vec![field.clone()])).unwrap();
    assert!(json.contains("\"type\":\"assert_scalar\""));
    assert_eq!(load_template_json(&json).unwrap().span(), 1);
    let request = TemplateParseRequest {
        template: template(vec![field.clone()]),
        limits: ParseLimits::default(),
    };
    let result = parse_document_with_template_request(&document(vec![0x2F]), &request).unwrap();
    assert_eq!(result.status, FieldStatus::Complete);
    assert_eq!(result.fields[0].value, "47");
    assert!(result.fields[0].dtype.is_none());

    let limited = parse_document_with_template(
        &document(vec![0x2F]),
        &compile_template(request.template).unwrap(),
        ParseLimits {
            max_total_read: 0,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.status, FieldStatus::Invalid);
    for invalid in [
        assert_scalar("bad", ScalarType::I8, 1, ComparisonOp::Eq, None),
        assert_scalar("bad", ScalarType::U8, 256, ComparisonOp::Eq, None),
        assert_scalar("bad", ScalarType::U8, 0, ComparisonOp::Eq, Some(0)),
        assert_scalar("bad", ScalarType::U8, 1, ComparisonOp::Eq, Some(0xF0)),
    ] {
        assert!(compile_template(template(vec![invalid])).is_err());
    }
}

#[test]
fn json_is_strict_and_validates_schema_and_ids() {
    let valid = r#"{"schema_version":1,"id":"test.valid","name":"Valid","matchers":[],"fields":[{"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u16le"}}]}"#;
    assert_eq!(load_template_json(valid).unwrap().span(), 2);
    assert!(
        load_template_json(&valid.replace("\"name\":\"Valid\"", "\"name\":\"Valid\",\"extra\":1"))
            .is_err()
    );
    assert!(
        load_template_json(&valid.replace("\"schema_version\":1", "\"schema_version\":2")).is_err()
    );

    let duplicate = template(vec![
        scalar("same", 0, ScalarType::U8),
        scalar("same", 1, ScalarType::U8),
    ]);
    assert!(compile_template(duplicate).is_err());
    assert!(compile_template(template(vec![scalar("bad id", 0, ScalarType::U8)])).is_err());
}

#[test]
fn template_entry_points_bound_definition_size_before_integration_clones() {
    let json = r#"{"schema_version":1,"id":"small","name":"Small","fields":[{"id":"x","name":"X","at":0,"kind":{"type":"scalar","dtype":"u8"}}]}"#;
    let within_limit = format!("{json}{}", " ".repeat(MAX_TEMPLATE_JSON_BYTES - json.len()));
    assert!(load_template_json(&within_limit).is_ok());
    assert!(matches!(
        load_template_json(&(within_limit + " ")),
        Err(freeorbit_core::TemplateError::DefinitionLimit { .. })
    ));

    let large = template(
        (0..6_000)
            .map(|index| TemplateField {
                name: "N".repeat(200),
                ..scalar(&format!("x{index}"), index, ScalarType::U8)
            })
            .collect(),
    );
    assert!(matches!(
        compile_template(large.clone()),
        Err(freeorbit_core::TemplateError::DefinitionLimit { .. })
    ));
    let request = TemplateParseRequest {
        template: large,
        limits: ParseLimits::default(),
    };
    assert!(matches!(
        parse_document_with_template_request(&document(vec![0]), &request),
        Err(freeorbit_core::TemplateError::DefinitionLimit { .. })
    ));

    let mut encoded = serde_json::to_value(TemplateParseRequest {
        template: template(vec![scalar("x", 0, ScalarType::U8)]),
        limits: ParseLimits::default(),
    })
    .unwrap();
    encoded["unexpected_permission"] = serde_json::json!(true);
    assert!(serde_json::from_value::<TemplateParseRequest>(encoded.clone()).is_err());
    encoded
        .as_object_mut()
        .unwrap()
        .remove("unexpected_permission");
    encoded["limits"]["unexpected_limit"] = serde_json::json!(1);
    assert!(serde_json::from_value::<TemplateParseRequest>(encoded).is_err());
}

#[test]
fn template_names_and_transport_results_are_bounded() {
    let mut too_long = template(vec![scalar("x", 0, ScalarType::U8)]);
    too_long.name = "N".repeat(257);
    assert!(compile_template(too_long).is_err());
    let mut too_long = template(vec![scalar("x", 0, ScalarType::U8)]);
    too_long.fields[0].id = "x".repeat(129);
    assert!(compile_template(too_long).is_err());
    let mut too_long = template(vec![scalar("x", 0, ScalarType::U8)]);
    too_long.fields[0].name = "N".repeat(257);
    assert!(compile_template(too_long).is_err());

    let item = TemplateField {
        description: Some("D".repeat(4_096)),
        ..scalar("item", 0, ScalarType::U8)
    };
    let repeat = TemplateField {
        kind: TemplateFieldKind::Repeat {
            count: 5_000,
            item: Box::new(item),
            stride: Some(1),
            count_from: None,
        },
        ..scalar("records", 0, ScalarType::U8)
    };
    let request = TemplateParseRequest {
        template: template(vec![repeat]),
        limits: ParseLimits::default(),
    };
    let reads = Arc::new(AtomicUsize::new(0));
    let document = Document::new(Arc::new(CountedTemplateSource {
        id: SourceId::new(),
        data: vec![0; 5_000],
        reads: Arc::clone(&reads),
    }));
    assert!(matches!(
        parse_document_with_template_request(&document, &request),
        Err(freeorbit_core::TemplateError::ResultLimit { .. })
    ));
    assert!(reads.load(Ordering::Relaxed) < 5_000);
}

#[test]
fn bitfield_slices_count_toward_incremental_result_budget() {
    let slices = (0..64_u8)
        .map(|bit| TemplateBitSlice {
            id: format!("bit_{bit}"),
            name: format!("Bit {bit}"),
            lsb: bit,
            width: 1,
            description: Some("D".repeat(4_096)),
            enum_values: BTreeMap::new(),
        })
        .collect();
    let item = TemplateField {
        kind: TemplateFieldKind::Bitfield {
            dtype: ScalarType::U64le,
            slices,
        },
        ..scalar("flags", 0, ScalarType::U8)
    };
    let repeat = TemplateField {
        kind: TemplateFieldKind::Repeat {
            count: 100,
            item: Box::new(item),
            stride: Some(8),
            count_from: None,
        },
        ..scalar("records", 0, ScalarType::U8)
    };
    let reads = Arc::new(AtomicUsize::new(0));
    let document = Document::new(Arc::new(CountedTemplateSource {
        id: SourceId::new(),
        data: vec![0; 800],
        reads: Arc::clone(&reads),
    }));
    let request = TemplateParseRequest {
        template: template(vec![repeat]),
        limits: ParseLimits::default(),
    };
    assert!(matches!(
        parse_document_with_template_request(&document, &request),
        Err(freeorbit_core::TemplateError::ResultLimit { .. })
    ));
    assert!(reads.load(Ordering::Relaxed) < 800);
}

#[test]
fn programmatic_templates_reject_deep_nesting_before_serialization() {
    let mut field = scalar("leaf", 0, ScalarType::U8);
    for _ in 0..40 {
        field = TemplateField {
            kind: TemplateFieldKind::Repeat {
                count: 1,
                item: Box::new(field),
                stride: None,
                count_from: None,
            },
            ..scalar("wrapper", 0, ScalarType::U8)
        };
    }
    assert!(matches!(
        compile_template(template(vec![field])),
        Err(freeorbit_core::TemplateError::Validation(_))
    ));
}

#[test]
fn c_strings_advance_sequences_and_counted_items_by_their_actual_length() {
    let example =
        load_template_json(include_str!("../../../templates/c-string-record.json")).unwrap();
    let example_result = parse_document_with_template(
        &document(vec![b'X', 0, 0x34, 0x12]),
        &example,
        ParseLimits::default(),
    );
    assert_eq!(example_result.status, FieldStatus::Complete);
    assert_eq!(example_result.fields[0].children[1].value, "4660");

    let sequence = TemplateField {
        kind: TemplateFieldKind::Sequence {
            fields: vec![
                cstring("ascii", 8, BytesDisplay::Ascii),
                scalar("tag", 0, ScalarType::U8),
                cstring("utf8", 8, BytesDisplay::Utf8),
                scalar("tail", 0, ScalarType::U8),
            ],
        },
        ..scalar("record", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![sequence])).unwrap();
    let data = document(vec![b'A', 0, 0x77, b'h', 0xC3, 0xA9, 0, 0x99]);
    let analysis = parse_document_with_template(&data, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    let record = &analysis.fields[0];
    assert_eq!(record.size, 8);
    assert_eq!(
        record
            .children
            .iter()
            .map(|field| field.offset)
            .collect::<Vec<_>>(),
        vec![0, 2, 3, 7]
    );
    assert_eq!(
        record
            .children
            .iter()
            .map(|field| field.size)
            .collect::<Vec<_>>(),
        vec![2, 1, 4, 1]
    );
    assert_eq!(record.children[0].value, "A");
    assert_eq!(record.children[2].value, "hé");

    let repeat = TemplateField {
        kind: TemplateFieldKind::CountedRepeat {
            max_count: 3,
            count_dtype: ScalarType::U8,
            item: Box::new(cstring("item", 4, BytesDisplay::Ascii)),
        },
        ..scalar("names", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![repeat])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![2, b'A', 0, b'B', b'C', 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].size, 6);
    assert_eq!(analysis.fields[0].children[0].value, "A");
    assert_eq!(analysis.fields[0].children[1].value, "BC");
}

#[test]
fn c_strings_reject_missing_terminators_invalid_text_and_unsafe_declarations() {
    let json = r#"{"schema_version":1,"id":"test.cstring","name":"C string","fields":[{"id":"name","name":"Name","at":0,"kind":{"type":"cstring","max_bytes":2,"display":"utf8"}}]}"#;
    let compiled = load_template_json(json).unwrap();
    assert_eq!(compiled.span(), 3);
    let empty = parse_document_with_template(&document(vec![0]), &compiled, ParseLimits::default());
    assert_eq!(empty.status, FieldStatus::Complete);
    assert_eq!(empty.fields[0].size, 1);
    let exact = parse_document_with_template(
        &document(vec![b'A', b'B', 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(exact.status, FieldStatus::Complete);
    assert_eq!(exact.fields[0].size, 3);
    let missing =
        parse_document_with_template(&document(vec![b'A']), &compiled, ParseLimits::default());
    assert_eq!(missing.fields[0].status, FieldStatus::Truncated);
    let overlong = parse_document_with_template(
        &document(vec![b'A', b'B', b'C', 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(overlong.fields[0].status, FieldStatus::Invalid);
    let invalid_utf8 =
        parse_document_with_template(&document(vec![0xFF, 0]), &compiled, ParseLimits::default());
    assert_eq!(invalid_utf8.fields[0].status, FieldStatus::Invalid);
    assert_eq!(invalid_utf8.fields[0].value, "FF");
    let limited = parse_document_with_template(
        &document(vec![b'A', b'B', 0]),
        &compiled,
        ParseLimits {
            max_total_read: 2,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.fields[0].status, FieldStatus::Invalid);
    let long_template =
        compile_template(template(vec![cstring("long", 600, BytesDisplay::Ascii)])).unwrap();
    let mut long_data = vec![b'Z'; 300];
    long_data.push(0);
    let long =
        parse_document_with_template(&document(long_data), &long_template, ParseLimits::default());
    assert_eq!(long.status, FieldStatus::Complete);
    assert_eq!(long.fields[0].size, 301);
    assert!(
        load_template_json(&json.replace("\"display\":\"utf8\"", "\"display\":\"hex\"")).is_err()
    );
    assert!(
        load_template_json(&json.replace("\"max_bytes\":2", "\"max_bytes\":18446744073709551615"))
            .is_err()
    );
    assert!(
        load_template_json(
            &json.replace("\"display\":\"utf8\"", "\"display\":\"utf8\",\"extra\":1")
        )
        .is_err()
    );
}

#[test]
fn utf16le_c_strings_use_code_unit_terminators_and_advance_sequences() {
    let sequence = TemplateField {
        kind: TemplateFieldKind::Sequence {
            fields: vec![
                cstring("name", 8, BytesDisplay::Utf16le),
                scalar("tag", 0, ScalarType::U8),
            ],
        },
        ..scalar("record", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![sequence])).unwrap();
    assert_eq!(compiled.span(), 11);
    // U+0100 begins with a zero byte, which must not end a UTF-16LE string.
    let analysis = parse_document_with_template(
        &document(vec![0x00, 0x01, 0x00, 0x00, 0x77]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[0].value, "Ā");
    assert_eq!(analysis.fields[0].children[0].size, 4);
    assert_eq!(analysis.fields[0].children[1].offset, 4);

    let empty = parse_document_with_template(
        &document(vec![0, 0, 0x77]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(empty.status, FieldStatus::Complete);
    assert_eq!(empty.fields[0].children[0].value, "");
    assert_eq!(empty.fields[0].children[1].offset, 2);

    let pair = parse_document_with_template(
        &document(vec![0x3D, 0xD8, 0x00, 0xDE, 0, 0, 0x77]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(pair.status, FieldStatus::Complete);
    assert_eq!(pair.fields[0].children[0].value, "😀");
    assert_eq!(pair.fields[0].children[1].offset, 6);
}

#[test]
fn utf16le_c_strings_enforce_even_bounds_and_read_limits() {
    assert!(compile_template(template(vec![cstring("odd", 3, BytesDisplay::Utf16le)])).is_err());
    let compiled =
        compile_template(template(vec![cstring("name", 2, BytesDisplay::Utf16le)])).unwrap();
    assert_eq!(compiled.span(), 4);
    let truncated = parse_document_with_template(
        &document(vec![b'A', 0, 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(truncated.fields[0].status, FieldStatus::Truncated);
    let overlong = parse_document_with_template(
        &document(vec![b'A', 0, b'B', 0, 0, 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(overlong.fields[0].status, FieldStatus::Invalid);
    let invalid_text = parse_document_with_template(
        &document(vec![0x00, 0xD8, 0, 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(invalid_text.fields[0].status, FieldStatus::Invalid);
    let budget = parse_document_with_template(
        &document(vec![b'A', 0, 0, 0]),
        &compiled,
        ParseLimits {
            max_total_read: 3,
            ..ParseLimits::default()
        },
    );
    assert_eq!(budget.fields[0].status, FieldStatus::Invalid);
}

#[test]
fn utf16le_c_strings_do_not_require_bytes_after_the_terminator() {
    let compiled =
        compile_template(template(vec![cstring("name", 8, BytesDisplay::Utf16le)])).unwrap();
    for masked in [false, true] {
        let source = CStringHoleSource {
            id: SourceId::new(),
            data: vec![b'A', 0, 0, 0, 0xAA, 0xBB],
            hole: 4,
            masked,
        };
        let parsed = parse_document_with_template(
            &Document::new(Arc::new(source)),
            &compiled,
            ParseLimits::default(),
        );
        assert_eq!(parsed.status, FieldStatus::Complete, "masked={masked}");
        assert_eq!(parsed.fields[0].value, "A");
        assert_eq!(parsed.fields[0].size, 4);

        let source = CStringHoleSource {
            id: SourceId::new(),
            data: vec![b'A', 0, 0, 0, 0xAA, 0xBB],
            hole: 3,
            masked,
        };
        let parsed = parse_document_with_template(
            &Document::new(Arc::new(source)),
            &compiled,
            ParseLimits::default(),
        );
        assert_eq!(parsed.status, FieldStatus::Truncated, "masked={masked}");
    }
}

#[test]
fn c_strings_stop_at_nul_before_unreadable_following_bytes() {
    let template =
        compile_template(template(vec![cstring("name", 8, BytesDisplay::Ascii)])).unwrap();
    for masked in [false, true] {
        let data = Document::new(Arc::new(CStringHoleSource {
            id: SourceId::new(),
            data: vec![b'A', 0, b'X', b'Y'],
            hole: 2,
            masked,
        }));
        let read_ahead = parse_document_with_template(&data, &template, ParseLimits::default());
        assert_eq!(read_ahead.status, FieldStatus::Complete, "masked={masked}");
        assert_eq!(
            parse_document_with_template(&data.snapshot(), &template, ParseLimits::default()),
            read_ahead,
            "masked={masked}"
        );
        let parsed = parse_document_with_template(
            &data,
            &template,
            ParseLimits {
                max_total_read: 2,
                ..ParseLimits::default()
            },
        );
        assert_eq!(parsed.status, FieldStatus::Complete, "masked={masked}");
        assert_eq!(parsed.fields[0].value, "A");
        assert_eq!(parsed.fields[0].size, 2);

        let data = Document::new(Arc::new(CStringHoleSource {
            id: SourceId::new(),
            data: vec![b'A', b'B', b'X'],
            hole: 2,
            masked,
        }));
        let parsed = parse_document_with_template(&data, &template, ParseLimits::default());
        assert_eq!(parsed.fields[0].status, FieldStatus::Truncated);
        assert_eq!(parsed.fields[0].value, "AB");
        assert_eq!(
            parse_document_with_template(&data.snapshot(), &template, ParseLimits::default()),
            parsed,
            "masked={masked}"
        );
    }
}

#[test]
fn align_uses_absolute_cursor_after_variable_length_fields() {
    let compiled =
        load_template_json(include_str!("../../../templates/aligned-record.json")).unwrap();
    for (label, padding) in [
        (b"A".as_slice(), 2_u64),
        (b"AB".as_slice(), 1),
        (b"ABC".as_slice(), 0),
    ] {
        let mut bytes = label.to_vec();
        bytes.push(0);
        bytes.extend(std::iter::repeat_n(0xEE, padding as usize));
        bytes.extend_from_slice(&0x1234_5678_u32.to_le_bytes());
        let analysis =
            parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
        assert_eq!(analysis.status, FieldStatus::Complete);
        let fields = &analysis.fields[0].children;
        assert_eq!(fields[1].r#type, "align");
        assert_eq!(fields[1].size, padding);
        assert_eq!(fields[2].offset, 4);
        assert_eq!(fields[2].value, "305419896");
    }
    let truncated = parse_document_with_template(
        &document(vec![b'A', 0, 0xEE]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(
        truncated.fields[0].children[1].status,
        FieldStatus::Truncated
    );
    assert_eq!(truncated.fields[0].children.len(), 2);
    for boundary in [0, 1, 3, 4097] {
        let malformed = format!(
            "{{\"schema_version\":1,\"id\":\"bad\",\"name\":\"Bad\",\"fields\":[{{\"id\":\"a\",\"name\":\"A\",\"at\":0,\"kind\":{{\"type\":\"align\",\"boundary\":{boundary}}}}}]}}"
        );
        assert!(load_template_json(&malformed).is_err());
    }
    let alignment_only = TemplateField {
        at: 1,
        kind: TemplateFieldKind::Align { boundary: 4 },
        ..scalar("padding", 0, ScalarType::U8)
    };
    let compiled = compile_template(template(vec![alignment_only.clone()])).unwrap();
    let no_reads = parse_document_with_template(
        &document(vec![0; 4]),
        &compiled,
        ParseLimits {
            max_total_read: 0,
            ..ParseLimits::default()
        },
    );
    assert_eq!(no_reads.status, FieldStatus::Complete);
    assert_eq!(no_reads.fields[0].size, 3);
    let packed = TemplateField {
        kind: TemplateFieldKind::CountedRepeat {
            max_count: 2,
            count_dtype: ScalarType::U8,
            item: Box::new(TemplateField {
                at: 0,
                ..alignment_only
            }),
        },
        ..scalar("items", 0, ScalarType::U8)
    };
    assert!(compile_template(template(vec![packed])).is_err());
}

#[test]
fn unsigned_scalar_enum_labels_are_loaded_and_shown_without_changing_raw_value() {
    let json = r#"{
        "schema_version": 1,
        "id": "test.enum",
        "name": "Enum",
        "matchers": [],
        "fields": [{
            "id": "kind",
            "name": "Kind",
            "at": 0,
            "description": "State flags from the file header.",
            "enum": {"1": "Ready", "2": "Busy"},
            "kind": {"type": "scalar", "dtype": "u8"}
        }]
    }"#;
    let compiled = load_template_json(json).unwrap();
    let analysis =
        parse_document_with_template(&document(vec![2]), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].value, "2");
    assert_eq!(analysis.fields[0].r#type, "u8 (Busy)");
    assert_eq!(
        analysis.fields[0].description.as_deref(),
        Some("State flags from the file header.")
    );

    let mut field = scalar("kind", 0, ScalarType::U8);
    field.enum_values = BTreeMap::from([("1".to_owned(), "Ready".to_owned())]);
    assert!(compile_template(template(vec![field])).is_ok());

    let mut invalid = scalar("described", 0, ScalarType::U8);
    invalid.description = Some("   ".to_owned());
    assert!(compile_template(template(vec![invalid])).is_err());
}

#[test]
fn structure_analysis_round_trips_through_json_for_integrations() {
    let compiled = compile_template(template(vec![scalar("value", 0, ScalarType::U16be)])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![0x12, 0x34]),
        &compiled,
        ParseLimits::default(),
    );
    let encoded = serde_json::to_value(&analysis).unwrap();
    assert_eq!(encoded["format"], "unknown");
    assert_eq!(encoded["status"], "complete");
    assert_eq!(encoded["fields"][0]["path"], "value");
    assert_eq!(encoded["fields"][0]["offset"], 0);
    assert_eq!(encoded["fields"][0]["value"], "4660");
    let decoded: StructureAnalysis = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, analysis);
}

#[test]
fn template_parse_request_is_json_safe_and_applies_bounded_limits() {
    let request = TemplateParseRequest {
        template: template(vec![scalar("value", 0, ScalarType::U8)]),
        limits: ParseLimits {
            max_nodes: 8,
            ..ParseLimits::default()
        },
    };
    let encoded = serde_json::to_string(&request).unwrap();
    let decoded = load_template_parse_request_json(&encoded).unwrap();
    let analysis = parse_document_with_template_request(&document(vec![7]), &decoded).unwrap();
    assert_eq!(analysis.fields[0].value, "7");

    let pointer_request = TemplateParseRequest {
        template: serde_json::from_str(include_str!("../../../templates/pointer-header.json"))
            .unwrap(),
        limits: ParseLimits::default(),
    };
    let encoded = serde_json::to_string(&pointer_request).unwrap();
    let decoded = load_template_parse_request_json(&encoded).unwrap();
    let mut bytes = vec![0; 16];
    bytes[..4].copy_from_slice(&12_u32.to_le_bytes());
    bytes[12..16].copy_from_slice(b"DATA");
    let analysis = parse_document_with_template_request(&document(bytes), &decoded).unwrap();
    assert_eq!(analysis.fields[0].children[1].offset, 12);
    assert_eq!(analysis.fields[0].children[1].value, "44 41 54 41");
}

#[test]
fn bounded_template_request_loader_rejects_oversize_and_invalid_definitions() {
    assert!(matches!(
        load_template_parse_request_json(&"x".repeat(MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES + 1)),
        Err(freeorbit_core::TemplateError::RequestLimit { .. })
    ));
    assert!(matches!(
        load_template_parse_request_json("{not json"),
        Err(freeorbit_core::TemplateError::Json(_))
    ));
    let invalid = serde_json::json!({
        "template": {"schema_version": 2, "id": "invalid.version", "name": "Invalid", "fields": []},
        "limits": ParseLimits::default()
    });
    assert!(matches!(
        load_template_parse_request_json(&invalid.to_string()),
        Err(freeorbit_core::TemplateError::Schema(2))
    ));
}

#[test]
fn shipped_example_template_stays_loadable() {
    serde_json::from_str::<serde_json::Value>(include_str!("../../../templates/schema-v1.json"))
        .unwrap();
    let json = include_str!("../../../templates/example-header.json");
    let template = load_template_json(json).unwrap();
    assert_eq!(template.document().id, "example.header");
    assert_eq!(template.span(), 16);
    let conditional =
        load_template_json(include_str!("../../../templates/conditional-header.json")).unwrap();
    assert_eq!(conditional.span(), 5);
    let asserted =
        load_template_json(include_str!("../../../templates/asserted-record.json")).unwrap();
    assert_eq!(asserted.span(), 7);
    let asserted_scalar =
        load_template_json(include_str!("../../../templates/asserted-scalar.json")).unwrap();
    assert_eq!(asserted_scalar.span(), 4);
    let checked = parse_document_with_template(
        &document(vec![3, 0, 0x2F, 0xAA]),
        &asserted_scalar,
        ParseLimits::default(),
    );
    assert_eq!(checked.status, FieldStatus::Complete);
    let pointer =
        load_template_json(include_str!("../../../templates/pointer-header.json")).unwrap();
    assert_eq!(pointer.span(), 8);
    let variable =
        load_template_json(include_str!("../../../templates/variable-payload.json")).unwrap();
    assert_eq!(variable.span(), 4);
    let tagged = load_template_json(include_str!("../../../templates/tagged-record.json")).unwrap();
    assert_eq!(tagged.span(), 5);
    let bitfield =
        load_template_json(include_str!("../../../templates/bitfield-header.json")).unwrap();
    assert_eq!(bitfield.span(), 2);
    let text = load_template_json(include_str!("../../../templates/text-header.json")).unwrap();
    assert_eq!(text.span(), 14);
    let scaled = load_template_json(include_str!("../../../templates/scaled-layout.json")).unwrap();
    assert_eq!(scaled.span(), 52);
    let mut bytes = vec![0; 52];
    bytes[0] = 2;
    bytes[1] = 2;
    bytes[8] = 1;
    bytes[9] = 0xAA;
    bytes[11] = 0xBB;
    bytes[36..40].copy_from_slice(&0x1234_u32.to_le_bytes());
    let analysis = parse_document_with_template(&document(bytes), &scaled, ParseLimits::default());
    assert_eq!(analysis.fields[2].size, 4);
    assert_eq!(analysis.fields[3].children.len(), 2);
    assert_eq!(analysis.fields[4].offset, 36);
    assert!(analysis.diagnostics.is_empty());
}

#[test]
fn shipped_versioned_template_selects_matching_length_and_payload_fields() {
    let compiled =
        load_template_json(include_str!("../../../templates/versioned-header.json")).unwrap();
    for (version, length_id, payload_id) in [
        (2, "legacy_length", "legacy_payload"),
        (3, "modern_length", "modern_payload"),
    ] {
        let analysis = parse_document_with_template(
            &document(vec![version, 0, 3, 0, b'A', b'B', b'C']),
            &compiled,
            ParseLimits::default(),
        );
        assert_eq!(analysis.status, FieldStatus::Complete);
        assert!(analysis.diagnostics.is_empty());
        assert_eq!(analysis.fields[2].path, length_id);
        assert_eq!(analysis.fields[3].path, payload_id);
        assert_eq!(analysis.fields[3].value, "ABC");
    }
}

#[test]
fn packed_repeats_enforce_terminators_counts_and_mask_positions() {
    let terminated = load_template_json(
        r#"{"schema_version":1,"id":"packed.until","name":"Until","fields":[{"id":"items","name":"Items","at":0,"kind":{"type":"repeat_until","max_count":1,"sentinel_hex":"FF","item":{"id":"item","name":"Item","at":0,"kind":{"type":"scalar","dtype":"u8"}}}}]}"#,
    ).unwrap();
    let complete = parse_document_with_template(
        &document(vec![7, 0xff]),
        &terminated,
        ParseLimits::default(),
    );
    assert_eq!(complete.status, FieldStatus::Complete);
    assert_eq!(complete.fields[0].size, 2);
    assert_eq!(complete.fields[0].value, "1");
    let missing = parse_document_with_template(
        &document(vec![7, 8, 0xff]),
        &terminated,
        ParseLimits::default(),
    );
    assert_eq!(missing.status, FieldStatus::Invalid);
    assert_eq!(missing.fields[0].children.len(), 1);

    let counted = load_template_json(
        r#"{"schema_version":1,"id":"packed.counted","name":"Counted","fields":[{"id":"items","name":"Items","at":0,"kind":{"type":"counted_repeat","max_count":2,"count_dtype":"i8","item":{"id":"text","name":"Text","at":0,"kind":{"type":"dotnet_string","max_bytes":10}}}}]}"#,
    ).unwrap();
    let variable = parse_document_with_template(
        &document(vec![2, 1, b'A', 2, b'B', b'C']),
        &counted,
        ParseLimits::default(),
    );
    assert_eq!(variable.status, FieldStatus::Complete);
    assert_eq!(variable.fields[0].children[1].offset, 3);
    assert_eq!(variable.fields[0].children[1].value, "BC");
    for count in [0xff, 3] {
        let invalid =
            parse_document_with_template(&document(vec![count]), &counted, ParseLimits::default());
        assert_eq!(invalid.status, FieldStatus::Invalid);
        assert!(invalid.fields[0].children.is_empty());
    }

    let masked = load_template_json(
        r#"{"schema_version":1,"id":"packed.masked","name":"Masked","fields":[{"id":"items","name":"Items","at":0,"kind":{"type":"bitmask_repeat","mask_dtype":"u8","mask":5,"item":{"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u8"}}}}]}"#,
    ).unwrap();
    let analysis =
        parse_document_with_template(&document(vec![5, 10, 20]), &masked, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields[0].children[0].path, "items[0]");
    assert_eq!(analysis.fields[0].children[1].path, "items[2]");
    assert_eq!(analysis.fields[0].children[1].value, "20");
}

#[test]
fn sequence_advances_over_dotnet_strings_and_stops_on_invalid_prefix() {
    let compiled = load_template_json(
        r#"{"schema_version":1,"id":"sequence.string","name":"Sequence string","fields":[{"id":"stream","name":"Stream","at":0,"kind":{"type":"sequence","fields":[{"id":"text","name":"Text","at":0,"kind":{"type":"dotnet_string","max_bytes":256}},{"id":"tail","name":"Tail","at":0,"kind":{"type":"scalar","dtype":"u16le"}}]}}]}"#,
    ).unwrap();
    let mut bytes = vec![0x82, 0x01];
    bytes.extend([b'A'; 130]);
    bytes.extend([0x34, 0x12]);
    let analysis =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Complete);
    let stream = &analysis.fields[0];
    assert_eq!(stream.size, 134);
    assert_eq!(stream.children[0].value, "A".repeat(130));
    assert_eq!(stream.children[0].size, 132);
    assert_eq!(stream.children[1].offset, 132);
    assert_eq!(stream.children[1].value, "4660");

    for prefix in [
        &[0x80, 0x80, 0x80, 0x80, 0x08][..],
        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF][..],
    ] {
        let analysis = parse_document_with_template(
            &document(prefix.to_vec()),
            &compiled,
            ParseLimits::default(),
        );
        assert_eq!(analysis.status, FieldStatus::Invalid);
        assert_eq!(analysis.fields[0].children.len(), 1);
    }
    let truncated =
        parse_document_with_template(&document(vec![0x82]), &compiled, ParseLimits::default());
    assert_eq!(truncated.status, FieldStatus::Truncated);
    assert_eq!(truncated.fields[0].children.len(), 1);
    let oversized = parse_document_with_template(
        &document(vec![0x81, 0x02]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(oversized.status, FieldStatus::Invalid);
    assert_eq!(oversized.fields[0].children.len(), 1);
    assert!(load_template_json(
        r#"{"schema_version":1,"id":"invalid.pointer.sequence","name":"Invalid","fields":[{"id":"stream","name":"Stream","at":0,"kind":{"type":"sequence","fields":[{"id":"pointed","name":"Pointed","at":0,"at_from":{"at":0,"dtype":"u8"},"kind":{"type":"scalar","dtype":"u8"}}]}}]}"#,
    ).is_err());
}

#[test]
fn template_text_fields_decode_strictly_and_report_malformed_encoding() {
    let compiled = load_template_json(include_str!("../../../templates/text-header.json")).unwrap();
    let mut bytes = b"TEXT".to_vec();
    bytes.extend_from_slice("你好".as_bytes());
    bytes.extend_from_slice(&[0x2B, 0x73, 0x21, 0x00]);
    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[1].value, "你好");
    assert_eq!(analysis.fields[2].value, "猫!");
    assert_eq!(analysis.fields[1].status, FieldStatus::Complete);
    assert_eq!(analysis.fields[2].status, FieldStatus::Complete);

    bytes[4] = 0xFF;
    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[1].status, FieldStatus::Invalid);
    assert!(analysis.fields[1].value.starts_with("FF"));
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("UTF-8"))
    );

    bytes[10..12].copy_from_slice(&[0x00, 0xD8]);
    let analysis =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[2].status, FieldStatus::Invalid);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("UTF-16LE"))
    );
}

#[test]
fn template_text_fields_require_even_fixed_utf16_length_and_exact_encoded_size() {
    let mut template: TemplateDocument =
        serde_json::from_str(include_str!("../../../templates/text-header.json")).unwrap();
    let TemplateFieldKind::Bytes { length, .. } = &mut template.fields[2].kind else {
        unreachable!();
    };
    *length = 3;
    assert!(compile_template(template).is_err());

    assert_eq!(
        encode_bytes_value(BytesDisplay::Utf8, "世界", 6).unwrap(),
        "世界".as_bytes()
    );
    assert_eq!(
        encode_bytes_value(BytesDisplay::Utf8, r"猫\n", 4).unwrap(),
        "猫\n".as_bytes()
    );
    assert_eq!(
        encode_bytes_value(BytesDisplay::Utf16le, r"猫\u{0000}", 4).unwrap(),
        [0x2B, 0x73, 0, 0]
    );
    assert!(encode_bytes_value(BytesDisplay::Utf8, "猫", 6).is_err());
    assert!(encode_bytes_value(BytesDisplay::Utf16le, "😀", 2).is_err());
    assert!(encode_bytes_value(BytesDisplay::Utf8, r"\q", 2).is_err());
}

#[test]
fn text_previews_preserve_unicode_boundaries_and_dynamic_utf16_length_is_checked() {
    let utf8 = "a".repeat(511) + "€";
    let field = TemplateField {
        id: "text".into(),
        name: "Text".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length: utf8.len() as u64,
            display: BytesDisplay::Utf8,
            length_from: None,
        },
    };
    let compiled = compile_template(template(vec![field])).unwrap();
    let analysis = parse_document_with_template(
        &document(utf8.into_bytes()),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].status, FieldStatus::Complete);
    assert_eq!(
        analysis.fields[0].value,
        format!("{} … (+3 bytes)", "a".repeat(511))
    );

    let mut utf16 = "A"
        .repeat(255)
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    utf16.extend("😀".encode_utf16().flat_map(u16::to_le_bytes));
    let field = TemplateField {
        id: "text".into(),
        name: "Text".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length: utf16.len() as u64,
            display: BytesDisplay::Utf16le,
            length_from: None,
        },
    };
    let compiled = compile_template(template(vec![field])).unwrap();
    let analysis =
        parse_document_with_template(&document(utf16), &compiled, ParseLimits::default());
    assert_eq!(
        analysis.fields[0].value,
        format!("{} … (+4 bytes)", "A".repeat(255))
    );

    let field = TemplateField {
        id: "text".into(),
        name: "Text".into(),
        at: 1,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length: 5,
            display: BytesDisplay::Utf16le,
            length_from: Some(RepeatCountSource {
                at: 0,
                dtype: ScalarType::U8,
                field: None,
                members: Vec::new(),
                view_length: false,
                base: Default::default(),
                expr: None,
                sources: Default::default(),
                scale: 1,
                add: 0,
            }),
        },
    };
    let compiled = compile_template(template(vec![field])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![3, b'A', 0, b'B']),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].status, FieldStatus::Invalid);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("odd byte length"))
    );
}

#[test]
fn bitfield_decodes_named_slices_in_both_byte_orders() {
    let source = include_str!("../../../templates/bitfield-header.json");
    let compiled = load_template_json(source).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![0x0B, 0x0A]),
        &compiled,
        ParseLimits::default(),
    );
    let flags = &analysis.fields[0];
    assert_eq!(flags.r#type, "bitfield<u16le>");
    assert_eq!(flags.value, "2571");
    assert_eq!(flags.children.len(), 3);
    assert_eq!(flags.children[0].value, "1");
    assert_eq!(flags.children[1].value, "5");
    assert_eq!(flags.children[1].r#type, "bits 3:1 (Streaming)");
    assert_eq!(
        flags.children[1].bit_slice,
        Some(BitSliceRange {
            storage: ScalarType::U16le,
            lsb: 1,
            width: 3,
        })
    );
    assert_eq!(flags.children[2].value, "10");
    assert_eq!(flags.children[2].path, "flags.priority");
    assert_eq!(
        deepest_field_at(&analysis.fields, 0).unwrap().0.path,
        "flags"
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U16le, &flags.value).unwrap(),
        [0x0B, 0x0A]
    );

    let mut big: TemplateDocument = serde_json::from_str(source).unwrap();
    let TemplateFieldKind::Bitfield { dtype, .. } = &mut big.fields[0].kind else {
        panic!("example must use bitfield");
    };
    *dtype = ScalarType::U16be;
    let compiled = compile_template(big).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![0x0A, 0x0B]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].children[1].value, "5");
}

#[test]
fn bit_slice_encoding_preserves_neighbor_bits_and_obeys_endian() {
    let little = BitSliceRange {
        storage: ScalarType::U16le,
        lsb: 1,
        width: 3,
    };
    assert_eq!(
        encode_bit_slice_value(little, &[0x0B, 0x0A], "0x2").unwrap(),
        [0x05, 0x0A]
    );
    assert_eq!(
        encode_bit_slice_value(little, &[0x0B, 0x0A], "8"),
        Err(BitSliceValueError::OutOfRange(3))
    );
    assert_eq!(
        encode_bit_slice_value(little, &[0x0B], "2"),
        Err(BitSliceValueError::WrongLength {
            expected: 2,
            actual: 1
        })
    );

    let big = BitSliceRange {
        storage: ScalarType::U16be,
        ..little
    };
    assert_eq!(
        encode_bit_slice_value(big, &[0x0A, 0x0B], "2").unwrap(),
        [0x0A, 0x05]
    );
    let full = BitSliceRange {
        storage: ScalarType::U64be,
        lsb: 0,
        width: 64,
    };
    assert_eq!(
        encode_bit_slice_value(full, &[0; 8], "0xFFFFFFFFFFFFFFFF").unwrap(),
        [0xFF; 8]
    );
    assert_eq!(
        encode_bit_slice_value(
            BitSliceRange {
                lsb: 63,
                width: 2,
                ..full
            },
            &[0; 8],
            "1"
        ),
        Err(BitSliceValueError::InvalidRange)
    );
}

#[test]
fn bitfield_rejects_invalid_layouts_and_obeys_runtime_limits() {
    let original: TemplateDocument =
        serde_json::from_str(include_str!("../../../templates/bitfield-header.json")).unwrap();
    let mut invalid = original.clone();
    let TemplateFieldKind::Bitfield { slices, .. } = &mut invalid.fields[0].kind else {
        panic!("example must use bitfield");
    };
    slices[1].lsb = 0;
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Bitfield { slices, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    slices[2].width = 9;
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Bitfield { dtype, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    *dtype = ScalarType::I16le;
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Bitfield { slices, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    slices[1].enum_values.insert("8".into(), "Too big".into());
    assert!(compile_template(invalid).is_err());

    let compiled = compile_template(original).unwrap();
    let truncated =
        parse_document_with_template(&document(vec![0x0B]), &compiled, ParseLimits::default());
    assert_eq!(truncated.fields[0].status, FieldStatus::Truncated);
    assert!(truncated.fields[0].children.is_empty());

    let bounded = parse_document_with_template(
        &document(vec![0x0B, 0x0A]),
        &compiled,
        ParseLimits {
            max_nodes: 2,
            ..ParseLimits::default()
        },
    );
    assert_eq!(bounded.fields[0].status, FieldStatus::Invalid);
    assert_eq!(bounded.fields[0].children.len(), 1);
    assert!(
        bounded
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("max_nodes"))
    );
}

#[test]
fn switch_selects_one_tagged_layout_and_reparses_after_an_edit() {
    let compiled =
        load_template_json(include_str!("../../../templates/tagged-record.json")).unwrap();
    let mut document = document(b"\x01ABCD".to_vec());
    let analysis = parse_document_with_template(&document, &compiled, ParseLimits::default());
    let record = &analysis.fields[0];
    assert_eq!(
        (record.r#type.as_str(), record.value.as_str(), record.size),
        ("switch", "0x1", 5)
    );
    assert_eq!(record.children[1].path, "record.text");
    assert_eq!(record.children[1].value, "ABCD");

    document.overwrite(0, &[2, 0x11, 0x22, 0x33, 0x44]).unwrap();
    let analysis = parse_document_with_template(&document, &compiled, ParseLimits::default());
    let record = &analysis.fields[0];
    assert_eq!(record.value, "0x2");
    assert_eq!(record.children[1].path, "record.number");
    assert_eq!(record.children[1].value, "287454020");

    document.overwrite(0, &[3]).unwrap();
    let analysis = parse_document_with_template(&document, &compiled, ParseLimits::default());
    let record = &analysis.fields[0];
    assert_eq!(record.value, "0x3");
    assert_eq!(record.children.len(), 1);
    assert_eq!(record.children[0].name, "Unknown tag");
    assert_eq!(record.size, 5);
}

#[test]
fn switch_rejects_unsafe_cases_and_obeys_runtime_read_limits() {
    let source = include_str!("../../../templates/tagged-record.json");
    let original: TemplateDocument = serde_json::from_str(source).unwrap();
    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { cases, .. } = &mut invalid.fields[0].kind else {
        panic!("example must use switch");
    };
    cases.push(cases[0].clone());
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { cases, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    cases[0].value = 256;
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { selector, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    selector.dtype = ScalarType::I8;
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { size, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    *size = Some(4);
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { cases, default, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    cases.clear();
    default.clear();
    assert!(compile_template(invalid).is_err());

    let mut invalid = original.clone();
    let TemplateFieldKind::Switch { cases, .. } = &mut invalid.fields[0].kind else {
        unreachable!();
    };
    cases.push(TemplateSwitchCase {
        value: 4,
        fields: vec![
            scalar("tag", 0, ScalarType::U8),
            scalar("tag", 1, ScalarType::U8),
        ],
    });
    assert!(compile_template(invalid).is_err());

    assert!(
        serde_json::from_str::<TemplateDocument>(
            &source.replace("\"size\": 5,", "\"size\": 5, \"unexpected\": true,")
        )
        .is_err()
    );

    let compiled = compile_template(original).unwrap();
    let empty = parse_document_with_template(&document(vec![]), &compiled, ParseLimits::default());
    assert_eq!(empty.fields[0].status, FieldStatus::Truncated);
    assert!(!empty.diagnostics.is_empty());

    let limited = parse_document_with_template(
        &document(b"\x01ABCD".to_vec()),
        &compiled,
        ParseLimits {
            max_total_read: 1,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.fields[0].status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_total_read"))
    );
}

#[test]
fn bounded_byte_length_follows_header_and_preserves_actual_edit_size() {
    let request = TemplateParseRequest {
        template: serde_json::from_str(include_str!("../../../templates/variable-payload.json"))
            .unwrap(),
        limits: ParseLimits::default(),
    };
    let encoded = serde_json::to_string(&request).unwrap();
    let decoded: TemplateParseRequest = serde_json::from_str(&encoded).unwrap();
    let mut data = vec![0; 32];
    data[..2].copy_from_slice(&3_u16.to_le_bytes());
    data[2..4].copy_from_slice(&20_u16.to_le_bytes());
    data[20..23].copy_from_slice(b"ABC");
    let analysis = parse_document_with_template_request(&document(data), &decoded).unwrap();
    let payload = &analysis.fields[0].children[2];
    assert_eq!((payload.offset, payload.size), (20, 3));
    assert_eq!(payload.value, "41 42 43");
    assert_eq!(analysis.fields[0].size, 4);
    assert_eq!(
        deepest_field_at(&analysis.fields, 21).unwrap().1,
        "header.payload"
    );
    assert_eq!(
        encode_bytes_value(payload.display.unwrap(), "DE AD BE", payload.size).unwrap(),
        [0xDE, 0xAD, 0xBE]
    );
    assert!(encode_bytes_value(payload.display.unwrap(), "DE AD", payload.size).is_err());
}

#[test]
fn byte_length_source_handles_zero_clamping_truncation_and_read_limits() {
    let json = r#"{"schema_version":1,"id":"test.variable","name":"Variable","fields":[{"id":"payload","name":"Payload","at":1,"kind":{"type":"bytes","length":4,"display":"hex","length_from":{"at":0,"dtype":"u8"}}}]}"#;
    let compiled = load_template_json(json).unwrap();
    let empty = parse_document_with_template(&document(vec![0]), &compiled, ParseLimits::default());
    assert_eq!(empty.fields[0].size, 0);
    assert_eq!(empty.fields[0].status, FieldStatus::Complete);
    let oversized = parse_document_with_template(
        &document(vec![5, 1, 2, 3, 4]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(oversized.fields[0].size, 4);
    assert_eq!(oversized.fields[0].status, FieldStatus::Invalid);
    assert!(
        oversized
            .diagnostics
            .iter()
            .any(|item| item.message.contains("clamped"))
    );
    let missing =
        parse_document_with_template(&document(vec![]), &compiled, ParseLimits::default());
    assert_eq!(missing.fields[0].status, FieldStatus::Truncated);
    let limited = parse_document_with_template(
        &document(vec![2, 1, 2]),
        &compiled,
        ParseLimits {
            max_total_read: 2,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.fields[0].status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_total_read"))
    );
    assert!(load_template_json(&json.replace("\"dtype\":\"u8\"", "\"dtype\":\"i8\"")).is_err());
    assert!(
        load_template_json(&json.replace(
            "\"at\":0,\"dtype\"",
            "\"at\":18446744073709551615,\"dtype\""
        ))
        .is_err()
    );
}

#[test]
fn repeated_variable_byte_fields_read_each_items_own_length() {
    let item = TemplateField {
        id: "payload".into(),
        name: "Payload".into(),
        at: 1,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length: 4,
            display: BytesDisplay::Hex,
            length_from: Some(RepeatCountSource {
                at: 0,
                dtype: ScalarType::U8,
                field: None,
                members: Vec::new(),
                view_length: false,
                base: Default::default(),
                expr: None,
                sources: Default::default(),
                scale: 1,
                add: 0,
            }),
        },
    };
    let repeated = TemplateField {
        id: "items".into(),
        name: "Items".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 2,
            item: Box::new(item),
            stride: Some(5),
            count_from: None,
        },
    };
    let compiled = compile_template(template(vec![repeated])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![2, 0xA1, 0xB2, 0, 0, 1, 0xC3, 0, 0, 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].children[0].size, 2);
    assert_eq!(analysis.fields[0].children[1].size, 1);
    assert_eq!(analysis.fields[0].children[1].value, "C3");
}

#[test]
fn large_byte_fields_keep_full_range_but_bound_formatted_output() {
    let length = TEMPLATE_VALUE_PREVIEW_BYTES + 16;
    let json = format!(
        "{{\"schema_version\":1,\"id\":\"test.preview\",\"name\":\"Preview\",\"fields\":[{{\"id\":\"bytes\",\"name\":\"Bytes\",\"at\":0,\"kind\":{{\"type\":\"bytes\",\"length\":{length},\"display\":\"hex\"}}}}]}}"
    );
    let compiled = load_template_json(&json).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![0xAB; length]),
        &compiled,
        ParseLimits::default(),
    );
    let field = &analysis.fields[0];
    assert_eq!(field.size, length as u64);
    assert_eq!(field.status, FieldStatus::Complete);
    assert!(field.value.ends_with("… (+16 bytes)"));
    assert!(field.value.len() < TEMPLATE_VALUE_PREVIEW_BYTES * 3 + 32);
}

#[test]
fn pointer_offsets_support_parent_and_document_bases_without_losing_nested_hit_testing() {
    let mut local = scalar("local", 1, ScalarType::U8);
    local.at_from = Some(TemplateOffsetSource {
        at: 0,
        dtype: ScalarType::U8,
        expr: None,
        sources: Default::default(),
        base: TemplateOffsetBase::Parent,
        scale: 1,
        add: 0,
    });
    let mut absolute = scalar("absolute", 1, ScalarType::U8);
    absolute.at_from = Some(TemplateOffsetSource {
        at: 1,
        dtype: ScalarType::U8,
        expr: None,
        sources: Default::default(),
        base: TemplateOffsetBase::Document,
        scale: 1,
        add: 0,
    });
    let header = TemplateField {
        id: "header".into(),
        name: "Header".into(),
        at: 4,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Struct {
            size: Some(4),
            fields: vec![local, absolute],
        },
    };
    let compiled = compile_template(template(vec![header])).unwrap();
    let mut bytes = vec![0; 32];
    bytes[4] = 8;
    bytes[5] = 20;
    bytes[13] = 0xA1;
    bytes[21] = 0xB2;
    let analysis =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].size, 4);
    assert_eq!(analysis.fields[0].children[0].offset, 13);
    assert_eq!(analysis.fields[0].children[1].offset, 21);
    assert_eq!(
        deepest_field_at(&analysis.fields, 13).unwrap().1,
        "header.local"
    );
    assert_eq!(
        deepest_field_at(&analysis.fields, 21).unwrap().1,
        "header.absolute"
    );
    assert!(analysis.diagnostics.is_empty());
}

#[test]
fn pointer_scale_and_add_resolve_checked_document_offsets() {
    let json = r#"{
        "schema_version":1,"id":"test.scaled_pointer","name":"Scaled pointer",
        "fields":[{"id":"value","name":"Value","at":1,
            "at_from":{"at":0,"dtype":"u8","base":"document","scale":4,"add":3},
            "kind":{"type":"scalar","dtype":"u8"}}]
    }"#;
    let compiled = load_template_json(json).unwrap();
    let mut bytes = vec![0; 13];
    bytes[0] = 2;
    bytes[12] = 0xAB;
    let analysis =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].offset, 12);
    assert_eq!(analysis.fields[0].value, "171");
    assert!(analysis.diagnostics.is_empty());
    assert!(load_template_json(&json.replace("\"scale\":4", "\"scale\":0")).is_err());

    let overflowing = json
        .replace("\"dtype\":\"u8\",\"base\"", "\"dtype\":\"u64le\",\"base\"")
        .replace("\"scale\":4", "\"scale\":2");
    let compiled = load_template_json(&overflowing).unwrap();
    let analysis = parse_document_with_template(
        &document(u64::MAX.to_le_bytes().to_vec()),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].status, FieldStatus::Invalid);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("at_from transform overflow"))
    );
}

#[test]
fn expression_sources_drive_lengths_counts_and_switches_with_bounded_reads() {
    let sample = include_str!("../../../templates/expression-source.json");
    let compiled = load_template_json(sample).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![0x83, 2, 1, 2, 3, 4, 5, 6]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].children[2].offset, 2);
    assert_eq!(analysis.fields[0].children[2].size, 6);
    assert_eq!(analysis.fields[0].children[2].value, "01 02 03 04 05 06");
    let request = TemplateParseRequest {
        template: serde_json::from_str(sample).unwrap(),
        limits: ParseLimits::default(),
    };
    let transported: TemplateParseRequest =
        serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap();
    let via_request = parse_document_with_template_request(
        &document(vec![0x83, 2, 1, 2, 3, 4, 5, 6]),
        &transported,
    )
    .unwrap();
    assert_eq!(via_request, analysis);

    let limited = parse_document_with_template(
        &document(vec![0x83, 2, 1, 2, 3, 4, 5, 6]),
        &compiled,
        ParseLimits {
            max_total_read: 9,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("max_total_read"))
    );

    let mut invalid: serde_json::Value = serde_json::from_str(sample).unwrap();
    invalid["fields"][0]["kind"]["fields"][2]["kind"]["length_from"]["expr"] =
        "$unknown + 1".into();
    assert!(load_template_json(&invalid.to_string()).is_err());
    invalid["fields"][0]["kind"]["fields"][2]["kind"]["length_from"]["expr"] = "1 / $width".into();
    let divide = load_template_json(&invalid.to_string()).unwrap();
    let failed =
        parse_document_with_template(&document(vec![1, 0, 7]), &divide, ParseLimits::default());
    assert_eq!(failed.status, FieldStatus::Invalid);
    assert!(
        failed
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("expression"))
    );

    let dynamic = load_template_json(
        r#"{"schema_version":1,"id":"expression.dynamic","name":"Dynamic","fields":[{"id":"items","name":"Items","at":0,"kind":{"type":"repeat","count":3,"count_from":{"at":0,"dtype":"u8","expr":"$raw & 3"},"stride":2,"item":{"id":"value","name":"Value","at":1,"kind":{"type":"scalar","dtype":"u8"}}}},{"id":"choice","name":"Choice","at":5,"kind":{"type":"switch","selector":{"at":0,"dtype":"u8","expr":"$raw >> 4"},"strict":true,"cases":[{"value":2,"fields":[{"id":"picked","name":"Picked","at":1,"kind":{"type":"scalar","dtype":"u8"}}]}]}}]}"#,
    ).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![2, 10, 0, 20, 0, 0x20, 99]),
        &dynamic,
        ParseLimits::default(),
    );
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[0].children.len(), 2);
    assert_eq!(analysis.fields[1].children[0].value, "99");
}

#[test]
fn nested_expression_sources_can_read_document_relative_header_values() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "expression.document_source",
        "name": "Document source",
        "fields": [{
            "id": "record", "name": "Record", "at": 4,
            "kind": {"type": "sequence", "fields": [
                {
                    "id": "payload", "name": "Payload", "at": 0,
                    "kind": {"type": "bytes", "length": 8, "display": "hex",
                        "length_from": {"at": 0, "dtype": "u8", "expr": "$raw + $global",
                            "sources": {"global": {"at": 100, "dtype": "u8", "base": "document"}}}}
                },
                {
                    "id": "tag", "name": "Tag", "at": 0,
                    "when": {"at": 0, "dtype": "u8", "expr": "$raw - $global", "equals": 124,
                        "sources": {"global": {"at": 100, "dtype": "u8", "base": "document"}}},
                    "kind": {"type": "scalar", "dtype": "u8"}
                }
            ]}
        }, {
            "id": "probe", "name": "Probe", "at": 0,
            "at_from": {"at": 0, "dtype": "u8", "expr": "$raw + $global", "base": "document",
                "sources": {"global": {"at": 100, "dtype": "u8", "base": "document"}}},
            "kind": {"type": "scalar", "dtype": "u8"}
        }]
    });
    let compiled = load_template_json(&json.to_string()).unwrap();
    assert_eq!(compiled.span(), 13);
    let mut bytes = vec![0_u8; 101];
    bytes[0] = 2;
    bytes[4..10].copy_from_slice(&[2, 0xAA, 0xBB, 0xCC, 0xDD, 0x7F]);
    bytes[100] = 3;
    let parsed =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(
        parsed.status,
        FieldStatus::Complete,
        "{:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.fields[0].children[0].size, 5);
    assert_eq!(parsed.fields[0].children[1].offset, 9);
    assert_eq!(parsed.fields[0].children[1].value, "127");
    assert_eq!(parsed.fields[1].offset, 5);
    assert_eq!(parsed.fields[1].value, "170");

    let request = TemplateParseRequest {
        template: compiled.document().clone(),
        limits: ParseLimits::default(),
    };
    let transported: TemplateParseRequest =
        serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap();
    let via_request =
        parse_document_with_template_request(&document(bytes.clone()), &transported).unwrap();
    assert_eq!(via_request, parsed);

    let roundtrip = serde_json::to_string(compiled.document()).unwrap();
    assert!(roundtrip.contains("\"base\":\"document\""));
    let default_source: freeorbit_core::TemplateScalarSource =
        serde_json::from_str(r#"{"at":1,"dtype":"u8"}"#).unwrap();
    assert_eq!(default_source.base, TemplateOffsetBase::Parent);
    assert!(
        !serde_json::to_string(&default_source)
            .unwrap()
            .contains("base")
    );

    let limited = parse_document_with_template(
        &document(bytes.clone()),
        &compiled,
        ParseLimits {
            max_total_read: 8,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_total_read"))
    );

    let mut outside = json.clone();
    outside["fields"][0]["kind"]["fields"][0]["kind"]["length_from"]["sources"]["global"]["at"] =
        200.into();
    let outside = load_template_json(&outside.to_string()).unwrap();
    assert_eq!(outside.span(), 13);
    let failed = parse_document_with_template(&document(bytes), &outside, ParseLimits::default());
    assert_ne!(failed.status, FieldStatus::Complete);
}

#[test]
fn expression_layout_resolves_offsets_conditions_and_transport_roundtrip() {
    let sample = include_str!("../../../templates/expression-layout.json");
    let compiled = load_template_json(sample).unwrap();
    let mut bytes = vec![0_u8; 15];
    bytes[0] = 0x83;
    bytes[1] = 4;
    bytes[2] = 99;
    bytes[3] = 0x80;
    bytes[14] = 0xab;
    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(analysis.fields[2].path, "optional");
    assert_eq!(analysis.fields[2].value, "99");
    assert_eq!(analysis.fields[4].path, "payload");
    assert_eq!(analysis.fields[4].offset, 14);
    assert_eq!(analysis.fields[4].value, "AB");

    let request = TemplateParseRequest {
        template: serde_json::from_str(sample).unwrap(),
        limits: ParseLimits::default(),
    };
    let transported: TemplateParseRequest =
        serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap();
    assert_eq!(
        parse_document_with_template_request(&document(bytes.clone()), &transported).unwrap(),
        analysis
    );

    bytes[0] = 0x03;
    let hidden =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(hidden.status, FieldStatus::Complete);
    assert!(hidden.fields.iter().all(|field| field.path != "optional"));
    assert_eq!(hidden.fields.last().unwrap().offset, 14);

    bytes[0] = 0x83;
    let limited = parse_document_with_template(
        &document(bytes.clone()),
        &compiled,
        ParseLimits {
            max_total_read: 8,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("max_total_read"))
    );

    let mut variant: serde_json::Value = serde_json::from_str(sample).unwrap();
    variant["fields"][2]["when"]["expr"] = "$raw * 256".into();
    variant["fields"][2]["when"]["equals"] = 0x8300_u64.into();
    let large_condition = load_template_json(&variant.to_string()).unwrap();
    assert_eq!(
        parse_document_with_template(
            &document(bytes.clone()),
            &large_condition,
            ParseLimits::default()
        )
        .fields[2]
            .path,
        "optional"
    );
    variant["fields"][4]["at_from"]["expr"] = "$raw + 18446744073709551615".into();
    let overflow = load_template_json(&variant.to_string()).unwrap();
    let failed = parse_document_with_template(&document(bytes), &overflow, ParseLimits::default());
    assert_eq!(failed.status, FieldStatus::Invalid);
    assert!(
        failed
            .diagnostics
            .iter()
            .any(|entry| entry.message.contains("at_from expression"))
    );
}

#[test]
fn scaled_lengths_and_counts_respect_declared_caps() {
    let json = r#"{
        "schema_version":1,"id":"test.scaled_sizes","name":"Scaled sizes",
        "fields":[
            {"id":"payload","name":"Payload","at":1,
             "kind":{"type":"bytes","length":10,"display":"hex",
                     "length_from":{"at":0,"dtype":"u8","scale":2,"add":1}}},
            {"id":"items","name":"Items","at":8,
             "kind":{"type":"repeat","count":6,"stride":2,
                     "count_from":{"at":0,"dtype":"u8","scale":2,"add":1},
                     "item":{"id":"value","name":"Value","at":1,
                             "kind":{"type":"scalar","dtype":"u8"}}}}
        ]
    }"#;
    let compiled = load_template_json(json).unwrap();
    let mut bytes = vec![0; 20];
    bytes[0] = 2;
    bytes[8] = 2;
    bytes[1..6].copy_from_slice(&[1, 2, 3, 4, 5]);
    for (index, value) in [10, 11, 12, 13, 14].into_iter().enumerate() {
        bytes[9 + index * 2] = value;
    }
    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].size, 5);
    assert_eq!(analysis.fields[1].value, "5");
    assert_eq!(analysis.fields[1].children.len(), 5);
    assert_eq!(analysis.fields[1].children[4].value, "14");
    assert!(analysis.diagnostics.is_empty());

    bytes[0] = 5;
    bytes[8] = 5;
    let capped = parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(capped.fields[0].size, 10);
    assert_eq!(capped.fields[0].status, FieldStatus::Invalid);
    assert_eq!(capped.fields[1].children.len(), 6);
    assert_eq!(capped.fields[1].status, FieldStatus::Invalid);
    assert!(
        capped
            .diagnostics
            .iter()
            .any(|item| item.message.contains("clamped"))
    );
    assert!(load_template_json(&json.replace("\"scale\":2", "\"scale\":0")).is_err());
    assert!(load_template_json(&json.replace("\"add\":1", "\"add\":11")).is_err());

    let overflowing = json.replace(
        "\"dtype\":\"u8\",\"scale\":2",
        "\"dtype\":\"u64le\",\"scale\":2",
    );
    let compiled = load_template_json(&overflowing).unwrap();
    let mut bytes = vec![0; 20];
    bytes[..8].copy_from_slice(&u64::MAX.to_le_bytes());
    bytes[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
    let overflow =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(overflow.fields[0].status, FieldStatus::Invalid);
    assert_eq!(overflow.fields[1].status, FieldStatus::Invalid);
    assert!(
        overflow
            .diagnostics
            .iter()
            .any(|item| item.message.contains("transform overflow"))
    );
}

#[test]
fn switch_selector_scale_and_add_require_reachable_cases() {
    let json = r#"{
        "schema_version":1,"id":"test.scaled_switch","name":"Scaled switch",
        "fields":[{"id":"variant","name":"Variant","at":0,
            "kind":{"type":"switch",
                "selector":{"at":0,"dtype":"u8","scale":2,"add":1},
                "cases":[{"value":401,"fields":[{"id":"value","name":"Value","at":1,
                    "kind":{"type":"scalar","dtype":"u8"}}]}]}}]
    }"#;
    let compiled = load_template_json(json).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![200, 0xAA]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].value, "0x191");
    assert_eq!(analysis.fields[0].children[0].value, "170");
    assert!(load_template_json(&json.replace("\"value\":401", "\"value\":400")).is_err());
}

#[test]
fn pointer_sources_are_validated_bounded_and_diagnosed() {
    let mut field = scalar("target", 1, ScalarType::U8);
    field.at_from = Some(TemplateOffsetSource {
        at: 0,
        dtype: ScalarType::I8,
        expr: None,
        sources: Default::default(),
        base: TemplateOffsetBase::Document,
        scale: 1,
        add: 0,
    });
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.at_from.as_mut().unwrap().dtype = ScalarType::U8;
    field.at_from.as_mut().unwrap().at = u64::MAX;
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.at_from.as_mut().unwrap().at = 0;
    let compiled = compile_template(template(vec![field])).unwrap();
    let missing =
        parse_document_with_template(&document(vec![]), &compiled, ParseLimits::default());
    assert_eq!(missing.fields[0].status, FieldStatus::Truncated);
    let limited = parse_document_with_template(
        &document(vec![1, 2, 3]),
        &compiled,
        ParseLimits {
            max_total_read: 1,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.fields[0].status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_total_read"))
    );

    let mut overflow = scalar("overflow", 1, ScalarType::U8);
    overflow.at_from = Some(TemplateOffsetSource {
        at: 0,
        dtype: ScalarType::U64le,
        expr: None,
        sources: Default::default(),
        base: TemplateOffsetBase::Document,
        scale: 1,
        add: 0,
    });
    let compiled = compile_template(template(vec![overflow])).unwrap();
    let analysis = parse_document_with_template(
        &document(u64::MAX.to_le_bytes().to_vec()),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].status, FieldStatus::Invalid);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("target offset overflow"))
    );
}

#[test]
fn conditional_fields_follow_unsigned_mask_and_report_unreadable_predicates() {
    let mut payload = scalar("payload", 1, ScalarType::U8);
    payload.when = Some(TemplateCondition {
        at: 0,
        dtype: ScalarType::U8,
        expr: None,
        sources: Default::default(),
        equals: 1,
        op: ComparisonOp::Eq,
        mask: Some(1),
    });
    let compiled =
        compile_template(template(vec![scalar("flags", 0, ScalarType::U8), payload])).unwrap();
    let legacy_condition = serde_json::to_value(compiled.document()).unwrap();
    assert!(legacy_condition["fields"][1]["when"].get("op").is_none());
    let present = parse_document_with_template(
        &document(vec![0b101, 42]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(present.fields.len(), 2);
    assert_eq!(present.fields[1].value, "42");
    let absent = parse_document_with_template(
        &document(vec![0b100, 42]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(absent.fields.len(), 1);
    assert_eq!(absent.status, FieldStatus::Complete);

    let unreadable =
        parse_document_with_template(&document(vec![]), &compiled, ParseLimits::default());
    assert_eq!(unreadable.fields[1].status, FieldStatus::Truncated);
    assert!(
        unreadable
            .diagnostics
            .iter()
            .any(|item| item.path == "payload")
    );

    let limited = parse_document_with_template(
        &document(vec![1, 42]),
        &compiled,
        ParseLimits {
            max_total_read: 1,
            ..ParseLimits::default()
        },
    );
    assert_eq!(limited.fields[1].status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_total_read"))
    );
}

#[test]
fn conditional_ordering_selects_versioned_fields_without_changing_legacy_equality() {
    let source = r#"{"schema_version":1,"id":"test.version","name":"Versioned","fields":[{"id":"version","name":"Version","at":0,"kind":{"type":"scalar","dtype":"u8"}},{"id":"old","name":"Old","at":1,"when":{"at":0,"dtype":"u8","equals":3,"op":"lt"},"kind":{"type":"scalar","dtype":"u8"}},{"id":"new","name":"New","at":1,"when":{"at":0,"dtype":"u8","equals":3,"op":"ge"},"kind":{"type":"scalar","dtype":"u8"}}]}"#;
    let compiled = load_template_json(source).unwrap();
    let old =
        parse_document_with_template(&document(vec![2, 0xAA]), &compiled, ParseLimits::default());
    let new =
        parse_document_with_template(&document(vec![3, 0xBB]), &compiled, ParseLimits::default());
    assert_eq!(
        old.fields
            .iter()
            .map(|field| field.path.as_str())
            .collect::<Vec<_>>(),
        ["version", "old"]
    );
    assert_eq!(
        new.fields
            .iter()
            .map(|field| field.path.as_str())
            .collect::<Vec<_>>(),
        ["version", "new"]
    );

    let encoded = serde_json::to_value(compiled.document()).unwrap();
    assert_eq!(encoded["fields"][1]["when"]["op"], "lt");
    assert!(
        serde_json::from_str::<TemplateDocument>(&source.replace("\"lt\"", "\"unsupported\""))
            .is_err()
    );
}

#[test]
fn ordered_condition_applies_mask_before_comparison() {
    let mut payload = scalar("payload", 1, ScalarType::U8);
    payload.when = Some(TemplateCondition {
        at: 0,
        dtype: ScalarType::U8,
        expr: None,
        sources: Default::default(),
        equals: 1,
        op: ComparisonOp::Gt,
        mask: Some(3),
    });
    let compiled = compile_template(template(vec![payload])).unwrap();
    let present = parse_document_with_template(
        &document(vec![0b1110, 0x42]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(present.fields[0].value, "66");
    let absent = parse_document_with_template(
        &document(vec![0b1101, 0x42]),
        &compiled,
        ParseLimits::default(),
    );
    assert!(absent.fields.is_empty());
}

#[test]
fn conditional_repeat_items_are_checked_independently() {
    let mut item = scalar("value", 1, ScalarType::U8);
    item.when = Some(TemplateCondition {
        at: 0,
        dtype: ScalarType::U8,
        expr: None,
        sources: Default::default(),
        equals: 1,
        op: ComparisonOp::Eq,
        mask: None,
    });
    let repeated = TemplateField {
        id: "items".into(),
        name: "Items".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 3,
            item: Box::new(item),
            stride: Some(2),
            count_from: None,
        },
    };
    let compiled = compile_template(template(vec![repeated])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![1, 0xA1, 0, 0xB2, 1, 0xC3]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].children.len(), 2);
    assert_eq!(analysis.fields[0].children[0].path, "items[0]");
    assert_eq!(analysis.fields[0].children[1].path, "items[2]");
    assert_eq!(analysis.fields[0].children[1].value, "195");
}

#[test]
fn condition_validation_rejects_non_unsigned_and_impossible_comparisons() {
    let mut field = scalar("conditional", 0, ScalarType::U8);
    field.when = Some(TemplateCondition {
        at: 0,
        dtype: ScalarType::I8,
        expr: None,
        sources: Default::default(),
        equals: 1,
        op: ComparisonOp::Eq,
        mask: None,
    });
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.when.as_mut().unwrap().dtype = ScalarType::U8;
    field.when.as_mut().unwrap().equals = 256;
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.when.as_mut().unwrap().equals = 2;
    field.when.as_mut().unwrap().mask = Some(1);
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.when.as_mut().unwrap().mask = Some(0);
    assert!(compile_template(template(vec![field.clone()])).is_err());
    field.when.as_mut().unwrap().mask = Some(3);
    field.when.as_mut().unwrap().at = u64::MAX;
    assert!(compile_template(template(vec![field])).is_err());
}

#[test]
fn decodes_all_scalar_types_and_reports_truncation() {
    let types = [
        ScalarType::U8,
        ScalarType::I8,
        ScalarType::U16le,
        ScalarType::U16be,
        ScalarType::I16le,
        ScalarType::I16be,
        ScalarType::U32le,
        ScalarType::U32be,
        ScalarType::I32le,
        ScalarType::I32be,
        ScalarType::U64le,
        ScalarType::U64be,
        ScalarType::I64le,
        ScalarType::I64be,
        ScalarType::F32le,
        ScalarType::F32be,
        ScalarType::F64le,
        ScalarType::F64be,
    ];
    let fields = types
        .iter()
        .enumerate()
        .map(|(index, dtype)| scalar(&format!("v{index}"), (index * 8) as u64, *dtype))
        .collect();
    let compiled = compile_template(template(fields)).unwrap();
    let mut data = vec![0_u8; 18 * 8];
    for chunk in data.chunks_mut(8) {
        chunk[..4].copy_from_slice(&1_f32.to_le_bytes());
    }
    let analysis = parse_document_with_template(&document(data), &compiled, ParseLimits::default());
    assert!(
        analysis
            .fields
            .iter()
            .all(|field| field.status == FieldStatus::Complete)
    );
    assert_eq!(analysis.fields[0].value, "0");
    assert_eq!(analysis.fields[14].value, "1");

    let truncated =
        parse_document_with_template(&document(vec![0; 1]), &compiled, ParseLimits::default());
    assert_eq!(truncated.status, FieldStatus::Truncated);
    assert!(!truncated.diagnostics.is_empty());
}

#[test]
fn nested_repeat_uses_relative_offsets_stable_paths_and_limits() {
    let item = TemplateField {
        id: "item".into(),
        name: "Item".into(),
        at: 1,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Struct {
            size: Some(2),
            fields: vec![scalar("value", 0, ScalarType::U16le)],
        },
    };
    let repeated = TemplateField {
        id: "items".into(),
        name: "Items".into(),
        at: 4,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 2,
            item: Box::new(item),
            stride: Some(4),
            count_from: None,
        },
    };
    let compiled = compile_template(template(vec![repeated])).unwrap();
    let mut data = vec![0; 12];
    data[5..7].copy_from_slice(&10_u16.to_le_bytes());
    data[9..11].copy_from_slice(&20_u16.to_le_bytes());
    let analysis = parse_document_with_template(&document(data), &compiled, ParseLimits::default());
    assert_eq!(analysis.fields[0].children[0].offset, 5);
    assert_eq!(analysis.fields[0].children[1].children[0].value, "20");
    assert_eq!(analysis.fields[0].children[1].path, "items[1]");
    assert_eq!(
        analysis.fields[0].children[1].children[0].path,
        "items[1].value"
    );

    let limits = ParseLimits {
        max_nodes: 2,
        ..ParseLimits::default()
    };
    let limited = parse_document_with_template(&document(vec![0; 12]), &compiled, limits);
    assert_eq!(limited.status, FieldStatus::Invalid);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_nodes"))
    );
}

#[test]
fn repeat_count_can_be_read_from_a_bounded_unsigned_header_field() {
    let repeated = TemplateField {
        id: "items".into(),
        name: "Items".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 4,
            item: Box::new(scalar("value", 1, ScalarType::U8)),
            stride: Some(2),
            count_from: Some(RepeatCountSource {
                at: 0,
                dtype: ScalarType::U8,
                field: None,
                members: Vec::new(),
                view_length: false,
                base: Default::default(),
                expr: None,
                sources: Default::default(),
                scale: 1,
                add: 0,
            }),
        },
    };
    let compiled = compile_template(template(vec![repeated])).unwrap();
    let analysis = parse_document_with_template(
        &document(vec![2, 0xA1, 0, 0xB2, 0, 0]),
        &compiled,
        ParseLimits::default(),
    );
    assert_eq!(analysis.fields[0].value, "2");
    assert_eq!(analysis.fields[0].children.len(), 2);
    assert_eq!(analysis.fields[0].children[1].value, "178");
    assert!(analysis.diagnostics.is_empty());

    let invalid = TemplateField {
        id: "bad".into(),
        name: "Bad".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 2,
            item: Box::new(scalar("value", 0, ScalarType::U8)),
            stride: Some(1),
            count_from: Some(RepeatCountSource {
                at: 0,
                dtype: ScalarType::I8,
                field: None,
                members: Vec::new(),
                view_length: false,
                base: Default::default(),
                expr: None,
                sources: Default::default(),
                scale: 1,
                add: 0,
            }),
        },
    };
    assert!(compile_template(template(vec![invalid])).is_err());
}

#[test]
fn matcher_supports_case_insensitive_extension_magic_and_declaration_order() {
    let mut source = template(vec![scalar("v", 0, ScalarType::U8)]);
    source.matchers = vec![
        TemplateMatcher::Extension {
            extension: ".BIN".into(),
        },
        TemplateMatcher::Magic {
            offset: 1,
            hex: "A0ff".into(),
        },
    ];
    let compiled = compile_template(source).unwrap();
    let doc = document(vec![0, 0xA0, 0xFF]);
    assert!(match_template(
        &doc,
        Some(Path::new("sample.bin")),
        &compiled
    ));
    assert!(match_template(&doc, None, &compiled));
    assert!(match_template(&doc.snapshot(), None, &compiled));
    assert!(!match_template(
        &document(vec![0]),
        Some(Path::new("sample.txt")),
        &compiled
    ));
    assert!(load_template_json(r#"{"schema_version":1,"id":"x","name":"x","matchers":[{"type":"magic","offset":0,"hex":"0"}],"fields":[]}"#).is_err());
}

#[test]
fn matcher_rejects_partial_view_signature_instead_of_filling_zeroes() {
    struct PartialView(SourceId);
    impl ByteView for PartialView {
        fn len(&self) -> u64 {
            2
        }
        fn revision(&self) -> u64 {
            0
        }
        fn source_id(&self) -> SourceId {
            self.0
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
            if output.is_empty() {
                return Ok(0);
            }
            output[0] = 0xAB;
            Ok(1)
        }
    }
    let mut source = template(Vec::new());
    source.matchers = vec![TemplateMatcher::Magic {
        offset: 0,
        hex: "AB00".into(),
    }];
    let compiled = compile_template(source).unwrap();
    assert!(!match_template(
        &PartialView(SourceId::new()),
        None,
        &compiled
    ));
}

#[test]
fn deepest_field_prefers_declaration_order_and_descends() {
    let nested = TemplateField {
        id: "first".into(),
        name: "First".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Struct {
            size: Some(4),
            fields: vec![scalar("leaf", 1, ScalarType::U8)],
        },
    };
    let compiled =
        compile_template(template(vec![nested, scalar("second", 1, ScalarType::U8)])).unwrap();
    let analysis =
        parse_document_with_template(&document(vec![0; 4]), &compiled, ParseLimits::default());
    let (field, path) = deepest_field_at(&analysis.fields, 1).unwrap();
    assert_eq!(field.name, "leaf");
    assert_eq!(path, "first.leaf");
}

#[test]
fn rejects_huge_lengths_repeat_and_offset_overflow() {
    let huge = TemplateField {
        id: "huge".into(),
        name: "Huge".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length: u64::MAX,
            display: BytesDisplay::Hex,
            length_from: None,
        },
    };
    assert!(compile_template(template(vec![huge])).is_err());

    let repeat = TemplateField {
        id: "many".into(),
        name: "Many".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 10_001,
            item: Box::new(scalar("item", 0, ScalarType::U8)),
            stride: Some(1),
            count_from: None,
        },
    };
    assert!(compile_template(template(vec![repeat])).is_err());
    let expanded = TemplateField {
        id: "many".into(),
        name: "Many".into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Repeat {
            count: 10_000,
            item: Box::new(TemplateField {
                id: "item".into(),
                name: "Item".into(),
                at: 0,
                at_from: None,
                description: None,
                presentation: None,
                enum_values: Default::default(),
                when: None,
                kind: TemplateFieldKind::Struct {
                    size: Some(1),
                    fields: vec![
                        scalar("value", 0, ScalarType::U8),
                        scalar("other", 0, ScalarType::U8),
                    ],
                },
            }),
            stride: Some(1),
            count_from: None,
        },
    };
    assert!(compile_template(template(vec![expanded])).is_err());
    assert!(
        compile_template(template(vec![scalar(
            "overflow",
            u64::MAX,
            ScalarType::U64le
        )]))
        .is_err()
    );
}

#[test]
fn encodes_all_scalar_types_with_range_endian_and_finite_validation() {
    assert_eq!(encode_scalar_value(ScalarType::U8, "0xFF").unwrap(), [0xFF]);
    assert_eq!(encode_scalar_value(ScalarType::I8, "-128").unwrap(), [0x80]);
    assert_eq!(
        encode_scalar_value(ScalarType::U16le, "4660").unwrap(),
        [0x34, 0x12]
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U16be, "0x1234").unwrap(),
        [0x12, 0x34]
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I16le, "-2").unwrap(),
        (-2_i16).to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I16be, "-0x2").unwrap(),
        (-2_i16).to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U32le, "1").unwrap(),
        1_u32.to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U32be, "1").unwrap(),
        1_u32.to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I32le, "-1").unwrap(),
        (-1_i32).to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I32be, "-1").unwrap(),
        (-1_i32).to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U64le, "18446744073709551615").unwrap(),
        u64::MAX.to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::U64be, "1").unwrap(),
        1_u64.to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I64le, "-1").unwrap(),
        (-1_i64).to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::I64be, "-1").unwrap(),
        (-1_i64).to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::F32le, "1.5").unwrap(),
        1.5_f32.to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::F32be, "1.5").unwrap(),
        1.5_f32.to_be_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::F64le, "-2.25").unwrap(),
        (-2.25_f64).to_le_bytes()
    );
    assert_eq!(
        encode_scalar_value(ScalarType::F64be, "-2.25").unwrap(),
        (-2.25_f64).to_be_bytes()
    );
    assert!(encode_scalar_value(ScalarType::U8, "256").is_err());
    assert!(encode_scalar_value(ScalarType::I8, "-129").is_err());
    assert!(encode_scalar_value(ScalarType::F32le, "NaN").is_err());
    assert!(encode_scalar_value(ScalarType::F64be, "inf").is_err());
}

#[test]
fn encodes_fixed_length_hex_and_ascii_fields() {
    assert_eq!(
        encode_bytes_value(BytesDisplay::Hex, "0xDE AD\nBE EF", 4).unwrap(),
        [0xDE, 0xAD, 0xBE, 0xEF]
    );
    assert_eq!(
        encode_bytes_value(BytesDisplay::Ascii, "ABCD", 4).unwrap(),
        b"ABCD"
    );
    assert!(encode_bytes_value(BytesDisplay::Hex, "ABC", 2).is_err());
    assert!(encode_bytes_value(BytesDisplay::Hex, "00 GG", 2).is_err());
    assert!(encode_bytes_value(BytesDisplay::Hex, "00", 2).is_err());
    assert!(encode_bytes_value(BytesDisplay::Ascii, "abc", 4).is_err());
    assert!(encode_bytes_value(BytesDisplay::Ascii, "中", 3).is_err());
}
