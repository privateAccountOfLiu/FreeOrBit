use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

use crate::{ByteView, DocumentError};

const SEARCH_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PatternError {
    #[error("search pattern is empty")]
    Empty,
    #[error("ASCII pattern contains a non-ASCII character at byte {index}")]
    NonAscii { index: usize },
    #[error("hex pattern contains invalid character '{character}' at byte {index}")]
    InvalidHexCharacter { character: char, index: usize },
    #[error("hex pattern has an odd number of nibbles")]
    OddNibble,
    #[error("hex wildcard at byte {index} must be a complete byte (??)")]
    IncompleteWildcard { index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPattern {
    bytes: Vec<Option<u8>>,
}

impl SearchPattern {
    pub fn ascii(literal: &str) -> Result<Self, PatternError> {
        if literal.is_empty() {
            return Err(PatternError::Empty);
        }
        if let Some((index, _)) = literal
            .char_indices()
            .find(|(_, character)| !character.is_ascii())
        {
            return Err(PatternError::NonAscii { index });
        }
        Ok(Self {
            bytes: literal.bytes().map(Some).collect(),
        })
    }

    pub fn hex(pattern: &str) -> Result<Self, PatternError> {
        let mut nibbles = Vec::new();
        for (index, character) in pattern.char_indices() {
            if character.is_ascii_whitespace() {
                continue;
            }
            if character != '?' && !character.is_ascii_hexdigit() {
                return Err(PatternError::InvalidHexCharacter { character, index });
            }
            nibbles.push((index, character));
        }
        if nibbles.is_empty() {
            return Err(PatternError::Empty);
        }
        if nibbles.len() % 2 != 0 {
            return Err(PatternError::OddNibble);
        }

        let mut bytes = Vec::with_capacity(nibbles.len() / 2);
        for pair in nibbles.chunks_exact(2) {
            match (pair[0].1, pair[1].1) {
                ('?', '?') => bytes.push(None),
                ('?', _) => return Err(PatternError::IncompleteWildcard { index: pair[0].0 }),
                (_, '?') => return Err(PatternError::IncompleteWildcard { index: pair[1].0 }),
                (high, low) => {
                    let high = high.to_digit(16).expect("validated hex nibble") as u8;
                    let low = low.to_digit(16).expect("validated hex nibble") as u8;
                    bytes.push(Some((high << 4) | low));
                }
            }
        }
        Ok(Self { bytes })
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub(crate) fn matches_at(&self, bytes: &[u8], offset: usize) -> bool {
        bytes
            .get(offset..offset.saturating_add(self.bytes.len()))
            .is_some_and(|window| {
                self.bytes
                    .iter()
                    .zip(window)
                    .all(|(expected, actual)| expected.is_none_or(|byte| byte == *actual))
            })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub max_results: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub offsets: Vec<u64>,
    pub truncated: bool,
    pub cancelled: bool,
}

pub fn search_document<V: ByteView + ?Sized>(
    document: &V,
    pattern: &SearchPattern,
    options: SearchOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<SearchResult, DocumentError> {
    let mut offsets = Vec::new();
    let outcome = scan_document_range(
        document,
        pattern,
        0..document.len(),
        cancellation,
        |absolute| {
            if options
                .max_results
                .is_some_and(|maximum| offsets.len() >= maximum)
            {
                return false;
            }
            offsets.push(absolute);
            true
        },
    )?;

    Ok(SearchResult {
        offsets,
        truncated: outcome.truncated,
        cancelled: outcome.cancelled,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScanOutcome {
    pub truncated: bool,
    pub cancelled: bool,
}

pub(crate) fn scan_document_range<V: ByteView + ?Sized>(
    document: &V,
    pattern: &SearchPattern,
    range: Range<u64>,
    cancellation: Option<&AtomicBool>,
    mut accept: impl FnMut(u64) -> bool,
) -> Result<ScanOutcome, DocumentError> {
    scan_document_range_with(
        document,
        pattern,
        range,
        cancellation,
        |_| Ok(()),
        |_, _| Ok(()),
        |absolute| Ok(accept(absolute)),
    )
}

/// Shared bounded scanner. `before_read` can reserve a caller's access budget
/// before bytes are fetched; `prepare` sees each newly read chunk before it is
/// combined with the previous chunk's overlap. Returning `false` from
/// `accept` stops the scan after the current match.
pub(crate) fn scan_document_range_with<V, E>(
    document: &V,
    pattern: &SearchPattern,
    range: Range<u64>,
    cancellation: Option<&AtomicBool>,
    mut before_read: impl FnMut(usize) -> Result<(), E>,
    mut prepare: impl FnMut(u64, &mut [u8]) -> Result<(), E>,
    mut accept: impl FnMut(u64) -> Result<bool, E>,
) -> Result<ScanOutcome, E>
where
    V: ByteView + ?Sized,
    E: From<DocumentError>,
{
    if range.start > range.end || range.end > document.len() {
        return Err(DocumentError::OutOfBounds.into());
    }

    let mut chunk = vec![0_u8; SEARCH_CHUNK_SIZE];
    let mut overlap = Vec::new();
    let mut window = Vec::with_capacity(SEARCH_CHUNK_SIZE + pattern.len());
    let mut offset = range.start;

    while offset < range.end {
        if is_cancelled(cancellation) {
            return Ok(ScanOutcome {
                truncated: false,
                cancelled: true,
            });
        }

        let requested = (range.end - offset).min(SEARCH_CHUNK_SIZE as u64) as usize;
        before_read(requested)?;
        let read = document
            .read_into(offset, &mut chunk[..requested])
            .map_err(E::from)?;
        if read != requested {
            return Err(DocumentError::OutOfBounds.into());
        }
        prepare(offset, &mut chunk[..read])?;

        let base = offset - overlap.len() as u64;
        window.clear();
        window.extend_from_slice(&overlap);
        window.extend_from_slice(&chunk[..read]);

        if window.len() >= pattern.len() {
            for start in 0..=window.len() - pattern.len() {
                let absolute = base + start as u64;
                if absolute + pattern.len() as u64 <= offset {
                    continue;
                }
                if is_cancelled(cancellation) {
                    return Ok(ScanOutcome {
                        truncated: false,
                        cancelled: true,
                    });
                }
                if pattern.matches_at(&window, start) && !accept(absolute)? {
                    return Ok(ScanOutcome {
                        truncated: true,
                        cancelled: false,
                    });
                }
            }
        }

        let overlap_len = (pattern.len() - 1).min(window.len());
        overlap.clear();
        overlap.extend_from_slice(&window[window.len() - overlap_len..]);
        offset += read as u64;
    }

    Ok(ScanOutcome {
        truncated: false,
        cancelled: false,
    })
}

fn is_cancelled(cancellation: Option<&AtomicBool>) -> bool {
    cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
}
