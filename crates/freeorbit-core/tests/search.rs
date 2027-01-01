use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use freeorbit_core::{
    Document, MemorySource, PatternError, SearchOptions, SearchPattern, search_document,
};

fn document(data: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(data.to_vec())))
}

#[test]
fn finds_exact_ascii_and_hex_patterns() {
    let document = document(b"needle hay needle");

    let ascii = search_document(
        &document,
        &SearchPattern::ascii("needle").unwrap(),
        SearchOptions::default(),
        None,
    )
    .unwrap();
    let hex = search_document(
        &document,
        &SearchPattern::hex("6E 65 65 64 6C 65").unwrap(),
        SearchOptions::default(),
        None,
    )
    .unwrap();

    assert_eq!(ascii.offsets, vec![0, 11]);
    assert_eq!(hex.offsets, ascii.offsets);
    assert!(!ascii.truncated);
}

#[test]
fn hex_whole_byte_wildcards_match() {
    let document = document(&[0xAA, 0x10, 0xCC, 0xAA, 0xFF, 0xCC]);
    let result = search_document(
        &document,
        &SearchPattern::hex("AA ?? CC").unwrap(),
        SearchOptions::default(),
        None,
    )
    .unwrap();

    assert_eq!(result.offsets, vec![0, 3]);
}

#[test]
fn rejects_invalid_patterns() {
    assert_eq!(SearchPattern::ascii(""), Err(PatternError::Empty));
    assert_eq!(
        SearchPattern::ascii("caf\u{e9}"),
        Err(PatternError::NonAscii { index: 3 })
    );
    assert_eq!(SearchPattern::hex("  "), Err(PatternError::Empty));
    assert_eq!(SearchPattern::hex("ABC"), Err(PatternError::OddNibble));
    assert_eq!(
        SearchPattern::hex("0G"),
        Err(PatternError::InvalidHexCharacter {
            character: 'G',
            index: 1,
        })
    );
    assert_eq!(
        SearchPattern::hex("A?"),
        Err(PatternError::IncompleteWildcard { index: 1 })
    );
}

#[test]
fn finds_match_crossing_streaming_chunk_boundary() {
    let mut data = vec![b'x'; 64 * 1024 + 8];
    let expected = 64 * 1024 - 2;
    data[expected..expected + 5].copy_from_slice(b"cross");

    let result = search_document(
        &document(&data),
        &SearchPattern::ascii("cross").unwrap(),
        SearchOptions::default(),
        None,
    )
    .unwrap();

    assert_eq!(result.offsets, vec![expected as u64]);
}

#[test]
fn overlap_does_not_duplicate_previous_chunk_matches() {
    let mut data = vec![b'x'; 64 * 1024 + 8];
    let expected = 64 * 1024 - 5;
    data[expected..expected + 3].copy_from_slice(b"hit");

    let result = search_document(
        &document(&data),
        &SearchPattern::ascii("hit").unwrap(),
        SearchOptions::default(),
        None,
    )
    .unwrap();

    assert_eq!(result.offsets, vec![expected as u64]);
}

#[test]
fn limits_results_and_reports_truncation() {
    let result = search_document(
        &document(b"aaaa"),
        &SearchPattern::ascii("aa").unwrap(),
        SearchOptions {
            max_results: Some(2),
        },
        None,
    )
    .unwrap();

    assert_eq!(result.offsets, vec![0, 1]);
    assert!(result.truncated);
}

#[test]
fn observes_cancellation() {
    let cancellation = AtomicBool::new(true);
    let result = search_document(
        &document(b"needle"),
        &SearchPattern::ascii("needle").unwrap(),
        SearchOptions::default(),
        Some(&cancellation),
    )
    .unwrap();

    assert!(result.cancelled);
    assert!(result.offsets.is_empty());
}
