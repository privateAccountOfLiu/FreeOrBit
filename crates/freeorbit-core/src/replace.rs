use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

use crate::search::scan_document_range;
use crate::{Document, DocumentError, SearchPattern};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceAllOptions {
    pub range: Range<u64>,
    pub max_replacements: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaceAllResult {
    pub count: usize,
    pub truncated: bool,
    pub cancelled: bool,
}

#[derive(Debug, Error)]
pub enum ReplaceAllError {
    #[error("replace range is outside the document")]
    InvalidRange,
    #[error(transparent)]
    Document(#[from] DocumentError),
}

/// Replaces matches fully contained in `options.range` as one undo step.
///
/// Matches use [`crate::search_document`] semantics. Because searching reports
/// overlapping hits, replacement selects the leftmost non-overlapping hits in
/// the original document; inserted bytes are never searched again.
pub fn replace_all(
    document: &mut Document,
    pattern: &SearchPattern,
    replacement: &[u8],
    options: ReplaceAllOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<ReplaceAllResult, ReplaceAllError> {
    if options.range.start > options.range.end || options.range.end > document.len() {
        return Err(ReplaceAllError::InvalidRange);
    }

    let mut offsets = Vec::new();
    let mut next_available = options.range.start;
    let outcome = scan_document_range(document, pattern, options.range, cancellation, |offset| {
        if offset < next_available {
            return true;
        }
        if options
            .max_replacements
            .is_some_and(|maximum| offsets.len() >= maximum)
        {
            return false;
        }
        offsets.push(offset);
        next_available = offset + pattern.len() as u64;
        true
    })?;

    if outcome.cancelled || is_cancelled(cancellation) {
        return Ok(ReplaceAllResult {
            count: 0,
            truncated: false,
            cancelled: true,
        });
    }

    let mut edits = Vec::with_capacity(offsets.len());
    for &offset in &offsets {
        if is_cancelled(cancellation) {
            return Ok(ReplaceAllResult {
                count: 0,
                truncated: false,
                cancelled: true,
            });
        }
        let removed = document.read(offset, pattern.len())?;
        if removed.len() != pattern.len() {
            return Err(DocumentError::OutOfBounds.into());
        }
        edits.push((offset, removed, replacement.to_vec()));
    }

    document.commit_batch_overwrites(edits)?;
    Ok(ReplaceAllResult {
        count: offsets.len(),
        truncated: outcome.truncated,
        cancelled: false,
    })
}

fn is_cancelled(cancellation: Option<&AtomicBool>) -> bool {
    cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
}
