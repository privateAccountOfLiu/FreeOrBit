use std::sync::Arc;

use freeorbit_core::{
    AddressSpace, Document, MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES, MemorySource,
    STRUCTURED_ANALYSIS_VERSION, ScriptError, ScriptRequest, SessionCapabilities, SessionId,
    SessionKind, SessionMetadata, StructuredAnalysisError, StructuredAnalysisOperation,
    StructuredAnalysisRequest, StructuredAnalysisResult, execute_structured_analysis,
    load_structured_analysis_request_json,
};

fn document() -> Document {
    Document::new(Arc::new(MemorySource::new(
        b"FOBI\x01\x00\x00\x00".to_vec(),
    )))
}

fn metadata(document: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "sample.fob".into(),
        source_generation: document.source_generation(),
    }
}

#[test]
fn read_only_script_request_reports_values_without_an_edit_plan() {
    let document = document();
    let request = load_structured_analysis_request_json(
        r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"read 0 4\npublish_ascii label 0 4"}}}"#,
    )
    .unwrap();
    let result =
        execute_structured_analysis(&document, metadata(&document), &request, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = result else {
        panic!("expected script result");
    };
    assert!(plan.edits.is_empty());
    assert_eq!(plan.bytes_changed, 0);
    assert!(plan.output.contains("46 4F 42 49"));
    assert_eq!(plan.results[0].name, "label");
    assert_eq!(
        plan.results[0].value,
        freeorbit_core::ScriptResultValue::Text {
            value: "FOBI".into()
        }
    );
    assert_eq!(plan.results[0].range.unwrap().size, 4);

    let denied = load_structured_analysis_request_json(
        r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"write 0 FF"}}}"#,
    )
    .unwrap();
    assert!(matches!(
        execute_structured_analysis(&document, metadata(&document), &denied, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied {
                capability: "edit_overlay",
                ..
            }
        ))
    ));
    assert_eq!(document.read(0, 4).unwrap(), b"FOBI");
}

#[test]
fn transport_returns_programmable_structure_without_write_authority() {
    let document = document();
    let request = load_structured_analysis_request_json(
        r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"struct header\nfield_ascii magic 4\nfield version u32le\nendstruct"}}}"#,
    ).unwrap();
    let result =
        execute_structured_analysis(&document, metadata(&document), &request, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = result else {
        panic!("expected script plan")
    };
    assert!(plan.edits.is_empty());
    assert_eq!(plan.structure[0].children[0].value, "FOBI");
    assert_eq!(plan.structure[0].children[1].value, "1");
    assert!(!document.can_undo());
}

#[test]
fn template_request_uses_the_same_selected_view_without_built_in_format_logic() {
    let document = document();
    let template: serde_json::Value =
        serde_json::from_str(include_str!("../../../templates/example-header.json")).unwrap();
    let json = serde_json::json!({
        "version": STRUCTURED_ANALYSIS_VERSION,
        "operation": {"kind": "parse_template", "request": {"template": template}}
    });
    let request = load_structured_analysis_request_json(&json.to_string()).unwrap();
    let result =
        execute_structured_analysis(&document, metadata(&document), &request, None).unwrap();
    let StructuredAnalysisResult::Template(analysis) = result else {
        panic!("expected template result");
    };
    assert_eq!(analysis.fields[0].children[0].value, "FOBI");
}

#[test]
fn structured_clients_receive_typed_values_without_text_parsing_or_edit_authority() {
    let document = document();
    let request = load_structured_analysis_request_json(r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"let label read_ascii 0 4\nlet signed -2\nlet ratio 1.5\nlet raw read_bytes 0 2\npublish_value summary $label + text($signed)"}}}"#).unwrap();
    let result =
        execute_structured_analysis(&document, metadata(&document), &request, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = &result else {
        panic!("expected script plan")
    };
    assert_eq!(
        plan.values["label"],
        freeorbit_core::ScriptValue::Text {
            value: "FOBI".into()
        }
    );
    assert_eq!(
        plan.values["signed"],
        freeorbit_core::ScriptValue::Signed { value: -2 }
    );
    assert_eq!(
        plan.values["ratio"],
        freeorbit_core::ScriptValue::Float {
            value: "1.5".into()
        }
    );
    assert!(plan.edits.is_empty());
    let json = serde_json::to_value(&result).unwrap();
    assert_eq!(
        serde_json::from_value::<StructuredAnalysisResult>(json).unwrap(),
        result
    );
    for source in ["write_value_utf8 0 \"no\"", "write_f32le 0 1.5"] {
        let mut denied = request.clone();
        let StructuredAnalysisOperation::RunScript(request) = &mut denied.operation else {
            unreachable!()
        };
        request.source = source.into();
        assert!(matches!(
            execute_structured_analysis(&document, metadata(&document), &denied, None),
            Err(StructuredAnalysisError::Script(
                ScriptError::PermissionDenied {
                    capability: "edit_overlay",
                    ..
                }
            ))
        ));
    }
    assert!(!document.can_undo());
}

#[test]
fn version_unknown_fields_and_oversize_requests_are_rejected() {
    assert!(matches!(
        load_structured_analysis_request_json(
            &"x".repeat(MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES + 1)
        ),
        Err(StructuredAnalysisError::RequestLimit { .. })
    ));
    assert!(matches!(
        load_structured_analysis_request_json(
            r#"{"version":2,"operation":{"kind":"run_script","request":{"source":"tell"}}}"#
        ),
        Err(StructuredAnalysisError::Version(2))
    ));
    assert!(matches!(
        load_structured_analysis_request_json(
            r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"tell","permissions":{"edit_overlay":true}}}}"#
        ),
        Err(StructuredAnalysisError::Json(_))
    ));

    let document = document();
    let direct = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::RunScript(ScriptRequest {
            modules: Default::default(),
            source: "x".repeat(65 * 1024),
            initial_cursor: 0,
            limits: Default::default(),
        }),
    };
    assert!(matches!(
        execute_structured_analysis(&document, metadata(&document), &direct, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::SourceLimit { .. }
        ))
    ));
}

#[test]
fn integration_supports_functions_without_granting_edit_authority() {
    let document = document();
    let request=load_structured_analysis_request_json(r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"function read_header\npublish_scalar marker 0 u8\nreturn 4\nendfunction\ncall length read_header\npublish length $length"}}}"#).unwrap();
    let StructuredAnalysisResult::Script(plan) =
        execute_structured_analysis(&document, metadata(&document), &request, None).unwrap()
    else {
        panic!()
    };
    assert!(plan.edits.is_empty());
    assert_eq!(plan.variables["length"], 4);
    assert_eq!(plan.results.len(), 2);
    let request=load_structured_analysis_request_json(r#"{"version":1,"operation":{"kind":"run_script","request":{"source":"function mutate\nwrite 0 AA\nendfunction\ncall result mutate"}}}"#).unwrap();
    assert!(matches!(
        execute_structured_analysis(&document, metadata(&document), &request, None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied { .. }
        ))
    ));
}

#[test]
fn integration_forwards_template_cancellation_instead_of_returning_an_analysis() {
    let document = document();
    let template: serde_json::Value =
        serde_json::from_str(include_str!("../../../templates/example-header.json")).unwrap();
    let request=load_structured_analysis_request_json(&serde_json::json!({"version":1,"operation":{"kind":"parse_template","request":{"template":template}}}).to_string()).unwrap();
    let cancelled = std::sync::atomic::AtomicBool::new(true);
    assert!(matches!(
        execute_structured_analysis(&document, metadata(&document), &request, Some(&cancelled)),
        Err(StructuredAnalysisError::Template(
            freeorbit_core::TemplateError::Cancelled
        ))
    ));
}
