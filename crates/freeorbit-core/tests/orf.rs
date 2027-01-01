use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use freeorbit_core::{
    ByteView, Document, DocumentError, MemorySource, OrfOptions, OrfScalarType, OrfValue,
    RangeInclusiveUsize, SourceId, scan_orf_document, scan_orf_with_progress,
};

fn document(bytes: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes)))
}

fn options(kind: OrfScalarType, len: u64) -> OrfOptions {
    OrfOptions {
        scalar_type: kind,
        range: 0..len,
        max_results: None,
        ..OrfOptions::default()
    }
}

#[test]
fn decodes_every_original_width_and_little_endian_type() {
    let cases = [
        (OrfScalarType::I8, vec![0xFE], OrfValue::Signed(-2)),
        (OrfScalarType::U8, vec![0xFE], OrfValue::Unsigned(254)),
        (OrfScalarType::I16Le, vec![0xFE, 0xFF], OrfValue::Signed(-2)),
        (
            OrfScalarType::U16Le,
            vec![0x34, 0x12],
            OrfValue::Unsigned(0x1234),
        ),
        (
            OrfScalarType::I32Le,
            (-2_i32).to_le_bytes().to_vec(),
            OrfValue::Signed(-2),
        ),
        (
            OrfScalarType::U32Le,
            0x1234_5678_u32.to_le_bytes().to_vec(),
            OrfValue::Unsigned(0x1234_5678),
        ),
        (
            OrfScalarType::I64Le,
            (-2_i64).to_le_bytes().to_vec(),
            OrfValue::Signed(-2),
        ),
        (
            OrfScalarType::U64Le,
            u64::MAX.to_le_bytes().to_vec(),
            OrfValue::Unsigned(u64::MAX),
        ),
        (
            OrfScalarType::F32Le,
            1.5_f32.to_le_bytes().to_vec(),
            OrfValue::Float(1.5),
        ),
        (
            OrfScalarType::F64Le,
            (-2.25_f64).to_le_bytes().to_vec(),
            OrfValue::Float(-2.25),
        ),
    ];
    for (kind, bytes, expected) in cases {
        let result = scan_orf_document(
            &document(bytes.clone()),
            &options(kind, bytes.len() as u64),
            None,
        )
        .unwrap();
        assert_eq!(result.matches[0].value, expected, "{kind:?}");
        assert_eq!(result.matches[0].bytes, bytes, "{kind:?}");
        assert_eq!(
            result.matches[0].hex,
            bytes
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>(),
            "{kind:?}"
        );
    }
}

#[test]
fn slides_by_one_and_groups_phase_from_absolute_offset() {
    let doc = document(vec![0, 1, 2, 3, 4]);
    let mut opts = options(OrfScalarType::U16Le, 5);
    opts.range = 1..5;
    let result = scan_orf_document(&doc, &opts, None).unwrap();
    assert_eq!(
        result
            .matches
            .iter()
            .map(|m| (m.offset, m.phase))
            .collect::<Vec<_>>(),
        vec![(1, 1), (2, 0), (3, 1)]
    );
}

#[test]
fn applies_inclusive_range_exclusions_decimal_and_value_search() {
    let bytes = [1.25_f32, 2.5, 3.75]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>();
    let mut opts = options(OrfScalarType::F32Le, bytes.len() as u64);
    opts.minimum = Some(1.25);
    opts.maximum = Some(3.75);
    opts.exclude_ranges = vec![(2.5, 2.5)];
    opts.decimal_places = Some(RangeInclusiveUsize {
        minimum: 2,
        maximum: 2,
    });
    opts.value_search = "1 25 | 9".into();
    let result = scan_orf_document(&document(bytes), &opts, None).unwrap();
    assert_eq!(
        result.matches.iter().map(|m| m.offset).collect::<Vec<_>>(),
        vec![0]
    );
}

#[test]
fn integer_exclusion_bounds_are_truncated_like_python_int() {
    let mut opts = options(OrfScalarType::U8, 3);
    opts.exclude_ranges = vec![(1.9, 2.9)];
    let result = scan_orf_document(&document(vec![1, 2, 3]), &opts, None).unwrap();
    assert_eq!(
        result.matches.iter().map(|m| m.offset).collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn discards_float_nan_and_infinities_before_filters() {
    let bytes = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect::<Vec<_>>();
    let mut opts = options(OrfScalarType::F64Le, bytes.len() as u64);
    opts.value_search = "inf | nan | 1.0".into();
    let result = scan_orf_document(&document(bytes), &opts, None).unwrap();
    assert!(
        result
            .matches
            .iter()
            .all(|m| matches!(m.value, OrfValue::Float(v) if v.is_finite()))
    );
    assert!(
        result
            .matches
            .iter()
            .all(|m| ![0, 8, 16].contains(&m.offset))
    );
    assert!(result.matches.iter().any(|m| m.offset == 24));
}

#[test]
fn scans_windows_crossing_document_chunks() {
    let mut bytes = vec![0_u8; 64 * 1024 + 8];
    bytes[64 * 1024 - 3..64 * 1024 + 5].copy_from_slice(&0x0123_4567_89AB_CDEF_u64.to_le_bytes());
    let mut opts = options(OrfScalarType::U64Le, bytes.len() as u64);
    opts.minimum = Some(0x0123_4567_89AB_CDEF_u64 as f64);
    opts.maximum = opts.minimum;
    let result = scan_orf_document(&document(bytes), &opts, None).unwrap();
    assert!(result.matches.iter().any(|m| m.offset == 64 * 1024 - 3));
}

#[test]
fn reports_truncation_and_atomic_cancellation() {
    let doc = document(vec![7; 16]);
    let mut opts = options(OrfScalarType::U8, 16);
    opts.max_results = Some(3);
    let result = scan_orf_document(&doc, &opts, None).unwrap();
    assert_eq!(result.matches.len(), 3);
    assert!(result.truncated);
    assert!(!result.cancelled);

    let cancellation = AtomicBool::new(true);
    let cancelled = scan_orf_document(&doc, &opts, Some(&cancellation)).unwrap();
    assert!(cancelled.cancelled);
    assert!(!cancelled.truncated);
    assert!(cancelled.matches.is_empty());
}

#[test]
fn snapshot_scan_keeps_original_bytes_after_editor_mutation() {
    let mut doc = document(vec![1, 2, 3, 4]);
    let snapshot = doc.snapshot();
    doc.overwrite(0, &[9]).unwrap();
    let result = scan_orf_document(&snapshot, &options(OrfScalarType::U8, 4), None).unwrap();
    assert_eq!(result.matches[0].value, OrfValue::Unsigned(1));
    assert_eq!(doc.read(0, 1).unwrap(), [9]);
}

struct VirtualView {
    len: u64,
    id: SourceId,
    largest_read: AtomicUsize,
    read_count: AtomicUsize,
}

impl ByteView for VirtualView {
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
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        if offset > self.len {
            return Err(DocumentError::OutOfBounds);
        }
        self.largest_read.fetch_max(output.len(), Ordering::Relaxed);
        self.read_count.fetch_add(1, Ordering::Relaxed);
        let len = (self.len - offset).min(output.len() as u64) as usize;
        output[..len].fill(1);
        Ok(len)
    }
}

#[test]
fn scans_above_4gib_with_bounded_reads_and_range_relative_progress() {
    let start = 5 * 1024 * 1024 * 1024 + 3;
    let end = start + 64 * 1024 + 3;
    let view = VirtualView {
        len: end,
        id: SourceId::new(),
        largest_read: AtomicUsize::new(0),
        read_count: AtomicUsize::new(0),
    };
    let opts = OrfOptions {
        range: start..end,
        minimum: Some(0.0),
        maximum: Some(0.0),
        max_results: None,
        ..Default::default()
    };
    let mut progress = Vec::new();
    let result = scan_orf_with_progress(&view, &opts, None, |done, total| {
        progress.push((done, total))
    })
    .unwrap();
    assert!(result.matches.is_empty());
    assert_eq!(view.largest_read.load(Ordering::Relaxed), 64 * 1024);
    assert_eq!(view.read_count.load(Ordering::Relaxed), 2);
    assert_eq!(
        progress,
        [
            (0, end - start),
            (64 * 1024, end - start),
            (end - start, end - start)
        ]
    );
    let opts = OrfOptions {
        range: start..start + 8,
        scalar_type: OrfScalarType::U64Le,
        ..Default::default()
    };
    let result = scan_orf_document(&view, &opts, None).unwrap();
    assert_eq!(result.matches[0].offset, start);
    assert_eq!(result.matches[0].phase, (start % 8) as usize);
}

#[test]
fn cancellation_after_chunk_preserves_marked_partial_matches() {
    let doc = document(vec![1; 64 * 1024 + 3]);
    let opts = options(OrfScalarType::U8, doc.len());
    let cancellation = AtomicBool::new(false);
    let result = scan_orf_with_progress(&doc.snapshot(), &opts, Some(&cancellation), |done, _| {
        if done >= 64 * 1024 {
            cancellation.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert!(result.cancelled);
    assert!(!result.truncated);
    assert_eq!(result.matches.len(), 64 * 1024);
}

#[test]
fn truncated_progress_does_not_claim_whole_range_finished() {
    let doc = document(vec![1; 100]);
    let opts = OrfOptions {
        range: 0..100,
        max_results: Some(3),
        ..Default::default()
    };
    let mut progress = Vec::new();
    let result = scan_orf_with_progress(&doc, &opts, None, |done, total| {
        progress.push((done, total))
    })
    .unwrap();
    assert!(result.truncated);
    assert_eq!(progress.last(), Some(&(3, 100)));
}
