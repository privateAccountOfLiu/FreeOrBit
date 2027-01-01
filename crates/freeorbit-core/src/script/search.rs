use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use crate::{ByteView, SearchPattern};

use crate::search::scan_document_range_with;

use super::operations::{append_output, apply_overlay, charge, check_range, length};
use super::parsing::number;
use super::{ScriptError, ScriptLimits};

pub(super) struct SearchContext<'a, V: ByteView> {
    pub view: &'a V,
    pub overlay: &'a BTreeMap<u64, u8>,
    pub variables: &'a super::variables::Variables,
    pub limits: ScriptLimits,
    pub accessed: &'a mut usize,
    pub output: &'a mut String,
    pub cursor: &'a mut u64,
    pub cancellation: Option<&'a AtomicBool>,
}

pub(super) fn is_search_command(command: &str) -> bool {
    matches!(
        command,
        "find"
            | "find_hex"
            | "find_ascii"
            | "find_range"
            | "find_ascii_range"
            | "find_first"
            | "find_first_ascii"
            | "find_first_range"
            | "find_first_ascii_range"
    )
}

pub(super) fn run<V: ByteView>(
    command: &str,
    rest: &str,
    line: usize,
    context: &mut SearchContext<'_, V>,
) -> Result<(), ScriptError> {
    let ranged = command.ends_with("_range");
    let first_only = command.starts_with("find_first");
    let ascii = command.contains("ascii");
    let (start, end, pattern_text) = if ranged {
        let (offset, tail) =
            rest.split_once(char::is_whitespace)
                .ok_or_else(|| ScriptError::Syntax {
                    line,
                    message: format!("{command} requires OFFSET SIZE PATTERN"),
                })?;
        let (size, pattern) = tail
            .trim_start()
            .split_once(char::is_whitespace)
            .ok_or_else(|| ScriptError::Syntax {
                line,
                message: format!("{command} requires OFFSET SIZE PATTERN"),
            })?;
        let start = number(offset, line, context.variables)?;
        let span = length(size, line, context.variables)?;
        check_range(context.view.len(), start, span, line)?;
        (start, start + span as u64, pattern.trim())
    } else {
        (0, context.view.len(), rest)
    };
    if pattern_text.is_empty() {
        return Err(ScriptError::Syntax {
            line,
            message: format!("{command} requires a pattern"),
        });
    }
    let pattern = if ascii {
        SearchPattern::ascii(pattern_text)
    } else {
        SearchPattern::hex(pattern_text)
    }
    .map_err(|error| ScriptError::Syntax {
        line,
        message: error.to_string(),
    })?;
    let mut found = false;
    let outcome = scan_document_range_with(
        context.view,
        &pattern,
        start..end,
        context.cancellation,
        |size| charge(context.accessed, size, context.limits.bytes_accessed),
        |offset, bytes| {
            apply_overlay(context.overlay, offset, bytes);
            Ok(())
        },
        |offset| {
            found = true;
            append_output(
                context.output,
                &format!("0x{offset:X}"),
                context.limits.output_bytes,
            )?;
            if first_only {
                *context.cursor = offset;
            }
            Ok(!first_only)
        },
    )?;
    if outcome.cancelled {
        return Err(ScriptError::Cancelled);
    }
    if first_only && !found {
        return Err(ScriptError::SearchNotFound { line });
    }
    Ok(())
}
