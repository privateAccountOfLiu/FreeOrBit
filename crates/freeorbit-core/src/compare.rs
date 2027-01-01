use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{ByteView, DocumentError};

const COMPARE_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifferenceKind {
    Equal,
    Modified,
    LeftOnly,
    RightOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferenceRange {
    pub left: Range<u64>,
    pub right: Range<u64>,
    pub kind: DifferenceKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompareOptions {
    pub max_ranges: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareResult {
    pub ranges: Vec<DifferenceRange>,
    pub truncated: bool,
    pub cancelled: bool,
}

pub fn compare_documents(
    left: &impl ByteView,
    right: &impl ByteView,
    options: CompareOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<CompareResult, DocumentError> {
    compare_with_progress(left, right, options, cancellation, |_, _| {})
}

pub fn compare_with_progress(
    left: &impl ByteView,
    right: &impl ByteView,
    options: CompareOptions,
    cancellation: Option<&AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> Result<CompareResult, DocumentError> {
    let mut ranges = Vec::new();
    let mut left_chunk = vec![0_u8; COMPARE_CHUNK_SIZE];
    let mut right_chunk = vec![0_u8; COMPARE_CHUNK_SIZE];
    let common_len = left.len().min(right.len());
    let mut offset = 0_u64;
    let total = left.len().max(right.len());
    progress(0, total);

    while offset < common_len {
        if is_cancelled(cancellation) {
            return Ok(result(ranges, false, true));
        }

        let count = (common_len - offset).min(COMPARE_CHUNK_SIZE as u64) as usize;
        if left.read_into(offset, &mut left_chunk[..count])? != count
            || right.read_into(offset, &mut right_chunk[..count])? != count
        {
            return Err(DocumentError::OutOfBounds);
        }

        let mut run_start = 0_usize;
        while run_start < count {
            let equal = left_chunk[run_start] == right_chunk[run_start];
            let mut run_end = run_start + 1;
            while run_end < count && (left_chunk[run_end] == right_chunk[run_end]) == equal {
                run_end += 1;
            }

            let start = offset + run_start as u64;
            let end = offset + run_end as u64;
            let range = DifferenceRange {
                left: start..end,
                right: start..end,
                kind: if equal {
                    DifferenceKind::Equal
                } else {
                    DifferenceKind::Modified
                },
            };
            if !push_range(&mut ranges, range, options.max_ranges) {
                progress(start, total);
                return Ok(result(ranges, true, false));
            }
            run_start = run_end;
        }
        offset += count as u64;
        progress(offset, total);
    }

    if is_cancelled(cancellation) {
        return Ok(result(ranges, false, true));
    }

    let tail = if left.len() > common_len {
        Some(DifferenceRange {
            left: common_len..left.len(),
            right: common_len..common_len,
            kind: DifferenceKind::LeftOnly,
        })
    } else if right.len() > common_len {
        Some(DifferenceRange {
            left: common_len..common_len,
            right: common_len..right.len(),
            kind: DifferenceKind::RightOnly,
        })
    } else {
        None
    };

    if tail.is_some_and(|range| !push_range(&mut ranges, range, options.max_ranges)) {
        return Ok(result(ranges, true, false));
    }

    progress(total, total);
    Ok(result(ranges, false, false))
}

fn push_range(
    ranges: &mut Vec<DifferenceRange>,
    range: DifferenceRange,
    max_ranges: Option<usize>,
) -> bool {
    if let Some(previous) = ranges.last_mut()
        && previous.kind == range.kind
        && previous.left.end == range.left.start
        && previous.right.end == range.right.start
    {
        previous.left.end = range.left.end;
        previous.right.end = range.right.end;
        return true;
    }
    if max_ranges.is_some_and(|maximum| ranges.len() >= maximum) {
        return false;
    }
    ranges.push(range);
    true
}

fn result(ranges: Vec<DifferenceRange>, truncated: bool, cancelled: bool) -> CompareResult {
    CompareResult {
        ranges,
        truncated,
        cancelled,
    }
}

fn is_cancelled(cancellation: Option<&AtomicBool>) -> bool {
    cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
}
