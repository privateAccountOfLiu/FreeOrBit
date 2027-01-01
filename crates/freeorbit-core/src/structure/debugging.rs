//! Field-level debugging policy for the bounded declarative template parser.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use super::{
    Diagnostic, FieldStatus, ScalarType, StructureField, TemplateError, TemplateFieldKind,
};
use crate::{AnalysisDocumentBinding, ByteView};

pub const MAX_TEMPLATE_BREAKPOINTS: usize = 64;
pub const MAX_TEMPLATE_DEBUG_PATH_BYTES: usize = 8192;
pub const MAX_TEMPLATE_OBSERVED_FIELDS: usize = 32;
const MAX_OBSERVED_VALUE_CHARS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateDebugOptions {
    /// Exact runtime paths, optionally using [*] for a repeat index.
    #[serde(default)]
    pub breakpoints: Vec<String>,
    #[serde(default = "default_pause_on_entry")]
    pub pause_on_entry: bool,
}

fn default_pause_on_entry() -> bool {
    true
}

impl Default for TemplateDebugOptions {
    fn default() -> Self {
        Self {
            breakpoints: Vec::new(),
            pause_on_entry: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateDebugCommand {
    StepInto,
    StepOver,
    StepOut,
    Continue,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateDebugReason {
    Entry,
    Step,
    Breakpoint,
    Pause,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateObservedField {
    pub path: String,
    pub kind: String,
    pub offset: u64,
    pub size: u64,
    pub status: FieldStatus,
    pub value: String,
    pub value_truncated: bool,
    pub unsigned_value: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateDebugState {
    pub binding: AnalysisDocumentBinding,
    pub reason: TemplateDebugReason,
    pub path: String,
    pub name: String,
    pub kind: String,
    pub base: u64,
    pub offset: u64,
    pub depth: u32,
    pub visited_nodes: u64,
    pub bytes_read: u64,
    /// Recent completed fields, not a complete analysis or an edit authority.
    pub observed: Vec<TemplateObservedField>,
    /// The most recent diagnostics, bounded to eight entries by the parser.
    pub diagnostics: Vec<Diagnostic>,
}

impl TemplateDebugState {
    pub fn is_current(&self, view: &(impl ByteView + ?Sized)) -> bool {
        self.binding.is_current(view)
    }

    /// Pure, checked unsigned expressions over parser counters and the most
    /// recently observed complete unsigned scalar. Never reads document bytes.
    pub fn evaluate_watch(&self, expression: &str) -> Result<u64, TemplateError> {
        if expression.len() > 1024 {
            return Err(TemplateError::Validation(
                "watch expression exceeds 1 KiB".into(),
            ));
        }
        let mut values = BTreeMap::from([
            ("offset".into(), self.offset),
            ("base".into(), self.base),
            ("depth".into(), u64::from(self.depth)),
            ("nodes".into(), self.visited_nodes),
            ("read".into(), self.bytes_read),
        ]);
        if let Some(value) = self
            .observed
            .iter()
            .rev()
            .find_map(|field| field.unsigned_value)
        {
            values.insert("value".into(), value);
        }
        crate::integer_expr::evaluate(expression, &values).map_err(TemplateError::Validation)
    }
}

/// Hosts own suspension and must observe cancellation while waiting for input.
/// State is emitted before parsing an active field's payload, after its `when`
/// and pointer offset have resolved. No native handles are exposed.
pub struct TemplateDebugControl<'a> {
    pub options: &'a TemplateDebugOptions,
    pub pause_requested: Option<&'a AtomicBool>,
    pub on_pause:
        &'a mut dyn FnMut(TemplateDebugState) -> Result<TemplateDebugCommand, TemplateError>,
}

enum StepPolicy {
    None,
    Into,
    Over(u32),
    Out(u32),
}

pub(super) struct TemplateDebugger<'a> {
    control: TemplateDebugControl<'a>,
    entry: bool,
    step: StepPolicy,
    observed: VecDeque<TemplateObservedField>,
}

impl<'a> TemplateDebugger<'a> {
    pub fn new(control: TemplateDebugControl<'a>) -> Result<Self, TemplateError> {
        if control.options.breakpoints.len() > MAX_TEMPLATE_BREAKPOINTS {
            return Err(TemplateError::Validation(format!(
                "at most {MAX_TEMPLATE_BREAKPOINTS} template breakpoints are allowed"
            )));
        }
        for path in &control.options.breakpoints {
            validate_path(path)?;
        }
        let entry = control.options.pause_on_entry;
        Ok(Self {
            control,
            entry,
            step: StepPolicy::None,
            observed: VecDeque::new(),
        })
    }

    pub fn reason(&mut self, path: &str, depth: u32) -> Option<TemplateDebugReason> {
        let requested = self
            .control
            .pause_requested
            .is_some_and(|flag| flag.swap(false, Ordering::Relaxed));
        if self.entry {
            return Some(TemplateDebugReason::Entry);
        }
        if requested {
            return Some(TemplateDebugReason::Pause);
        }
        if self
            .control
            .options
            .breakpoints
            .iter()
            .any(|pattern| matches_path(pattern, path))
        {
            return Some(TemplateDebugReason::Breakpoint);
        }
        match self.step {
            StepPolicy::Into => Some(TemplateDebugReason::Step),
            StepPolicy::Over(limit) if depth <= limit => Some(TemplateDebugReason::Step),
            StepPolicy::Out(limit) if depth < limit => Some(TemplateDebugReason::Step),
            _ => None,
        }
    }

    pub fn pause(&mut self, state: TemplateDebugState) -> Result<(), TemplateError> {
        let depth = state.depth;
        self.step = match (self.control.on_pause)(state)? {
            TemplateDebugCommand::StepInto => StepPolicy::Into,
            TemplateDebugCommand::StepOver => StepPolicy::Over(depth),
            TemplateDebugCommand::StepOut => StepPolicy::Out(depth),
            TemplateDebugCommand::Continue => StepPolicy::None,
            TemplateDebugCommand::Stop => return Err(TemplateError::Cancelled),
        };
        self.entry = false;
        Ok(())
    }

    pub fn observed(&self) -> Vec<TemplateObservedField> {
        self.observed.iter().cloned().collect()
    }

    pub fn observe(&mut self, field: &StructureField) {
        if self.observed.len() == MAX_TEMPLATE_OBSERVED_FIELDS {
            self.observed.pop_front();
        }
        let unsigned_value = if field.status == FieldStatus::Complete
            && matches!(
                field.dtype,
                Some(
                    ScalarType::U8
                        | ScalarType::U16le
                        | ScalarType::U16be
                        | ScalarType::U32le
                        | ScalarType::U32be
                        | ScalarType::U64le
                        | ScalarType::U64be
                )
            ) {
            field
                .value
                .split_whitespace()
                .next()
                .and_then(|value| value.parse().ok())
        } else {
            None
        };
        self.observed.push_back(TemplateObservedField {
            path: field.path.clone(),
            kind: field.r#type.clone(),
            offset: field.offset,
            size: field.size,
            status: field.status,
            value: field.value.chars().take(MAX_OBSERVED_VALUE_CHARS).collect(),
            value_truncated: field.value.chars().count() > MAX_OBSERVED_VALUE_CHARS,
            unsigned_value,
        });
    }

    /// Refresh a retained local watch without confusing an ended sibling scope
    /// with the binding being assigned. The assignment keeps its own step event.
    pub fn assign_local(&mut self, target: &str, field: &StructureField) {
        let suffix = format!(".{target}");
        let visible = self.observed.iter_mut().rev().find(|observed| {
            if observed.kind != "local" {
                return false;
            }
            if observed.path == target {
                return true;
            }
            let Some(owner) = observed.path.strip_suffix(&suffix) else {
                return false;
            };
            field
                .path
                .strip_prefix(owner)
                .is_some_and(|rest| rest.starts_with('.'))
        });
        if let Some(observed) = visible {
            observed.value = field.value.chars().take(MAX_OBSERVED_VALUE_CHARS).collect();
            observed.value_truncated = field.value.chars().count() > MAX_OBSERVED_VALUE_CHARS;
            observed.unsigned_value = field
                .dtype
                .filter(|dtype| dtype.raw_integer_type() == Some(*dtype))
                .and_then(|_| field.value.parse().ok());
        }
    }
}

fn validate_path(path: &str) -> Result<(), TemplateError> {
    let valid = !path.is_empty()
        && path.len() <= MAX_TEMPLATE_DEBUG_PATH_BYTES
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-[]*".contains(&byte));
    if !valid {
        return Err(TemplateError::Validation(
            "invalid template breakpoint path or path exceeds 8 KiB".into(),
        ));
    }
    let mut remaining = path;
    while let Some(start) = remaining.find(['[', ']', '*']) {
        if !remaining[start..].starts_with('[') {
            return Err(TemplateError::Validation(
                "breakpoint wildcards must use [*]".into(),
            ));
        }
        let Some(end) = remaining[start..].find(']') else {
            return Err(TemplateError::Validation(
                "unclosed breakpoint index".into(),
            ));
        };
        let index = &remaining[start + 1..start + end];
        if index != "*" && (index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit())) {
            return Err(TemplateError::Validation(
                "breakpoint indices require digits or [*]".into(),
            ));
        }
        remaining = &remaining[start + end + 1..];
    }
    Ok(())
}

fn matches_path(pattern: &str, mut path: &str) -> bool {
    let mut parts = pattern.split("[*]");
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(rest) = path.strip_prefix(first) else {
        return false;
    };
    path = rest;
    for literal in parts {
        let Some(index) = path.strip_prefix('[') else {
            return false;
        };
        let Some(end) = index.find(']') else {
            return false;
        };
        if end == 0 || !index[..end].bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        let Some(rest) = index[end + 1..].strip_prefix(literal) else {
            return false;
        };
        path = rest;
    }
    path.is_empty()
}

pub(super) fn kind_label(kind: &TemplateFieldKind) -> String {
    if let TemplateFieldKind::NamedScalar { name, .. } | TemplateFieldKind::Named { name, .. } =
        kind
    {
        return name.clone();
    }
    match kind {
        TemplateFieldKind::Assert { .. } => "assert",
        TemplateFieldKind::Local { .. } => "local",
        TemplateFieldKind::Assign { .. } => "assign",
        TemplateFieldKind::Loop { .. } => "loop",
        TemplateFieldKind::Conditional { .. } => "if",
        TemplateFieldKind::Break => "break",
        TemplateFieldKind::Continue => "continue",
        TemplateFieldKind::Seek { .. } => "seek",
        TemplateFieldKind::NamedScalar { .. } | TemplateFieldKind::Named { .. } => {
            unreachable!("handled above")
        }
        TemplateFieldKind::Scalar { dtype } => dtype.name(),
        TemplateFieldKind::PagedArray { .. } => "paged_array",
        TemplateFieldKind::RecordArray { .. } => "record_array",
        TemplateFieldKind::LayoutArray { .. } => "layout_array",
        TemplateFieldKind::AssertBytes { .. } => "assert_bytes",
        TemplateFieldKind::AssertScalar { .. } => "assert_scalar",
        TemplateFieldKind::Bitfield { .. } => "bitfield",
        TemplateFieldKind::Bytes { .. } => "bytes",
        TemplateFieldKind::DotnetString { .. } => "dotnet_string",
        TemplateFieldKind::CString { .. } => "cstring",
        TemplateFieldKind::Align { .. } => "align",
        TemplateFieldKind::Struct { .. } => "struct",
        TemplateFieldKind::Use { .. } => "use",
        TemplateFieldKind::Sequence { .. } => "sequence",
        TemplateFieldKind::Switch { .. } => "switch",
        TemplateFieldKind::Repeat { .. } => "repeat",
        TemplateFieldKind::RepeatUntil { .. } => "repeat_until",
        TemplateFieldKind::RepeatRecords { .. } => "repeat_records",
        TemplateFieldKind::CountedRepeat { .. } => "counted_repeat",
        TemplateFieldKind::BitmaskRepeat { .. } => "bitmask_repeat",
    }
    .into()
}
