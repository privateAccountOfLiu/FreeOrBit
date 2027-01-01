use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use freeorbit_core::{
    CompareOptions, DifferenceKind, DifferenceRange, Document, MemorySource, compare_documents,
    compare_with_progress,
};

fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}

fn compare(left: &Document, right: &Document) -> Vec<DifferenceRange> {
    compare_documents(left, right, CompareOptions::default(), None)
        .unwrap()
        .ranges
}

#[test]
fn identical_documents_have_one_equal_range() {
    let left = document(b"identical");
    let right = document(b"identical");

    assert_eq!(
        compare(&left, &right),
        vec![DifferenceRange {
            left: 0..9,
            right: 0..9,
            kind: DifferenceKind::Equal,
        }]
    );
}

#[test]
fn consecutive_modified_bytes_are_one_range() {
    let left = document(b"abcDEFghi");
    let right = document(b"abcXYZghi");

    assert_eq!(
        compare(&left, &right),
        vec![
            DifferenceRange {
                left: 0..3,
                right: 0..3,
                kind: DifferenceKind::Equal,
            },
            DifferenceRange {
                left: 3..6,
                right: 3..6,
                kind: DifferenceKind::Modified,
            },
            DifferenceRange {
                left: 6..9,
                right: 6..9,
                kind: DifferenceKind::Equal,
            },
        ]
    );
}

#[test]
fn length_difference_is_reported_on_the_longer_side() {
    let short = document(b"abc");
    let long = document(b"abcde");

    assert_eq!(
        compare(&short, &long),
        vec![
            DifferenceRange {
                left: 0..3,
                right: 0..3,
                kind: DifferenceKind::Equal,
            },
            DifferenceRange {
                left: 3..3,
                right: 3..5,
                kind: DifferenceKind::RightOnly,
            },
        ]
    );
    assert_eq!(
        compare(&long, &short)[1],
        DifferenceRange {
            left: 3..5,
            right: 3..3,
            kind: DifferenceKind::LeftOnly,
        }
    );
}

#[test]
fn modified_range_is_merged_across_chunk_boundary() {
    let mut left = vec![0_u8; 64 * 1024 + 16];
    let mut right = left.clone();
    left[64 * 1024 - 2..64 * 1024 + 2].fill(1);
    right[64 * 1024 - 2..64 * 1024 + 2].fill(2);

    let ranges = compare(&document(&left), &document(&right));

    assert_eq!(ranges.len(), 3);
    assert_eq!(ranges[1].left, 65_534..65_538);
    assert_eq!(ranges[1].kind, DifferenceKind::Modified);
}

#[test]
fn max_ranges_stops_before_the_next_range() {
    let left = document(b"abcXdef");
    let right = document(b"abcYdef");

    let result = compare_documents(
        &left,
        &right,
        CompareOptions {
            max_ranges: Some(2),
        },
        None,
    )
    .unwrap();

    assert_eq!(result.ranges.len(), 2);
    assert!(result.truncated);
    assert!(!result.cancelled);
}

#[test]
fn preset_cancellation_returns_cancelled_result() {
    let left = document(b"abc");
    let right = document(b"abc");
    let cancellation = AtomicBool::new(true);

    let result = compare_documents(
        &left,
        &right,
        CompareOptions::default(),
        Some(&cancellation),
    )
    .unwrap();

    assert!(result.ranges.is_empty());
    assert!(!result.truncated);
    assert!(result.cancelled);
}

#[test]
fn compares_edited_logical_documents() {
    let mut left = document(b"header-body-tail");
    let mut right = document(b"header-body-tail");
    left.replace(7, 4, b"DATA").unwrap();
    right.replace(7, 4, b"CODE").unwrap();

    assert_eq!(
        compare(&left, &right),
        vec![
            DifferenceRange {
                left: 0..7,
                right: 0..7,
                kind: DifferenceKind::Equal,
            },
            DifferenceRange {
                left: 7..11,
                right: 7..11,
                kind: DifferenceKind::Modified,
            },
            DifferenceRange {
                left: 11..16,
                right: 11..16,
                kind: DifferenceKind::Equal,
            },
        ]
    );
}

#[test]
fn snapshot_comparison_does_not_follow_later_editor_changes() {
    let mut left = document(b"original");
    let right = document(b"original");
    let snapshot = left.snapshot();
    left.overwrite(0, b"X").unwrap();
    let result = compare_documents(
        &snapshot,
        &right.snapshot(),
        CompareOptions::default(),
        None,
    )
    .unwrap();
    assert_eq!(result.ranges.len(), 1);
    assert_eq!(result.ranges[0].kind, DifferenceKind::Equal);
}

#[test]
fn cancellation_from_progress_stops_at_chunk_boundary() {
    let doc = document(&vec![7; 64 * 1024 + 17]);
    let cancel = AtomicBool::new(false);
    let mut progress = Vec::new();
    let result = compare_with_progress(
        &doc.snapshot(),
        &doc.snapshot(),
        CompareOptions::default(),
        Some(&cancel),
        |done, total| {
            progress.push((done, total));
            if done > 0 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(result.cancelled);
    assert_eq!(result.ranges[0].left, 0..64 * 1024);
    assert_eq!(progress.last(), Some(&(64 * 1024, doc.len())));
}

#[test]
fn progress_accounts_for_length_tail_and_does_not_claim_truncated_completion() {
    let left = document(b"abcde");
    let right = document(b"aXc");
    let mut progress = Vec::new();
    let result = compare_with_progress(
        &left,
        &right,
        CompareOptions {
            max_ranges: Some(1),
        },
        None,
        |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert!(result.truncated);
    assert_eq!(progress.last(), Some(&(1, 5)));
    progress.clear();
    compare_with_progress(
        &left,
        &right,
        CompareOptions::default(),
        None,
        |done, total| progress.push((done, total)),
    )
    .unwrap();
    assert_eq!(progress.last(), Some(&(5, 5)));
}
