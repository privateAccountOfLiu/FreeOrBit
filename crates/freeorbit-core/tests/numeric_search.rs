use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use freeorbit_core::{
    ByteOrder, Document, MemorySource, NumericBound, NumericParseError, NumericSearchError,
    NumericSearchOptions, NumericType, parse_numeric_bound, scan_numeric_document,
    scan_numeric_with_progress,
};

fn document(bytes: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes)))
}

#[test]
fn snapshot_scan_is_stable_and_progress_uses_selected_range() {
    let mut doc = document(vec![0, 7, 7, 0]);
    let snapshot = doc.snapshot();
    doc.overwrite(1, &[0, 0]).unwrap();
    let options = NumericSearchOptions {
        range: 1..3,
        ..exact_options(4, NumericBound::Unsigned(7))
    };
    let mut progress = Vec::new();
    let result = scan_numeric_with_progress(
        &snapshot,
        NumericType::U8,
        ByteOrder::Little,
        &options,
        None,
        |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert_eq!(
        result.matches.iter().map(|m| m.offset).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(progress, vec![(0, 2), (2, 2)]);
}

#[test]
fn cancellation_from_progress_retains_partial_matches() {
    let doc = document(vec![7; 65537]);
    let cancellation = AtomicBool::new(false);
    let mut progress = Vec::new();
    let result = scan_numeric_with_progress(
        &doc.snapshot(),
        NumericType::U8,
        ByteOrder::Little,
        &exact_options(65537, NumericBound::Unsigned(7)),
        Some(&cancellation),
        |done, total| {
            progress.push((done, total));
            if done > 0 {
                cancellation.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(result.cancelled);
    assert_eq!(result.matches.len(), 65536);
    assert_eq!(progress.last(), Some(&(65536, 65537)));
}

#[test]
fn range_limit_does_not_report_complete_progress() {
    let doc = document(vec![7; 100]);
    let mut options = exact_options(100, NumericBound::Unsigned(7));
    options.max_results = Some(2);
    let mut progress = Vec::new();
    let result = scan_numeric_with_progress(
        &doc,
        NumericType::U8,
        ByteOrder::Little,
        &options,
        None,
        |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert!(result.truncated);
    assert_eq!(progress.last(), Some(&(2, 100)));
}

fn exact_options(len: usize, value: NumericBound) -> NumericSearchOptions {
    NumericSearchOptions {
        range: 0..len as u64,
        minimum: Some(value),
        maximum: Some(value),
        max_results: None,
    }
}

fn assert_decodes(kind: NumericType, order: ByteOrder, bytes: Vec<u8>, expected: NumericBound) {
    let result = scan_numeric_document(
        &document(bytes.clone()),
        kind,
        order,
        &exact_options(bytes.len(), expected),
        None,
    )
    .unwrap();
    assert_eq!(result.matches.len(), 1, "{kind:?} {order:?}");
    assert_eq!(result.matches[0].offset, 0);
    assert_eq!(result.matches[0].bytes, bytes);
    assert_eq!(result.matches[0].value, expected);
    assert_eq!(result.matches[0].display, expected_display(expected));
}

fn expected_display(value: NumericBound) -> String {
    match value {
        NumericBound::Signed(value) => value.to_string(),
        NumericBound::Unsigned(value) => value.to_string(),
        NumericBound::Float(value) => value.to_string(),
    }
}

#[test]
fn exposes_type_metadata() {
    let expected = [
        (NumericType::I8, 1, false, "i8"),
        (NumericType::U8, 1, false, "u8"),
        (NumericType::I16, 2, false, "i16"),
        (NumericType::U16, 2, false, "u16"),
        (NumericType::I32, 4, false, "i32"),
        (NumericType::U32, 4, false, "u32"),
        (NumericType::I64, 8, false, "i64"),
        (NumericType::U64, 8, false, "u64"),
        (NumericType::F32, 4, true, "f32"),
        (NumericType::F64, 8, true, "f64"),
    ];
    assert_eq!(NumericType::ALL.len(), expected.len());
    for (kind, width, is_float, name) in expected {
        assert_eq!(kind.width(), width);
        assert_eq!(kind.is_float(), is_float);
        assert_eq!(kind.name(), name);
    }
}

#[test]
fn decodes_every_type_in_both_byte_orders() {
    for order in [ByteOrder::Little, ByteOrder::Big] {
        assert_decodes(NumericType::I8, order, vec![0xFE], NumericBound::Signed(-2));
        assert_decodes(
            NumericType::U8,
            order,
            vec![0xFE],
            NumericBound::Unsigned(254),
        );

        let i16_bytes = match order {
            ByteOrder::Little => (-0x1234_i16).to_le_bytes(),
            ByteOrder::Big => (-0x1234_i16).to_be_bytes(),
        };
        assert_decodes(
            NumericType::I16,
            order,
            i16_bytes.to_vec(),
            NumericBound::Signed(-0x1234),
        );
        let u16_bytes = match order {
            ByteOrder::Little => 0xABCD_u16.to_le_bytes(),
            ByteOrder::Big => 0xABCD_u16.to_be_bytes(),
        };
        assert_decodes(
            NumericType::U16,
            order,
            u16_bytes.to_vec(),
            NumericBound::Unsigned(0xABCD),
        );

        let i32_bytes = match order {
            ByteOrder::Little => (-0x0123_4567_i32).to_le_bytes(),
            ByteOrder::Big => (-0x0123_4567_i32).to_be_bytes(),
        };
        assert_decodes(
            NumericType::I32,
            order,
            i32_bytes.to_vec(),
            NumericBound::Signed(-0x0123_4567),
        );
        let u32_bytes = match order {
            ByteOrder::Little => 0x89AB_CDEF_u32.to_le_bytes(),
            ByteOrder::Big => 0x89AB_CDEF_u32.to_be_bytes(),
        };
        assert_decodes(
            NumericType::U32,
            order,
            u32_bytes.to_vec(),
            NumericBound::Unsigned(0x89AB_CDEF),
        );

        let i64_value = i64::MIN + 123;
        let i64_bytes = match order {
            ByteOrder::Little => i64_value.to_le_bytes(),
            ByteOrder::Big => i64_value.to_be_bytes(),
        };
        assert_decodes(
            NumericType::I64,
            order,
            i64_bytes.to_vec(),
            NumericBound::Signed(i64_value),
        );
        let u64_value = u64::MAX - 123;
        let u64_bytes = match order {
            ByteOrder::Little => u64_value.to_le_bytes(),
            ByteOrder::Big => u64_value.to_be_bytes(),
        };
        assert_decodes(
            NumericType::U64,
            order,
            u64_bytes.to_vec(),
            NumericBound::Unsigned(u64_value),
        );

        let f32_bytes = match order {
            ByteOrder::Little => (-12.5_f32).to_le_bytes(),
            ByteOrder::Big => (-12.5_f32).to_be_bytes(),
        };
        assert_decodes(
            NumericType::F32,
            order,
            f32_bytes.to_vec(),
            NumericBound::Float(-12.5),
        );
        let f64_bytes = match order {
            ByteOrder::Little => 1.25e100_f64.to_le_bytes(),
            ByteOrder::Big => 1.25e100_f64.to_be_bytes(),
        };
        assert_decodes(
            NumericType::F64,
            order,
            f64_bytes.to_vec(),
            NumericBound::Float(1.25e100),
        );
    }
}

#[test]
fn compares_i64_and_u64_bounds_exactly_beyond_f64_precision() {
    let signed = (1_i64 << 53) + 1;
    let signed_bytes = [signed, signed + 1]
        .into_iter()
        .flat_map(i64::to_le_bytes)
        .collect::<Vec<_>>();
    let signed_result = scan_numeric_document(
        &document(signed_bytes.clone()),
        NumericType::I64,
        ByteOrder::Little,
        &exact_options(signed_bytes.len(), NumericBound::Signed(signed)),
        None,
    )
    .unwrap();
    assert_eq!(signed_result.matches.len(), 1);
    assert_eq!(signed_result.matches[0].offset, 0);

    let unsigned = (1_u64 << 63) + 1;
    let unsigned_bytes = [unsigned, unsigned + 1]
        .into_iter()
        .flat_map(u64::to_be_bytes)
        .collect::<Vec<_>>();
    let unsigned_result = scan_numeric_document(
        &document(unsigned_bytes.clone()),
        NumericType::U64,
        ByteOrder::Big,
        &exact_options(unsigned_bytes.len(), NumericBound::Unsigned(unsigned)),
        None,
    )
    .unwrap();
    assert_eq!(unsigned_result.matches.len(), 1);
    assert_eq!(unsigned_result.matches[0].offset, 0);
}

#[test]
fn bounds_are_inclusive_and_scan_slides_by_one() {
    let result = scan_numeric_document(
        &document(vec![0, 1, 2, 3]),
        NumericType::U16,
        ByteOrder::Big,
        &NumericSearchOptions {
            range: 0..4,
            minimum: Some(NumericBound::Unsigned(0x0001)),
            maximum: Some(NumericBound::Unsigned(0x0102)),
            max_results: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(
        result
            .matches
            .iter()
            .map(|item| (item.offset, item.value))
            .collect::<Vec<_>>(),
        vec![
            (0, NumericBound::Unsigned(0x0001)),
            (1, NumericBound::Unsigned(0x0102)),
        ]
    );
}

#[test]
fn respects_document_subrange_and_requires_complete_values() {
    let result = scan_numeric_document(
        &document(vec![0xFF, 0x12, 0x34, 0x56, 0xFF]),
        NumericType::U16,
        ByteOrder::Big,
        &NumericSearchOptions {
            range: 1..4,
            minimum: None,
            maximum: None,
            max_results: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(
        result
            .matches
            .iter()
            .map(|item| item.offset)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
}

#[test]
fn rejects_invalid_ranges_variants_bound_ranges_and_ordering() {
    let doc = document(vec![0; 8]);
    let reversed_start = 9;
    let reversed_end = 8;
    let error = scan_numeric_document(
        &doc,
        NumericType::U16,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: reversed_start..reversed_end,
            ..NumericSearchOptions::default()
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, NumericSearchError::InvalidRange));

    let error = scan_numeric_document(
        &doc,
        NumericType::U16,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..8,
            minimum: Some(NumericBound::Signed(0)),
            maximum: None,
            max_results: None,
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        NumericSearchError::InvalidBoundVariant {
            bound: "minimum",
            numeric_type: "u16"
        }
    ));

    let error = scan_numeric_document(
        &doc,
        NumericType::U8,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..8,
            minimum: None,
            maximum: Some(NumericBound::Unsigned(256)),
            max_results: None,
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, NumericSearchError::BoundOutOfRange { .. }));

    let error = scan_numeric_document(
        &doc,
        NumericType::I16,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..8,
            minimum: Some(NumericBound::Signed(2)),
            maximum: Some(NumericBound::Signed(1)),
            max_results: None,
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, NumericSearchError::MinimumExceedsMaximum));

    let error = scan_numeric_document(
        &doc,
        NumericType::F64,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..8,
            minimum: Some(NumericBound::Float(f64::NAN)),
            maximum: None,
            max_results: None,
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, NumericSearchError::NonFiniteBound { .. }));
}

#[test]
fn excludes_nan_and_infinities() {
    for order in [ByteOrder::Little, ByteOrder::Big] {
        let bytes = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY]
            .into_iter()
            .flat_map(|value| match order {
                ByteOrder::Little => value.to_le_bytes(),
                ByteOrder::Big => value.to_be_bytes(),
            })
            .collect::<Vec<_>>();
        let result = scan_numeric_document(
            &document(bytes.clone()),
            NumericType::F64,
            order,
            &NumericSearchOptions {
                range: 0..bytes.len() as u64,
                minimum: None,
                maximum: None,
                max_results: None,
            },
            None,
        )
        .unwrap();
        assert!(
            result
                .matches
                .iter()
                .all(|item| matches!(item.value, NumericBound::Float(value) if value.is_finite()))
        );
        assert!(
            result
                .matches
                .iter()
                .all(|item| ![0, 8, 16].contains(&item.offset))
        );
    }
}

#[test]
fn finds_value_crossing_stream_chunk_boundary() {
    let expected_offset = 64 * 1024 - 3;
    let expected = 0xFEDC_BA98_7654_3210_u64;
    let mut bytes = vec![0; 64 * 1024 + 8];
    bytes[expected_offset..expected_offset + 8].copy_from_slice(&expected.to_be_bytes());
    let result = scan_numeric_document(
        &document(bytes.clone()),
        NumericType::U64,
        ByteOrder::Big,
        &exact_options(bytes.len(), NumericBound::Unsigned(expected)),
        None,
    )
    .unwrap();
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].offset, expected_offset as u64);
}

#[test]
fn limits_results_like_pattern_search_and_observes_cancellation() {
    let doc = document(vec![7; 4]);
    let result = scan_numeric_document(
        &doc,
        NumericType::U8,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..4,
            minimum: Some(NumericBound::Unsigned(7)),
            maximum: Some(NumericBound::Unsigned(7)),
            max_results: Some(2),
        },
        None,
    )
    .unwrap();
    assert_eq!(result.matches.len(), 2);
    assert!(result.truncated);
    assert!(!result.cancelled);

    let exactly_two = scan_numeric_document(
        &document(vec![7; 2]),
        NumericType::U8,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..2,
            minimum: Some(NumericBound::Unsigned(7)),
            maximum: Some(NumericBound::Unsigned(7)),
            max_results: Some(2),
        },
        None,
    )
    .unwrap();
    assert!(!exactly_two.truncated);

    let cancellation = AtomicBool::new(true);
    let cancelled = scan_numeric_document(
        &doc,
        NumericType::U8,
        ByteOrder::Little,
        &NumericSearchOptions {
            range: 0..4,
            ..NumericSearchOptions::default()
        },
        Some(&cancellation),
    )
    .unwrap();
    assert!(cancelled.cancelled);
    assert!(!cancelled.truncated);
    assert!(cancelled.matches.is_empty());
}

#[test]
fn parses_integer_signs_prefixes_and_exact_extremes() {
    assert_eq!(
        parse_numeric_bound("+127", NumericType::I8),
        Ok(NumericBound::Signed(127))
    );
    assert_eq!(
        parse_numeric_bound("-0x80", NumericType::I8),
        Ok(NumericBound::Signed(-128))
    );
    assert_eq!(
        parse_numeric_bound("0o177777", NumericType::U16),
        Ok(NumericBound::Unsigned(u16::MAX as u64))
    );
    assert_eq!(
        parse_numeric_bound("+0b1010", NumericType::U8),
        Ok(NumericBound::Unsigned(10))
    );
    assert_eq!(
        parse_numeric_bound("-9223372036854775808", NumericType::I64),
        Ok(NumericBound::Signed(i64::MIN))
    );
    assert_eq!(
        parse_numeric_bound("18446744073709551615", NumericType::U64),
        Ok(NumericBound::Unsigned(u64::MAX))
    );
}

#[test]
fn parses_floats_and_rejects_empty_invalid_nonfinite_and_overflow() {
    assert_eq!(
        parse_numeric_bound(" -1.25e+3 ", NumericType::F64),
        Ok(NumericBound::Float(-1250.0))
    );
    assert_eq!(
        parse_numeric_bound("", NumericType::U8),
        Err(NumericParseError::Empty)
    );
    assert!(matches!(
        parse_numeric_bound("12junk", NumericType::I32),
        Err(NumericParseError::Invalid { .. })
    ));
    assert!(matches!(
        parse_numeric_bound("256", NumericType::U8),
        Err(NumericParseError::OutOfRange { .. })
    ));
    assert!(matches!(
        parse_numeric_bound("-1", NumericType::U64),
        Err(NumericParseError::OutOfRange { .. })
    ));
    assert_eq!(
        parse_numeric_bound("NaN", NumericType::F64),
        Err(NumericParseError::NonFinite)
    );
    assert_eq!(
        parse_numeric_bound("inf", NumericType::F64),
        Err(NumericParseError::NonFinite)
    );
    assert!(matches!(
        parse_numeric_bound("3.5e38", NumericType::F32),
        Err(NumericParseError::OutOfRange { .. })
    ));
}
