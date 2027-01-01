use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use freeorbit_core::{
    Document, MemorySource, ReplaceAllError, ReplaceAllOptions, SearchPattern, replace_all,
};

fn document(data: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(data.to_vec())))
}

fn replace(
    document: &mut Document,
    pattern: SearchPattern,
    replacement: &[u8],
) -> freeorbit_core::ReplaceAllResult {
    let range = 0..document.len();
    replace_all(
        document,
        &pattern,
        replacement,
        ReplaceAllOptions {
            range,
            max_replacements: None,
        },
        None,
    )
    .unwrap()
}

#[test]
fn replaces_ascii_and_hex_wildcard_patterns() {
    let mut ascii = document(b"one two one");
    let result = replace(&mut ascii, SearchPattern::ascii("one").unwrap(), b"ONE");
    assert_eq!(result.count, 2);
    assert_eq!(ascii.read(0, 32).unwrap(), b"ONE two ONE");

    let mut hex = document(&[0xAA, 0x10, 0xCC, 0xAA, 0xFF, 0xCC]);
    let result = replace(&mut hex, SearchPattern::hex("AA ?? CC").unwrap(), &[0x55]);
    assert_eq!(result.count, 2);
    assert_eq!(hex.read(0, 32).unwrap(), &[0x55, 0x55]);
}

#[test]
fn supports_equal_growing_shrinking_and_empty_replacements() {
    let cases: &[(&[u8], &[u8])] = &[(b"AB", b"AB"), (b"LONG", b"LONG"), (b"Z", b"Z"), (b"", b"")];

    for &(replacement, expected_middle) in cases {
        let mut document = document(b"a12b12c");
        let result = replace(
            &mut document,
            SearchPattern::ascii("12").unwrap(),
            replacement,
        );
        let mut expected = b"a".to_vec();
        expected.extend_from_slice(expected_middle);
        expected.push(b'b');
        expected.extend_from_slice(expected_middle);
        expected.push(b'c');

        assert_eq!(result.count, 2);
        assert_eq!(document.read(0, 64).unwrap(), expected);
    }
}

#[test]
fn zero_matches_does_not_create_history() {
    let mut document = document(b"unchanged");
    let result = replace(
        &mut document,
        SearchPattern::ascii("missing").unwrap(),
        b"replacement",
    );

    assert_eq!(result.count, 0);
    assert!(!result.truncated);
    assert!(!document.can_undo());
    assert_eq!(document.read(0, 32).unwrap(), b"unchanged");
}

#[test]
fn uses_leftmost_non_overlapping_matches_and_keeps_adjacent_matches() {
    let mut overlapping = document(b"aaa");
    let result = replace(&mut overlapping, SearchPattern::ascii("aa").unwrap(), b"X");
    assert_eq!(result.count, 1);
    assert_eq!(overlapping.read(0, 8).unwrap(), b"Xa");

    let mut adjacent = document(b"aaaa");
    let result = replace(&mut adjacent, SearchPattern::ascii("aa").unwrap(), b"X");
    assert_eq!(result.count, 2);
    assert_eq!(adjacent.read(0, 8).unwrap(), b"XX");
}

#[test]
fn matches_across_document_piece_boundaries() {
    let mut document = document(b"0123456789");
    document.replace(4, 2, b"AB").unwrap();

    let result = replace(&mut document, SearchPattern::ascii("3AB6").unwrap(), b"hit");

    assert_eq!(result.count, 1);
    assert_eq!(document.read(0, 32).unwrap(), b"012hit789");
}

#[test]
fn replace_all_is_one_undo_and_redo_step() {
    let mut document = document(b"a-a-a");
    let result = replace(&mut document, SearchPattern::ascii("a").unwrap(), b"long");
    assert_eq!(result.count, 3);
    assert_eq!(document.read(0, 64).unwrap(), b"long-long-long");

    assert!(document.undo().unwrap());
    assert_eq!(document.read(0, 64).unwrap(), b"a-a-a");
    assert!(!document.can_undo());

    assert!(document.redo().unwrap());
    assert_eq!(document.read(0, 64).unwrap(), b"long-long-long");
    assert!(!document.can_redo());
}

#[test]
fn replaces_only_matches_fully_contained_in_range() {
    let mut document = document(b"abc abc abc");
    let result = replace_all(
        &mut document,
        &SearchPattern::ascii("abc").unwrap(),
        b"X",
        ReplaceAllOptions {
            range: 4..7,
            max_replacements: None,
        },
        None,
    )
    .unwrap();

    assert_eq!(result.count, 1);
    assert_eq!(document.read(0, 32).unwrap(), b"abc X abc");
}

#[test]
fn limit_reports_truncation_and_replaces_only_the_limit() {
    let mut document = document(b"x x x");
    let result = replace_all(
        &mut document,
        &SearchPattern::ascii("x").unwrap(),
        b"Y",
        ReplaceAllOptions {
            range: 0..5,
            max_replacements: Some(2),
        },
        None,
    )
    .unwrap();

    assert_eq!(result.count, 2);
    assert!(result.truncated);
    assert_eq!(document.read(0, 16).unwrap(), b"Y Y x");
}

#[test]
fn cancellation_and_errors_leave_document_unchanged() {
    let cancellation = AtomicBool::new(true);
    let mut cancelled = document(b"aaa");
    let result = replace_all(
        &mut cancelled,
        &SearchPattern::ascii("a").unwrap(),
        b"X",
        ReplaceAllOptions {
            range: 0..3,
            max_replacements: None,
        },
        Some(&cancellation),
    )
    .unwrap();
    assert_eq!(result.count, 0);
    assert!(result.cancelled);
    assert_eq!(cancelled.read(0, 8).unwrap(), b"aaa");
    assert!(!cancelled.can_undo());

    let mut invalid = document(b"aaa");
    let error = replace_all(
        &mut invalid,
        &SearchPattern::ascii("a").unwrap(),
        b"X",
        ReplaceAllOptions {
            range: 2..4,
            max_replacements: None,
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(error, ReplaceAllError::InvalidRange));
    assert_eq!(invalid.read(0, 8).unwrap(), b"aaa");
    assert!(!invalid.can_undo());
}
