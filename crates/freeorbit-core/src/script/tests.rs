use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use crate::{
    AddressSpace, ByteSource, ByteView, Document, DocumentError, MemorySource, RegionState,
    ScalarType, ScriptLimits, ScriptRequest, SessionCapabilities, SessionId, SessionKind,
    SessionMetadata, SourceCapabilities, SourceError, SourceId, SourceRegion,
    execute_script_request,
};

use super::*;

fn document() -> Document {
    Document::new(Arc::new(MemorySource::new((0_u8..16).collect())))
}

#[test]
fn bounded_script_request_loader_rejects_oversize_and_unknown_nested_limits() {
    let request = load_script_request_json(r#"{"source":"tell"}"#).unwrap();
    assert_eq!(request.source, "tell");
    assert!(matches!(
        load_script_request_json(&"x".repeat(MAX_SCRIPT_REQUEST_JSON_BYTES + 1)),
        Err(ScriptError::RequestLimit { .. })
    ));
    let long_source =
        serde_json::json!({"source": "x".repeat(ScriptLimits::default().source_bytes + 1)});
    assert!(matches!(
        load_script_request_json(&long_source.to_string()),
        Err(ScriptError::SourceLimit { .. })
    ));
    let unknown_limit = serde_json::json!({
        "source": "tell",
        "limits": {"source_bytes": 16, "statements": 1, "bytes_accessed": 1,
            "output_bytes": 16, "unbounded": true}
    });
    assert!(matches!(
        load_script_request_json(&unknown_limit.to_string()),
        Err(ScriptError::Json(_))
    ));
    assert!(matches!(
        load_script_request_json("{not json"),
        Err(ScriptError::Json(_))
    ));
}

fn metadata(document: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "sample.bin".into(),
        source_generation: document.source_generation(),
    }
}

struct GenerationSource {
    inner: MemorySource,
    generation: AtomicU64,
}

impl ByteSource for GenerationSource {
    fn id(&self) -> SourceId {
        self.inner.id()
    }

    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    fn capabilities(&self) -> SourceCapabilities {
        self.inner.capabilities()
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        self.inner.read_at(offset, output)
    }
}

struct RegionView {
    document: Document,
    regions: Vec<SourceRegion>,
}

struct CountedView {
    document: Document,
    total_read: AtomicUsize,
    max_request: AtomicUsize,
}

struct HoleView {
    document: Document,
    unreadable_at: u64,
}

impl ByteView for HoleView {
    fn len(&self) -> u64 {
        self.document.len()
    }
    fn revision(&self) -> u64 {
        self.document.revision()
    }
    fn source_id(&self) -> SourceId {
        self.document.source_id()
    }
    fn source_generation(&self) -> u64 {
        self.document.source_generation()
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        if offset <= self.unreadable_at
            && self.unreadable_at < offset.saturating_add(output.len() as u64)
        {
            return Err(DocumentError::OutOfBounds);
        }
        self.document.read_into(offset, output)
    }
}

impl ByteView for CountedView {
    fn len(&self) -> u64 {
        self.document.len()
    }

    fn revision(&self) -> u64 {
        self.document.revision()
    }

    fn source_id(&self) -> SourceId {
        self.document.source_id()
    }

    fn source_generation(&self) -> u64 {
        self.document.source_generation()
    }

    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.max_request.fetch_max(output.len(), Ordering::Relaxed);
        let read = self.document.read_into(offset, output)?;
        self.total_read.fetch_add(read, Ordering::Relaxed);
        Ok(read)
    }
}

impl ByteView for RegionView {
    fn len(&self) -> u64 {
        self.document.len()
    }

    fn revision(&self) -> u64 {
        self.document.revision()
    }

    fn source_id(&self) -> SourceId {
        self.document.source_id()
    }

    fn source_generation(&self) -> u64 {
        self.document.source_generation()
    }

    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.document.read_into(offset, output)
    }

    fn regions(&self) -> Vec<SourceRegion> {
        self.regions.clone()
    }
}

#[test]
fn host_region_capture_sorts_clips_and_reports_truncation() {
    let document = Document::new(Arc::new(MemorySource::new(vec![0; 5_000])));
    let mut regions = (0..5_000_u64)
        .rev()
        .map(|start| SourceRegion {
            start,
            len: 2,
            state: if start == 1 {
                RegionState::Unreadable
            } else {
                RegionState::Available
            },
            name: Some("R".repeat(300)),
        })
        .collect::<Vec<_>>();
    regions.push(SourceRegion {
        start: 5_000,
        len: 1,
        state: RegionState::Available,
        name: None,
    });
    let view = RegionView { document, regions };
    let environment = ScriptEnvironment::capture(
        &view,
        metadata(&view.document),
        ScriptPermissions {
            inspect_regions: true,
            ..ScriptPermissions::default()
        },
    );
    assert_eq!(environment.regions.len(), MAX_SCRIPT_REGIONS);
    assert!(environment.regions_truncated);
    assert_eq!(environment.regions[0].start, 0);
    assert_eq!(
        environment.regions[0].name.as_ref().unwrap().len(),
        MAX_SCRIPT_LABEL_CHARS
    );
    assert_eq!(environment.regions[4_095].start, 4_095);
    let request = ScriptRequest {
        modules: Default::default(),
        source: "region_count\nregion 1\nregion_at 4999".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    let output = execute_script_request_in_environment(&view, &request, &environment, None)
        .unwrap()
        .output;
    let lines = output.lines().collect::<Vec<_>>();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[0]).unwrap()["truncated"],
        true
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[1]).unwrap()["state"],
        "unreadable"
    );
    assert_eq!(lines[2], "null");
}

#[test]
fn host_context_exposes_bounded_metadata_and_regions_without_document_reads() {
    let document = document();
    let permissions = ScriptPermissions {
        read_bytes: false,
        inspect_session: true,
        inspect_regions: true,
        edit_overlay: false,
    };
    let environment = ScriptEnvironment::capture(&document, metadata(&document), permissions);
    let request = ScriptRequest {
            modules: Default::default(),
            source: "session\nregion_count\nregion 0\nregion_at 4\nregion_at 16\nlet count region_count\nlet length session_length".into(),
            initial_cursor: 0,
            limits: ScriptLimits::default(),
        };
    let plan = execute_script_request_in_environment(&document, &request, &environment, None)
        .unwrap()
        .plan();
    let lines = plan.output.lines().collect::<Vec<_>>();
    let session: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(session["metadata"]["kind"], "file");
    assert_eq!(session["metadata"]["display_name"], "sample.bin");
    assert_eq!(session["length"], 16);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[1]).unwrap()["count"],
        1
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[2]).unwrap()["start"],
        0
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(lines[3]).unwrap()["len"],
        16
    );
    assert_eq!(lines[4], "null");
    assert_eq!(plan.variables["count"], 1);
    assert_eq!(plan.variables["length"], 16);
    assert!(plan.edits.is_empty());
}

#[test]
fn host_context_denies_edits_and_queries_and_rejects_stale_or_spoofed_requests() {
    let mut document = document();
    let read_only = ScriptEnvironment::capture(
        &document,
        metadata(&document),
        ScriptPermissions {
            read_bytes: false,
            inspect_session: true,
            inspect_regions: false,
            edit_overlay: false,
        },
    );
    for (source, capability) in [
        ("write 0 FF", "edit_overlay"),
        ("region_count", "inspect_regions"),
        ("let count region_count", "inspect_regions"),
    ] {
        let request = ScriptRequest {
            modules: Default::default(),
            source: source.into(),
            initial_cursor: 0,
            limits: ScriptLimits::default(),
        };
        assert!(matches!(
            execute_script_request_in_environment(&document, &request, &read_only, None),
            Err(ScriptError::PermissionDenied { capability: denied, .. }) if denied == capability
        ));
    }
    let request = ScriptRequest {
        modules: Default::default(),
        source: "session".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    let no_metadata =
        ScriptEnvironment::capture(&document, metadata(&document), ScriptPermissions::default());
    assert!(matches!(
        execute_script_request_in_environment(&document, &request, &no_metadata, None),
        Err(ScriptError::PermissionDenied {
            capability: "inspect_session",
            ..
        })
    ));
    let request = ScriptRequest {
        modules: Default::default(),
        source: "let length session_length".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    assert!(matches!(
        execute_script_request_in_environment(&document, &request, &no_metadata, None),
        Err(ScriptError::PermissionDenied {
            capability: "inspect_session",
            ..
        })
    ));
    let request = ScriptRequest {
        modules: Default::default(),
        source: "session".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    assert!(
        serde_json::from_str::<ScriptRequest>(
            r#"{"source":"write 0 FF","permissions":{"edit_overlay":true}}"#
        )
        .is_err()
    );
    document.overwrite(0, &[0xAB]).unwrap();
    assert!(matches!(
        execute_script_request_in_environment(&document, &request, &read_only, None),
        Err(ScriptError::StaleDocument)
    ));
}

#[test]
fn host_context_requires_explicit_byte_read_permission_for_all_read_paths() {
    let document = document();
    let metadata_only = ScriptEnvironment::capture(
        &document,
        metadata(&document),
        ScriptPermissions {
            inspect_session: true,
            inspect_regions: true,
            ..ScriptPermissions::default()
        },
    );
    for source in [
        "read 0 1",
        "read_next 1",
        "read_ascii_next 1",
        "read_utf8_next 1",
        "read_utf16le_next 1",
        "publish_bytes bytes 0 1",
        "publish_bytes_next bytes 1",
        "publish_scalar value 0 u8",
        "publish_scalar_next value u8",
        "publish_ascii value 0 1",
        "publish_utf8_next value 1",
        "publish_utf16le value 0 1",
        "publish_ascii_z value 0 2",
        "publish_utf8_z_next value 2",
        "publish_utf16le_z_next value 2",
        "read_ascii_z 0 4",
        "read_ascii_z_next 4",
        "read_utf8_z_next 4",
        "read_utf16le_z 0 2",
        "read_utf16le_z_next 2",
        "read_u8",
        "read_u16be_at 0",
        "let value read_u8",
        "let value read_u16le_at 0",
        "find_range 0 1 00",
        "find_first_range 0 1 00",
        "assert 0 00",
    ] {
        let request = ScriptRequest {
            modules: Default::default(),
            source: source.into(),
            initial_cursor: 0,
            limits: ScriptLimits::default(),
        };
        assert!(
            matches!(
                execute_script_request_in_environment(&document, &request, &metadata_only, None),
                Err(ScriptError::PermissionDenied {
                    capability: "read_bytes",
                    ..
                })
            ),
            "{source}"
        );
    }
    let request = ScriptRequest {
        modules: Default::default(),
        source: "session\nregion_count\nif_eq 0 1\nread 0 1\nendif".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    assert!(
        execute_script_request_in_environment(&document, &request, &metadata_only, None).is_ok()
    );

    let write_only = ScriptEnvironment::capture(
        &document,
        metadata(&document),
        ScriptPermissions {
            edit_overlay: true,
            ..ScriptPermissions::default()
        },
    );
    for source in ["copy 1 0 1", "xor 0 1 01", "write 0 FF\nread 0 1"] {
        let request = ScriptRequest {
            modules: Default::default(),
            source: source.into(),
            initial_cursor: 0,
            limits: ScriptLimits::default(),
        };
        assert!(
            matches!(
                execute_script_request_in_environment(&document, &request, &write_only, None),
                Err(ScriptError::PermissionDenied {
                    capability: "read_bytes",
                    ..
                })
            ),
            "{source}"
        );
    }
    let request = ScriptRequest {
        modules: Default::default(),
        source: "write 0 FF".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    let plan = execute_script_request_in_environment(&document, &request, &write_only, None)
        .unwrap()
        .plan();
    assert_eq!(plan.edits[0].bytes, [0xFF]);
    assert_eq!(document.read(0, 1).unwrap(), [0]);
}

#[test]
fn variables_follow_a_header_pointer_and_restore_the_cursor() {
    let mut bytes = vec![0; 0x90];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    let document = Document::new(Arc::new(MemorySource::new(bytes)));
    let result = execute_script(&document,
            "assert 0 4D 5A\nseek 0x3c\nlet header read_u32le\nlet saved tell\nseek $header\nassert $header 50 45 00 00\nseek $saved\ntell",
            0, ScriptLimits::default(), None).unwrap();
    assert_eq!(result.cursor, 0x40);
    assert_eq!(result.output, "0x40");
    assert_eq!(result.variables["header"], 0x80);
    assert_eq!(result.variables["saved"], 0x40);
    assert!(result.planned_edits().is_empty());
}

#[test]
fn variables_work_in_edit_ranges_and_preserve_full_u64_precision() {
    let mut document = document();
    let result = execute_script(&document,
            "let offset 2\nlet size 2\nlet value 0xFF\nfill $offset $size $value\nassert $offset FF FF\nseek $offset\nlet loaded read_u16be\nlet copy $loaded\nskip -$size\nlet max 18446744073709551615\nlet size 1\nxor $offset $size 0xFF\nwrite $size BB\nread $offset $size",
            0, ScriptLimits::default(), None).unwrap();
    assert_eq!(result.variables["max"], u64::MAX);
    assert_eq!(result.variables["loaded"], 65535);
    assert_eq!(result.variables["copy"], 65535);
    assert_eq!(result.output, "00");
    assert_eq!(result.cursor, 2);
    apply_script_execution(&mut document, &result).unwrap();
    assert_eq!(document.read(1, 3).unwrap(), [0xBB, 0, 0xFF]);
    document.undo().unwrap();
    assert_eq!(document.read(1, 3).unwrap(), [1, 2, 3]);
}

#[test]
fn variables_are_local_and_obey_syntax_read_and_statement_limits() {
    let document = document();
    for source in ["let 1x 2", "let x", "seek $missing", "let x $x"] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    let typed = execute_script(
        &document,
        "let x -1\nlet ratio read_f32le",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(typed.values["x"], super::ScriptValue::Signed { value: -1 });
    assert!(matches!(
        typed.values["ratio"],
        super::ScriptValue::Float { .. }
    ));
    execute_script(&document, "let x 1", 0, ScriptLimits::default(), None).unwrap();
    assert!(execute_script(&document, "seek $x", 0, ScriptLimits::default(), None).is_err());
    let limits = ScriptLimits {
        bytes_accessed: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "let x read_u16le", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "let x read_u64le",
            15,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { .. })
    ));
    let limits = ScriptLimits {
        statements: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "let x 1\nlet y 2", 0, limits, None),
        Err(ScriptError::StatementLimit { .. })
    ));
}

#[test]
fn plans_reads_overlay_writes_and_commits_as_one_undo_step() {
    let mut document = document();
    let script = "write 0x2 AA BB\nxor 3 2 0xFF\nfill 8 2 0x44\nread 2 4\ncursor 9\nmessage done";
    let execution = execute_script(&document, script, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "AA 44 FB 05\ndone");
    assert_eq!(execution.cursor, 9);
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(
        document.read(0, 10).unwrap(),
        [0, 1, 0xAA, 0x44, 0xFB, 5, 6, 7, 0x44, 0x44]
    );
    assert!(document.can_undo());
    document.undo().unwrap();
    assert_eq!(
        document.read(0, 10).unwrap(),
        (0_u8..10).collect::<Vec<_>>()
    );
    assert!(!document.can_undo());
}

#[test]
fn script_execution_cannot_commit_to_a_different_document_with_matching_revision() {
    let first = document();
    let mut second = document();
    let execution = execute_script(&first, "write 0 FF", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(first.revision(), second.revision());
    assert_ne!(first.source_id(), second.source_id());
    assert!(matches!(
        apply_script_execution(&mut second, &execution),
        Err(ScriptError::StaleDocument)
    ));
    assert_eq!(second.read(0, 1).unwrap(), [0]);
}

#[test]
fn script_execution_cannot_cross_document_instances_sharing_a_source() {
    let source = Arc::new(MemorySource::new(vec![0; 4]));
    let mut first = Document::new(source.clone());
    let mut second = Document::new(source);
    first.overwrite(1, &[0xAA]).unwrap();
    second.overwrite(1, &[0xBB]).unwrap();
    let execution = execute_script(&first, "write 0 FF", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(first.revision(), second.revision());
    assert_eq!(first.source_id(), second.source_id());
    assert_eq!(first.len(), second.len());
    assert_ne!(first.instance_id(), second.instance_id());
    let environment =
        ScriptEnvironment::capture(&first, metadata(&first), ScriptPermissions::DESKTOP);
    let request = ScriptRequest {
        modules: Default::default(),
        source: "message ok".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    assert!(matches!(
        execute_script_request_in_environment(&second, &request, &environment, None),
        Err(ScriptError::StaleDocument)
    ));
    assert!(matches!(
        apply_script_execution(&mut second, &execution),
        Err(ScriptError::StaleDocument)
    ));
    assert_eq!(second.read(0, 2).unwrap(), [0, 0xBB]);
    apply_script_execution(&mut first, &execution).unwrap();
    assert_eq!(first.read(0, 2).unwrap(), [0xFF, 0xAA]);
}

#[test]
fn script_execution_rejects_changed_source_generation_without_an_edit() {
    let source = Arc::new(GenerationSource {
        inner: MemorySource::new(vec![0; 4]),
        generation: AtomicU64::new(1),
    });
    let mut document = Document::new(source.clone());
    let execution =
        execute_script(&document, "write 0 FF", 0, ScriptLimits::default(), None).unwrap();
    source.generation.store(2, Ordering::Relaxed);
    assert_eq!(document.revision(), execution.revision());
    assert!(matches!(
        apply_script_execution(&mut document, &execution),
        Err(ScriptError::StaleDocument)
    ));
    assert_eq!(document.read(0, 1).unwrap(), [0]);
}

#[test]
fn script_snapshot_keeps_its_document_binding_for_commit() {
    let mut document = document();
    let snapshot = document.snapshot();
    let execution =
        execute_script(&snapshot, "write 0 FF", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(
        execution.binding().document_instance_id,
        Some(document.instance_id())
    );
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(0, 1).unwrap(), [0xFF]);
}

#[test]
fn script_planning_rejects_source_generation_change_during_execution() {
    let source = Arc::new(GenerationSource {
        inner: MemorySource::new(vec![0; 4]),
        generation: AtomicU64::new(1),
    });
    let document = Document::new(source.clone());
    let result = execute_script_with_progress(
        &document,
        "read 0 1\nwrite 0 FF",
        0,
        ScriptLimits::default(),
        None,
        |completed, _| {
            if completed == 1 {
                source.generation.store(2, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ScriptError::StaleDocument)));
}

#[test]
fn text_reads_render_escaped_ascii_and_utf16_without_moving_cursor() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'O', b'K', b'\n', b'H', 0, b'i', 0, 0, 0,
    ])));
    let execution = execute_script(
        &document,
        "read_ascii 0 3\nread_utf16le 3 2",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "OK\\n\nHi");
    assert_eq!(execution.cursor, 0);
}

#[test]
fn fixed_length_next_reads_follow_cursor_and_observe_script_overlay() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'A', b'B', b'h', 0xC3, 0xA9, b'X', 0x3D, 0xD8, 0x00, 0xDE, 0x7F,
    ])));
    let execution = execute_script(
        &document,
        "write 0 43\nread_next 2\nread_utf8_next 3\nread_ascii_next 1\nread_utf16le_next 2\ntell\nread_u8",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "43 42\nhé\nX\n😀\n0xA\n0xA read_u8 127");
    assert_eq!(execution.cursor, 11);
}

#[test]
fn fixed_length_next_reads_validate_arity_bounds_and_access_budget() {
    let document = document();
    for source in ["read_next", "read_ascii_next 1 2", "read_utf16le_next 1 2"] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    assert!(matches!(
        execute_script(
            &document,
            "read_utf16le_next 2",
            14,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { .. })
    ));
    let limits = ScriptLimits {
        bytes_accessed: 2,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "read_next 2\nread_ascii_next 1", 0, limits, None),
        Err(ScriptError::AccessLimit { limit: 2 })
    ));
}

#[test]
fn fixed_length_reads_and_transforms_reject_partial_source_reads() {
    struct ShortView(Document);
    impl ByteView for ShortView {
        fn len(&self) -> u64 {
            16
        }
        fn revision(&self) -> u64 {
            self.0.revision()
        }
        fn source_id(&self) -> SourceId {
            self.0.source_id()
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
            if !output.is_empty() {
                output[0] = 0xAB;
                Ok(1)
            } else {
                Ok(0)
            }
        }
    }
    let view = ShortView(document());
    for source in [
        "read 0 2",
        "read_next 2",
        "read_ascii 0 2",
        "read_ascii_next 2",
        "read_utf8 0 2",
        "read_utf8_next 2",
        "read_utf16le 0 1",
        "read_utf16le_next 1",
        "copy 2 0 2",
        "xor 0 2 0xFF",
        "publish_bytes bytes 0 2",
        "publish_bytes_next bytes 2",
        "publish_scalar value 0 u16le",
        "publish_scalar_next value u16le",
    ] {
        assert!(
            matches!(
                execute_script(&view, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::IncompleteRead {
                    expected: 2,
                    actual: 1,
                    ..
                })
            ),
            "{source}"
        );
    }
}

#[test]
fn utf8_reads_preserve_invalid_bytes_as_escapes() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'h', 0xC3, 0xA9, 0xFF, b'!',
    ])));
    let execution =
        execute_script(&document, "read_utf8 0 5", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "hé\\xFF!");
}

#[test]
fn bounded_nul_terminated_reads_observe_overlay_and_reject_missing_terminators() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'A', b'B', b'C', 0, b'h', 0xC3, 0xA9, 0, b'X',
    ])));
    let execution = execute_script(
        &document,
        "write 1 5A\nread_ascii_z 0 4\nread_utf8_z 4 4",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "AZC\nhé");
    assert_eq!(execution.cursor, 0);
    assert!(matches!(
        execute_script(
            &document,
            "read_ascii_z 0 3",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::UnterminatedString {
            line: 1,
            offset: 0,
            limit: 3
        })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "read_utf8_z 0 0",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    let limits = ScriptLimits {
        bytes_accessed: 3,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "read_ascii_z 0 4", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn sequential_nul_reads_advance_past_terminators_and_charge_actual_chunks() {
    let view = CountedView {
        document: Document::new(Arc::new(MemorySource::new(vec![
            b'A', 0, b'h', 0xC3, 0xA9, 0, 0x7F,
        ]))),
        total_read: AtomicUsize::new(0),
        max_request: AtomicUsize::new(0),
    };
    let execution = execute_script(
        &view,
        "write 0 42\nread_ascii_z_next 16\nread_utf8_z_next 16\ntell\nread_u8",
        0,
        ScriptLimits {
            bytes_accessed: 8,
            ..ScriptLimits::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "B\nhé\n0x6\n0x6 read_u8 127");
    assert_eq!(execution.cursor, 7);
    assert_eq!(view.total_read.load(Ordering::Relaxed), 7);
    assert!(view.max_request.load(Ordering::Relaxed) <= 4);

    let short = document();
    let execution = execute_script(
        &short,
        "write 0 41\nwrite 1 00\nread_ascii_z 0 100",
        0,
        ScriptLimits {
            bytes_accessed: 4,
            ..ScriptLimits::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "A");
    assert_eq!(execution.cursor, 0);
    assert!(matches!(
        execute_script(
            &short,
            "write 0 41\nread_ascii_z_next 1",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::UnterminatedString { .. })
    ));
}

#[test]
fn sequential_nul_read_recovers_when_a_chunk_crosses_unreadable_bytes_after_nul() {
    let mut bytes = vec![b'A'; 9];
    bytes.extend([0, 0xFF]);
    let view = HoleView {
        document: Document::new(Arc::new(MemorySource::new(bytes))),
        unreadable_at: 10,
    };
    let execution = execute_script(
        &view,
        "read_ascii_z_next 11\ntell",
        0,
        ScriptLimits {
            bytes_accessed: 10,
            ..ScriptLimits::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "AAAAAAAAA\n0xA");
    assert_eq!(execution.cursor, 10);
}

#[test]
fn utf16le_nul_reads_observe_overlay_and_advance_by_code_units() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'A', 0, 0, 0, 0x3D, 0xD8, 0, 0xDE, 0, 0, 0x7F,
    ])));
    let execution = execute_script(
        &document,
        "write 0 00 01\nread_utf16le_z 0 3\nread_utf16le_z_next 3\nread_utf16le_z_next 3\ntell\nread_u8",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "Ā\nĀ\n😀\n0xA\n0xA read_u8 127");
    assert_eq!(execution.cursor, 11);

    let empty = execute_script(
        &document,
        "read_utf16le_z 2 1",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(empty.output, "");
    assert_eq!(empty.cursor, 0);
}

#[test]
fn utf16le_nul_reads_enforce_unit_bounds_budgets_and_eof() {
    let document = Document::new(Arc::new(MemorySource::new(vec![b'A', 0, 0, 0])));
    assert!(matches!(
        execute_script(
            &document,
            "read_utf16le_z 0 1",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::UnterminatedString { limit: 2, .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "read_utf16le_z 0 0",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "read_utf16le_z 0 18446744073709551615",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "read_utf16le_z_next 2",
            0,
            ScriptLimits {
                bytes_accessed: 3,
                ..ScriptLimits::default()
            },
            None
        ),
        Err(ScriptError::AccessLimit { .. })
    ));
    let truncated = Document::new(Arc::new(MemorySource::new(vec![b'A', 0, 0])));
    assert!(matches!(
        execute_script(
            &truncated,
            "read_utf16le_z 0 2",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::UnterminatedString { .. })
    ));
}

#[test]
fn utf16le_nul_scan_recovers_when_a_chunk_crosses_an_unreadable_following_unit() {
    let mut bytes = Vec::new();
    for _ in 0..5 {
        bytes.extend([b'A', 0]);
    }
    bytes.extend([0, 0, 0xFF, 0]);
    let view = HoleView {
        document: Document::new(Arc::new(MemorySource::new(bytes))),
        unreadable_at: 12,
    };
    let execution = execute_script(
        &view,
        "read_utf16le_z_next 7\ntell",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "AAAAA\n0xC");
    assert_eq!(execution.cursor, 12);
}

#[test]
fn conditional_blocks_choose_bounded_branches_and_preserve_atomic_edits() {
    let mut bytes = vec![0; 16];
    bytes[..2].copy_from_slice(&3_u16.to_le_bytes());
    bytes[2..4].copy_from_slice(&8_u16.to_le_bytes());
    bytes[8..11].copy_from_slice(b"ABC");
    let mut document = Document::new(Arc::new(MemorySource::new(bytes)));
    let source = "let size read_u16le\nlet payload read_u16le\nif_eq $size 0\nread 999 1\nelse\nif_ne $payload 0\nread $payload $size\nwrite 8 44 45 46\nendif\nendif";
    let execution = execute_script(&document, source, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "41 42 43");
    assert_eq!(execution.statements, 10);
    assert_eq!(execution.bytes_changed, 3);
    assert_eq!(document.read(8, 3).unwrap(), b"ABC");
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(8, 3).unwrap(), b"DEF");
    document.undo().unwrap();
    assert_eq!(document.read(8, 3).unwrap(), b"ABC");

    let request: ScriptRequest =
        serde_json::from_str(r#"{"source":"if_eq 0 0\nmessage yes\nelse\nmessage no\nendif"}"#)
            .unwrap();
    assert_eq!(
        execute_script_request(&document, &request, None)
            .unwrap()
            .plan()
            .output,
        "yes"
    );
}

#[test]
fn conditional_ordering_supports_thresholds_and_unsigned_maximum() {
    let document = document();
    let source = "if_lt 3 4\nmessage lt\nendif\nif_le 4 4\nmessage le\nendif\nif_gt 5 4\nmessage gt\nendif\nif_ge 4 4\nmessage ge\nendif\nif_ne 4 4\nmessage bad\nelse\nmessage equal\nendif\nif_lt 18446744073709551615 0\nmessage bad\nendif";
    let execution = execute_script(&document, source, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "lt\nle\ngt\nge\nequal");
    assert!(execution.planned_edits().is_empty());
}

#[test]
fn malformed_or_excessively_nested_conditionals_fail_without_a_plan() {
    let document = document();
    for source in [
        "else",
        "endif",
        "if_eq 1 1\nmessage hi",
        "if_eq 1 1\nelse\nelse\nendif",
        "if_ne 1 2\nendif extra",
    ] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    let nested = format!("{}{}", "if_eq 1 1\n".repeat(33), "endif\n".repeat(33));
    assert!(matches!(
        execute_script(&document, &nested, 0, ScriptLimits::default(), None),
        Err(ScriptError::Syntax { message, .. }) if message.contains("nesting")
    ));
    let limits = ScriptLimits {
        statements: 2,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "if_eq 0 1\nread 999 1\nendif", 0, limits, None),
        Err(ScriptError::StatementLimit { .. })
    ));
}

#[test]
fn bounded_repeat_uses_cursor_and_index_and_commits_one_undo_step() {
    let mut document = document();
    let script =
        "seek 0\nrepeat 3 index\nlet value read_u8\nwrite_u8 $index $value+10\nendrepeat\nread 0 3";
    let execution = execute_script(&document, script, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "0A 0B 0C");
    assert_eq!(execution.cursor, 3);
    assert_eq!(execution.variables.get("index"), Some(&2));
    assert_eq!(execution.planned_edits(), &[(0, vec![10, 11, 12])]);
    assert_eq!(document.read(0, 3).unwrap(), [0, 1, 2]);
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [10, 11, 12]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [0, 1, 2]);
}

#[test]
fn repeat_nests_with_conditions_and_skips_zero_or_inactive_blocks() {
    let document = document();
    let script = "repeat 2 row\nrepeat 3 column\nif_eq $column 1\nwrite_u8 $row*4+$column 0xFF\nelse\nwrite_u8 $row*4+$column $row*4+$column\nendif\nendrepeat\nendrepeat\nrepeat 0 skipped\nread 999 1\nendrepeat\nif_eq 0 1\nrepeat 2 unused\nwrite 0 AA\nendrepeat\nendif\nread 0 8";
    let execution = execute_script(&document, script, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "00 FF 02 03 04 FF 06 07");
    assert_eq!(execution.variables.get("row"), Some(&1));
    assert_eq!(execution.variables.get("column"), Some(&2));
    assert!(!execution.variables.contains_key("skipped"));
    assert!(!execution.variables.contains_key("unused"));
}

#[test]
fn break_exits_only_the_innermost_repeat_and_unwinds_its_conditions() {
    let source = "repeat 2 outer\nrepeat 4 inner\nif_eq $inner 1\nbreak\nendif\npublish item $outer*10+$inner\nendrepeat\npublish row $outer\nendrepeat";
    let execution = execute_script(&document(), source, 0, ScriptLimits::default(), None).unwrap();
    let values = execution
        .results
        .iter()
        .map(|result| &result.value)
        .collect::<Vec<_>>();
    assert_eq!(values.len(), 4);
    assert_eq!(execution.results[0].name, "item");
    assert_eq!(execution.results[1].name, "row");
    assert_eq!(execution.results[2].name, "item");
    assert_eq!(execution.results[3].name, "row");
    assert_eq!(execution.variables.get("outer"), Some(&1));
    assert_eq!(execution.variables.get("inner"), Some(&1));
}

#[test]
fn bounded_sentinel_scan_can_break_after_publishing_prior_bytes() {
    let source = "seek 1\nrepeat 256 index\nlet marker read_u8\nif_eq $marker 4\nbreak\nendif\npublish byte $marker\nendrepeat";
    let execution = execute_script(&document(), source, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.cursor, 5);
    assert_eq!(execution.results.len(), 3);
    assert_eq!(
        execution.results[0].value,
        ScriptResultValue::Unsigned { value: 1 }
    );
    assert_eq!(
        execution.results[2].value,
        ScriptResultValue::Unsigned { value: 3 }
    );
    assert_eq!(execution.variables.get("index"), Some(&3));
}

#[test]
fn continue_skips_to_the_next_iteration_without_leaking_conditional_state() {
    let mut document = document();
    let source =
        "repeat 5 index\nif_eq $index 2\ncontinue\nendif\nwrite_u8 $index $index+10\nendrepeat";
    let execution = execute_script(&document, source, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(
        execution.planned_edits(),
        &[(0, vec![10, 11]), (3, vec![13, 14])]
    );
    assert_eq!(execution.variables.get("index"), Some(&4));
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(0, 5).unwrap(), [10, 11, 2, 13, 14]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 5).unwrap(), [0, 1, 2, 3, 4]);
}

#[test]
fn break_and_continue_are_validated_and_still_obey_statement_limits() {
    let document = document();
    for source in [
        "break",
        "continue",
        "if_eq 0 1\nbreak\nendif",
        "repeat 2\nbreak extra\nendrepeat",
        "repeat 2\ncontinue extra\nendrepeat",
    ] {
        assert!(matches!(
            execute_script(&document, source, 0, ScriptLimits::default(), None),
            Err(ScriptError::Syntax { .. })
        ));
    }
    let source =
        "repeat 2 index\nif_eq 0 1\nbreak\ncontinue\nendif\npublish item $index\nendrepeat";
    let execution = execute_script(&document, source, 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.results.len(), 2);

    let limits = ScriptLimits {
        statements: 12,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(
            &document,
            "repeat 1000\ncontinue\nendrepeat",
            0,
            limits,
            None
        ),
        Err(ScriptError::StatementLimit { .. })
    ));
}

#[test]
fn repeat_rejects_malformed_blocks_and_cumulative_limits_without_committing() {
    let document = document();
    for source in [
        "endrepeat",
        "repeat 2\nmessage missing end",
        "repeat 1 3bad\nendrepeat",
        "repeat 1\nif_eq 1 1\nendrepeat\nendif",
        "if_eq 1 1\nrepeat 1\nendif\nendrepeat",
        "repeat 1\nelse\nendrepeat",
    ] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    let script = "write 0 AA\nrepeat 18446744073709551615 index\nxor 0 1 01\nendrepeat";
    assert!(matches!(
        execute_script(&document, script, 0, ScriptLimits::default(), None),
        Err(ScriptError::StatementLimit { .. })
    ));
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(!document.can_undo());

    let cancelled = AtomicBool::new(false);
    let result = execute_script_with_progress(
        &document,
        "repeat 1000\nmessage pass\nendrepeat",
        0,
        ScriptLimits::default(),
        Some(&cancelled),
        |done, _| {
            if done == 5 {
                cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert_eq!(document.read(0, 1).unwrap(), [0]);
}

#[test]
fn text_writes_encode_quoted_ascii_and_utf16_without_implicit_terminators() {
    let mut document = document();
    let execution = execute_script(
            &document,
            "write_ascii 0 \"Hi\\n\"\nwrite_utf16le 4 \"界🙂\"\nwrite_utf8 10 \"中\"\nread 0 10\nread 10 3",
            0,
            ScriptLimits::default(),
            None,
        )
        .unwrap();
    assert_eq!(execution.output, "48 69 0A 03 4C 75 3D D8 42 DE\nE4 B8 AD");
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(
        document.read(0, 13).unwrap(),
        [
            0x48, 0x69, 0x0A, 0x03, 0x4C, 0x75, 0x3D, 0xD8, 0x42, 0xDE, 0xE4, 0xB8, 0xAD,
        ]
    );
    assert!(matches!(
        execute_script(
            &document,
            "write_ascii 0 \"中文\"",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
}

#[test]
fn typed_integer_writes_encode_endianness_and_signed_ranges() {
    let mut document = document();
    let execution = execute_script(
            &document,
            "write_u16le 0 0x1234\nwrite_i16be 2 -2\nlet value 0xAABBCCDD\nwrite_u32be 4 $value\nread 0 8",
            0,
            ScriptLimits::default(),
            None,
        )
        .unwrap();
    assert_eq!(execution.output, "34 12 FF FE AA BB CC DD");
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(
        document.read(0, 8).unwrap(),
        [0x34, 0x12, 0xFF, 0xFE, 0xAA, 0xBB, 0xCC, 0xDD]
    );
    assert!(matches!(
        execute_script(
            &document,
            "write_i8 0 128",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
}

#[test]
fn copy_reads_the_script_overlay_and_obeys_double_access_budget() {
    let mut document = document();
    let execution = execute_script(
        &document,
        "write 2 AA BB\ncopy 8 2 2\nassert 8 AA BB",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(2, 2).unwrap(), [0xAA, 0xBB]);
    assert_eq!(document.read(8, 2).unwrap(), [0xAA, 0xBB]);

    let limits = ScriptLimits {
        bytes_accessed: 3,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "copy 8 2 2", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn progress_callback_reports_only_executable_statements() {
    let document = document();
    let mut progress = Vec::new();
    execute_script_with_progress(
        &document,
        "# comment\ntell\n\nmessage done",
        0,
        ScriptLimits::default(),
        None,
        |completed, total| progress.push((completed, total)),
    )
    .unwrap();
    assert_eq!(progress, [(1, 1_000), (2, 1_000)]);
}

#[test]
fn structured_request_and_plan_are_json_safe_and_bounded() {
    let request: ScriptRequest = serde_json::from_str(
            r#"{"source":"message ok","limits":{"source_bytes":999999,"statements":9999,"bytes_accessed":9999999,"output_bytes":9999999}}"#,
        )
        .unwrap();
    let execution = execute_script_request(&document(), &request, None).unwrap();
    let plan = execution.plan();
    assert_eq!(plan.output, "ok");
    assert_eq!(plan.statements, 1);
    assert!(plan.edits.is_empty());
    assert!(plan.binding.document_instance_id.is_some());
    let json = serde_json::to_value(&plan).unwrap();
    assert_eq!(json["revision"], plan.binding.revision);
    assert_eq!(json["source_id"], plan.binding.source_id);
    assert_eq!(json["length"], plan.binding.length);
    assert_eq!(plan, serde_json::from_value(json).unwrap());
    assert_eq!(
        request.limits.bounded().statements,
        ScriptLimits::default().statements
    );

    let request: ScriptRequest =
        serde_json::from_str(r#"{"source":"read_ascii_z 0 4","initial_cursor":0}"#).unwrap();
    let string_document = Document::new(Arc::new(MemorySource::new(b"OK\0!".to_vec())));
    let plan = execute_script_request(&string_document, &request, None)
        .unwrap()
        .plan();
    assert_eq!(plan.output, "OK");
    assert!(plan.edits.is_empty());
}

#[test]
fn published_results_keep_typed_ordered_values_and_observe_overlay() {
    let document = document();
    let execution = execute_script(
        &document,
        "let version read_u8\npublish version $version\npublish_text label \"Hello\\nWorld\"\nwrite 1 AA\npublish_bytes payload 0 3\nseek 1\npublish_bytes_next item 2\nrepeat 2 index\npublish index $index\nendrepeat",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert!(execution.output.is_empty());
    assert_eq!(execution.cursor, 3);
    assert_eq!(execution.results.len(), 6);
    assert_eq!(execution.results[0].name, "version");
    assert_eq!(
        execution.results[0].value,
        ScriptResultValue::Unsigned { value: 0 }
    );
    assert_eq!(
        execution.results[1].value,
        ScriptResultValue::Text {
            value: "Hello\nWorld".into()
        }
    );
    assert_eq!(
        execution.results[2].value,
        ScriptResultValue::Bytes {
            hex: "00AA02".into()
        }
    );
    assert_eq!(
        execution.results[2].range,
        Some(ScriptResultRange { offset: 0, size: 3 })
    );
    assert_eq!(
        execution.results[3].value,
        ScriptResultValue::Bytes { hex: "AA02".into() }
    );
    assert_eq!(
        execution.results[3].range,
        Some(ScriptResultRange { offset: 1, size: 2 })
    );
    assert_eq!(
        execution.results[4].value,
        ScriptResultValue::Unsigned { value: 0 }
    );
    assert_eq!(
        execution.results[5].value,
        ScriptResultValue::Unsigned { value: 1 }
    );
    assert_eq!(
        execution.plan(),
        serde_json::from_str::<ScriptPlan>(&serde_json::to_string(&execution.plan()).unwrap())
            .unwrap()
    );
    assert_eq!(document.read(1, 1).unwrap(), [1]);
}

#[test]
fn published_scalars_are_typed_located_and_cursor_aware() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        0x34, 0x12, 0xFF, 0xFF, 0x00, 0x00, 0xC0, 0x3F,
    ])));
    let execution = execute_script(
        &document,
        "write 0 78\npublish_scalar word 0 u16le\nseek 2\npublish_scalar_next signed i16be\npublish_scalar_next floating f32le",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 8);
    assert_eq!(execution.results.len(), 3);
    assert_eq!(
        execution.results[0].value,
        ScriptResultValue::Scalar {
            dtype: ScalarType::U16le,
            value: "4728".into()
        }
    );
    assert_eq!(
        execution.results[0].range,
        Some(ScriptResultRange { offset: 0, size: 2 })
    );
    assert_eq!(
        execution.results[1].value,
        ScriptResultValue::Scalar {
            dtype: ScalarType::I16be,
            value: "-1".into()
        }
    );
    assert_eq!(
        execution.results[1].range,
        Some(ScriptResultRange { offset: 2, size: 2 })
    );
    assert_eq!(
        execution.results[2].value,
        ScriptResultValue::Scalar {
            dtype: ScalarType::F32le,
            value: "1.5".into()
        }
    );
    assert_eq!(
        execution.results[2].range,
        Some(ScriptResultRange { offset: 4, size: 4 })
    );
    assert_eq!(
        execution.plan(),
        serde_json::from_str::<ScriptPlan>(&serde_json::to_string(&execution.plan()).unwrap())
            .unwrap()
    );
    assert!(matches!(
        execute_script(
            &document,
            "publish_scalar wrong 0 u24le",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
}

#[test]
fn published_text_reads_are_strict_located_and_cursor_aware() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        b'A', b'\n', 0xC3, 0xA9, 0x2B, 0x73, b'H', b'i', 0, 0xC3, 0xA9, 0, 0x2B, 0x73, 0, 0,
    ])));
    let execution = execute_script(
        &document,
        "write 0 42\npublish_ascii plain 0 2\npublish_utf8 unicode 2 2\npublish_utf16le wide 4 1\nseek 6\npublish_ascii_z_next name 8\npublish_utf8_z_next next 8\npublish_utf16le_z_next third 4",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert!(execution.output.is_empty());
    assert_eq!(execution.cursor, 16);
    assert_eq!(execution.results.len(), 6);
    let expected = [
        ("plain", "B\n", 0, 2),
        ("unicode", "é", 2, 2),
        ("wide", "猫", 4, 2),
        ("name", "Hi", 6, 3),
        ("next", "é", 9, 3),
        ("third", "猫", 12, 4),
    ];
    for (result, (name, value, offset, size)) in execution.results.iter().zip(expected) {
        assert_eq!(result.name, name);
        assert_eq!(
            result.value,
            ScriptResultValue::Text {
                value: value.into()
            }
        );
        assert_eq!(result.range, Some(ScriptResultRange { offset, size }));
    }
    assert_eq!(execution.plan().edits[0].bytes, vec![b'B']);
    assert_eq!(document.read(0, 1).unwrap(), [b'A']);
    assert_eq!(
        execution.plan(),
        serde_json::from_str::<ScriptPlan>(&serde_json::to_string(&execution.plan()).unwrap())
            .unwrap()
    );

    let alternate = execute_script(
        &document,
        "publish_ascii_next plain 2\npublish_utf8_next unicode 2\npublish_utf16le_next wide 1\npublish_ascii_z name 6 8\npublish_utf8_z next 9 8\npublish_utf16le_z third 12 4",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(alternate.cursor, 6);
    assert_eq!(alternate.results.len(), 6);
    assert_eq!(
        alternate.results[5].value,
        ScriptResultValue::Text {
            value: "猫".into()
        }
    );
    assert_eq!(
        alternate.results[5].range,
        Some(ScriptResultRange {
            offset: 12,
            size: 4
        })
    );
}

#[test]
fn published_text_rejects_bad_encodings_and_obeys_existing_budgets() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        0xFF, 0x00, 0x00, 0xD8, b'A', b'B', 0,
    ])));
    for (source, message) in [
        ("publish_ascii bad 0 1", "non-ASCII"),
        ("publish_utf8 bad 0 1", "invalid UTF-8"),
        ("publish_utf16le bad 2 1", "invalid UTF-16LE"),
    ] {
        assert!(matches!(
            execute_script(&document, source, 0, ScriptLimits::default(), None),
            Err(ScriptError::Syntax { message: actual, .. }) if actual.contains(message)
        ));
    }
    assert!(matches!(
        execute_script(
            &document,
            "publish_ascii_z no_terminator 4 2",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::UnterminatedString { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "publish_ascii_z empty 4 0",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "publish_ascii too_much 4 2",
            0,
            ScriptLimits {
                bytes_accessed: 1,
                ..ScriptLimits::default()
            },
            None
        ),
        Err(ScriptError::AccessLimit { limit: 1 })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "publish_ascii too_much 4 2",
            0,
            ScriptLimits {
                output_bytes: 2,
                ..ScriptLimits::default()
            },
            None
        ),
        Err(ScriptError::ResultBytesLimit { limit: 2 })
    ));
}

#[test]
fn published_results_enforce_name_count_size_and_read_budgets() {
    let document = document();
    assert!(matches!(
        execute_script(
            &document,
            "publish invalid-name 1",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            &format!("publish {} 1", "n".repeat(129)),
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::Syntax { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "repeat 257 i\npublish item $i\nendrepeat",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::ResultCountLimit {
            limit: MAX_SCRIPT_RESULTS
        })
    ));
    assert!(matches!(
        execute_script(
            &document,
            &format!(
                "repeat 100 i\npublish_text part \"{}\"\nendrepeat",
                "X".repeat(700)
            ),
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::ResultBytesLimit {
            limit: MAX_SCRIPT_RESULT_BYTES
        })
    ));
    let limits = ScriptLimits {
        bytes_accessed: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "publish_bytes bytes 0 2", 0, limits, None),
        Err(ScriptError::AccessLimit { limit: 1 })
    ));
    let limits = ScriptLimits {
        output_bytes: 64,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(
            &document,
            "publish_text label \"this result exceeds a small caller budget\"",
            0,
            limits,
            None
        ),
        Err(ScriptError::ResultBytesLimit { limit: 64 })
    ));
}

#[test]
fn find_commands_report_overlay_matches_and_charge_the_scan() {
    let document = document();
    let execution = execute_script(
        &document,
        "write 2 AA\nfind AA ??",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "0x2");

    let ascii = Document::new(Arc::new(MemorySource::new(b"ABC-ABC".to_vec())));
    let execution =
        execute_script(&ascii, "find_ascii ABC", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "0x0\n0x4");

    let limits = ScriptLimits {
        bytes_accessed: 15,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "find 00", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn ranged_find_uses_absolute_offsets_overlay_and_only_charges_selected_bytes() {
    let document = Document::new(Arc::new(MemorySource::new(b"ABC-ABC-ABC".to_vec())));
    let limits = ScriptLimits {
        bytes_accessed: 8,
        ..ScriptLimits::default()
    };
    let execution = execute_script(
        &document,
        "write 5 5A\nfind_ascii_range 4 4 AZC\nfind_range 4 4 41 5A 43",
        0,
        limits,
        None,
    );
    assert!(matches!(execution, Err(ScriptError::AccessLimit { .. })));

    let execution = execute_script(
        &document,
        "write 5 5A\nfind_ascii_range 4 4 AZC",
        0,
        limits,
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "0x4");
    let execution = execute_script(&document, "find_range 4 7 41 42 43", 0, limits, None).unwrap();
    assert_eq!(execution.output, "0x4\n0x8");
    assert!(matches!(
        execute_script(&document, "find_range 9 2 41 42 43", 0, limits, None),
        Ok(execution) if execution.output.is_empty()
    ));
    assert!(matches!(
        execute_script(&document, "find_range 10 2 41", 0, limits, None),
        Err(ScriptError::OutOfBounds { .. })
    ));
}

#[test]
fn first_find_moves_cursor_and_supports_overlay_ascii_and_ranges() {
    let document = Document::new(Arc::new(MemorySource::new(b"ABC-ABC-ABC".to_vec())));
    let execution = execute_script(
        &document,
        "write 5 5A\nfind_first_ascii AZC\nlet hit tell\nread_u8",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "0x4\n0x4 read_u8 65");
    assert_eq!(execution.cursor, 5);
    assert_eq!(execution.variables["hit"], 4);

    let execution = execute_script(
        &document,
        "find_first_range 4 7 41 42 43\nlet hit tell",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "0x4");
    assert_eq!(execution.variables["hit"], 4);

    let execution = execute_script(
        &document,
        "find_first_ascii_range 5 6 ABC",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 8);
    assert_eq!(execution.output, "0x8");
}

#[test]
fn first_find_failure_is_explicit_and_does_not_commit_prior_edits() {
    let document = document();
    let original = document.read(0, 16).unwrap();
    assert!(matches!(
        execute_script(
            &document,
            "write 0 FF\nfind_first_range 0 3 DE AD",
            0,
            ScriptLimits::default(),
            None,
        ),
        Err(ScriptError::SearchNotFound { line: 2 })
    ));
    assert_eq!(document.read(0, 16).unwrap(), original);
    assert!(!document.can_undo());

    let limits = ScriptLimits {
        bytes_accessed: 3,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "find_first 00", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
    assert!(matches!(
        execute_script(&document, "find_first_range 15 2 FF", 0, limits, None),
        Err(ScriptError::OutOfBounds { .. })
    ));
}

#[test]
fn script_search_streams_large_views_and_stops_at_budget_before_reading() {
    let mut bytes = vec![0_u8; 8 * 1024 * 1024];
    bytes[..2].copy_from_slice(&[0xA1, 0xB2]);
    let view = CountedView {
        document: Document::new(Arc::new(MemorySource::new(bytes))),
        total_read: AtomicUsize::new(0),
        max_request: AtomicUsize::new(0),
    };
    let execution =
        execute_script(&view, "find_first A1 B2", 0, ScriptLimits::default(), None).unwrap();
    assert_eq!(execution.output, "0x0");
    assert_eq!(view.total_read.load(Ordering::Relaxed), 64 * 1024);
    assert_eq!(view.max_request.load(Ordering::Relaxed), 64 * 1024);

    let before = view.total_read.load(Ordering::Relaxed);
    assert!(matches!(
        execute_script(&view, "find FF FF FF", 0, ScriptLimits::default(), None),
        Err(ScriptError::AccessLimit { limit: 1_048_576 })
    ));
    assert_eq!(view.total_read.load(Ordering::Relaxed) - before, 1_048_576);
}

#[test]
fn script_search_matches_across_chunks_after_overlay_write() {
    let mut bytes = vec![0_u8; 128 * 1024];
    bytes[65_534] = 0xAB;
    bytes[65_536] = 0xEF;
    let document = Document::new(Arc::new(MemorySource::new(bytes)));
    let execution = execute_script(
        &document,
        "write 65535 CD\nfind_first AB CD EF\nlet hit tell",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.output, "0xFFFE");
    assert_eq!(execution.variables["hit"], 65_534);
    assert_eq!(execution.planned_edits(), &[(65_535, vec![0xCD])]);
}

#[test]
fn assertions_guard_edits_and_observe_the_script_overlay() {
    let mut document = document();
    let before = document.read(0, 16).unwrap();
    let failed = execute_script(
        &document,
        "write 0 AA\nassert 0 AA FF\nwrite 2 BB",
        7,
        ScriptLimits::default(),
        None,
    );
    assert!(matches!(
        failed,
        Err(ScriptError::AssertionFailed {
            line: 2,
            offset: 1,
            expected: 0xFF,
            actual: 1
        })
    ));
    assert_eq!(document.read(0, 16).unwrap(), before);
    assert!(!document.can_undo());
    let execution = execute_script(
        &document,
        "assert 0 00 01\nwrite 0 AA BB\nassert 0 AA BB",
        7,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 7);
    assert!(execution.output.is_empty());
    apply_script_execution(&mut document, &execution).unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0xAA, 0xBB]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 16).unwrap(), before);
    assert!(!document.can_undo());
}

#[test]
fn assertion_syntax_bounds_and_cumulative_access_are_enforced() {
    let document = document();
    for source in ["assert 0", "assert 0 G1", "assert 0 A", "assert -1 AA"] {
        assert!(matches!(
            execute_script(&document, source, 0, ScriptLimits::default(), None),
            Err(ScriptError::Syntax { .. })
        ));
    }
    assert!(matches!(
        execute_script(
            &document,
            "assert 15 0F 10",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { .. })
    ));
    let limits = ScriptLimits {
        bytes_accessed: 3,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "assert 0 00 01\nassert 0 00 01", 0, limits, None),
        Err(ScriptError::AccessLimit { limit: 3 })
    ));
}

#[test]
fn assertion_rejects_short_reads_instead_of_matching_zero_padding() {
    struct ShortView(Document);
    impl ByteView for ShortView {
        fn len(&self) -> u64 {
            16
        }
        fn revision(&self) -> u64 {
            self.0.revision()
        }
        fn source_id(&self) -> crate::SourceId {
            self.0.source_id()
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _offset: u64, _output: &mut [u8]) -> Result<usize, DocumentError> {
            Ok(0)
        }
    }
    assert!(matches!(
        execute_script(
            &ShortView(document()),
            "assert 0 00",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::IncompleteRead {
            line: 1,
            offset: 0,
            expected: 1,
            actual: 0
        })
    ));
}

#[test]
fn errors_cancellation_and_limits_never_modify_the_document() {
    let document = document();
    let before = document.read(0, 16).unwrap();
    assert!(
        execute_script(
            &document,
            "write 0 AA\nunknown",
            0,
            ScriptLimits::default(),
            None
        )
        .is_err()
    );
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        execute_script(
            &document,
            "fill 0 1 1",
            0,
            ScriptLimits::default(),
            Some(&cancelled)
        ),
        Err(ScriptError::Cancelled)
    ));
    let limits = ScriptLimits {
        statements: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "message one\nmessage two", 0, limits, None),
        Err(ScriptError::StatementLimit { .. })
    ));
    assert_eq!(document.read(0, 16).unwrap(), before);
    assert!(!document.can_undo());
}

#[test]
fn supports_non_sequential_cursor_navigation_and_typed_reads() {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        0xAA, 0x01, 0x02, 0x80, 0x00, 0x00, 0x20, 0x40,
    ])));
    let execution = execute_script(
        &document,
        "seek 1\nread_u16le\nskip 1\ntell\nread_i32be",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 8);
    assert_eq!(
        execution.output,
        "0x1 read_u16le 513\n0x4\n0x4 read_i32be 8256"
    );
}

#[test]
fn align_advances_cursor_without_reading_and_rejects_unsafe_boundaries() {
    let document = document();
    let execution = execute_script(
        &document,
        "seek 3\nlet boundary 4\nalign $boundary\ntell\nalign 4\nread_u8",
        0,
        ScriptLimits {
            bytes_accessed: 1,
            ..ScriptLimits::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 5);
    assert_eq!(execution.output, "0x4\n0x4 read_u8 4");
    for source in ["align 0", "align 1", "align 3", "align 8192", "align 4 8"] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    assert!(matches!(
        execute_script(
            &document,
            "seek 15\nalign 32",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { line: 2 })
    ));
}

#[test]
fn absolute_typed_reads_preserve_cursor_and_observe_overlay() {
    let document = document();
    let execution = execute_script(
        &document,
        "seek 7\nlet base 1\nwrite_u16be $base+1 0x1234\nread_u16be_at $base+1\nlet value read_u16be_at $base+1\nread_i8_at 0\ntell",
        0,
        ScriptLimits::default(),
        None,
    )
    .unwrap();
    assert_eq!(execution.cursor, 7);
    assert_eq!(execution.variables["value"], 0x1234);
    assert_eq!(
        execution.output,
        "0x2 read_u16be_at 4660\n0x0 read_i8_at 0\n0x7"
    );
    assert_eq!(execution.edits, vec![(2, vec![0x12, 0x34])]);
}

#[test]
fn absolute_typed_reads_enforce_bounds_budgets_and_arity() {
    let document = document();
    for source in ["read_u16le_at 15", "let value read_u64le_at 12"] {
        assert!(matches!(
            execute_script(&document, source, 0, ScriptLimits::default(), None),
            Err(ScriptError::OutOfBounds { .. })
        ));
    }
    for source in [
        "read_u16le_at",
        "read_u16le_at 0 1",
        "let value read_u16le_at",
        "let value read_u16le_at 0 1",
        "let value read_u16le 0",
    ] {
        assert!(
            matches!(
                execute_script(&document, source, 0, ScriptLimits::default(), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    let limits = ScriptLimits {
        bytes_accessed: 1,
        ..ScriptLimits::default()
    };
    assert!(matches!(
        execute_script(&document, "read_u16le_at 0", 0, limits, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}

#[test]
fn cursor_navigation_rejects_signed_overflow_and_scalar_truncation() {
    let document = document();
    for argument in [
        "--1",
        "+-1",
        "-+1",
        "++1",
        "--170141183460469231731687303715884105728",
    ] {
        assert!(matches!(
            execute_script(
                &document,
                &format!("skip {argument}"),
                1,
                ScriptLimits::default(),
                None
            ),
            Err(ScriptError::Syntax { .. })
        ));
    }
    assert!(matches!(
        execute_script(
            &document,
            "skip 170141183460469231731687303715884105727",
            1,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { .. })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "seek 2\nskip -3",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { line: 2 })
    ));
    assert!(matches!(
        execute_script(
            &document,
            "seek 15\nread_u16le",
            0,
            ScriptLimits::default(),
            None
        ),
        Err(ScriptError::OutOfBounds { line: 2 })
    ));
}
