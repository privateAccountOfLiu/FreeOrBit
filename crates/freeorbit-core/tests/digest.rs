use std::sync::Arc;

use freeorbit_core::digest_with_progress;
use freeorbit_core::{DigestAlgorithm, Document, DocumentError, MemorySource, digest_document};
use std::sync::atomic::{AtomicBool, Ordering};

fn document(data: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(data.to_vec())))
}

#[test]
fn progress_covers_selection_for_all_algorithms() {
    let document = document(&vec![7; 65538]);
    for algorithm in [
        DigestAlgorithm::Crc32,
        DigestAlgorithm::Adler32,
        DigestAlgorithm::Md5,
        DigestAlgorithm::Sha1,
        DigestAlgorithm::Sha256,
        DigestAlgorithm::Sha512,
    ] {
        let mut updates = Vec::new();
        let result = digest_with_progress(&document, 1..65538, algorithm, None, |done, total| {
            updates.push((done, total))
        })
        .unwrap();
        assert_eq!(updates, vec![(0, 65537), (65536, 65537), (65537, 65537)]);
        assert_eq!(
            result,
            digest_document(&document, 1..65538, algorithm).unwrap()
        );
    }
}

#[test]
fn progress_cancellation_does_not_return_partial_digest() {
    let document = document(&vec![7; 65537]);
    let cancellation = AtomicBool::new(false);
    let result = digest_with_progress(
        &document,
        0..65537,
        DigestAlgorithm::Sha256,
        Some(&cancellation),
        |done, _| {
            if done > 0 {
                cancellation.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(DocumentError::Cancelled)));
}

#[test]
fn empty_data_vectors() {
    let document = document(b"");
    let vectors = [
        (DigestAlgorithm::Crc32, "00000000"),
        (DigestAlgorithm::Adler32, "00000001"),
        (DigestAlgorithm::Md5, "d41d8cd98f00b204e9800998ecf8427e"),
        (
            DigestAlgorithm::Sha1,
            "da39a3ee5e6b4b0d3255bfef95601890afd80709",
        ),
        (
            DigestAlgorithm::Sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            DigestAlgorithm::Sha512,
            concat!(
                "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce",
                "47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
            ),
        ),
    ];

    for (algorithm, expected) in vectors {
        let result = digest_document(&document, 0..0, algorithm).unwrap();
        assert_eq!(result.algorithm, algorithm.name());
        assert_eq!(result.hex, expected);
    }
}

#[test]
fn standard_known_vectors() {
    let document = document(b"123456789");
    let vectors = [
        (DigestAlgorithm::Crc32, "cbf43926"),
        (DigestAlgorithm::Adler32, "091e01de"),
        (DigestAlgorithm::Md5, "25f9e794323b453885f5181f1b624d0b"),
        (
            DigestAlgorithm::Sha1,
            "f7c3bc1d808e04732adf679965ccc34ca7ae3441",
        ),
        (
            DigestAlgorithm::Sha256,
            "15e2b0d3c33891ebb0f1ef609ec419420c20e320ce94c65fbc8c3312448eb225",
        ),
        (
            DigestAlgorithm::Sha512,
            concat!(
                "d9e6762dd1c8eaf6d61b3c6192fc408d4d6d5f1176d0c29169bc24e71c3f274",
                "ad27fcd5811b313d681f7e55ec02d73d499c95455b6b5bb503acf574fba8ffe85"
            ),
        ),
    ];

    for (algorithm, expected) in vectors {
        assert_eq!(
            digest_document(&document, 0..9, algorithm).unwrap().hex,
            expected
        );
    }
}

#[test]
fn hashes_only_the_requested_subrange() {
    let document = document(b"prefix-123456789-suffix");

    let result = digest_document(&document, 7..16, DigestAlgorithm::Sha256).unwrap();

    assert_eq!(
        result.hex,
        "15e2b0d3c33891ebb0f1ef609ec419420c20e320ce94c65fbc8c3312448eb225"
    );
}

#[test]
fn streams_across_edited_piece_boundaries() {
    let mut edited = document(b"0123456789");
    edited.replace(3, 4, b"ABCDEF").unwrap();
    edited.insert(1, b"xy").unwrap();
    edited.delete(10, 1).unwrap();
    assert_eq!(edited.read(0, 64).unwrap(), b"0xy12ABCDE789");

    let result = digest_document(&edited, 1..12, DigestAlgorithm::Crc32).unwrap();
    let contiguous = document(b"xy12ABCDE78");
    let expected = digest_document(&contiguous, 0..11, DigestAlgorithm::Crc32).unwrap();

    assert_eq!(result, expected);
}

#[test]
fn rejects_reversed_and_out_of_bounds_ranges() {
    let document = document(b"abc");
    let start = 2;
    let end = 1;

    assert!(matches!(
        digest_document(&document, start..end, DigestAlgorithm::Sha256),
        Err(DocumentError::OutOfBounds)
    ));
    assert!(matches!(
        digest_document(&document, 0..4, DigestAlgorithm::Sha256),
        Err(DocumentError::OutOfBounds)
    ));
    assert!(matches!(
        digest_document(&document, 4..4, DigestAlgorithm::Sha256),
        Err(DocumentError::OutOfBounds)
    ));
}
