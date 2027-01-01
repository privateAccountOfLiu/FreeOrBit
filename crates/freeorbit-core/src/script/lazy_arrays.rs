//! Script-local array views. Handles never become ScriptValues or leave the
//! interpreter. Both random access and checkpoint scans use its work budgets.
use super::{
    ScriptDocumentBinding, ScriptError, ScriptLimits, ScriptValue,
    layout_array::{
        LayoutArrayBudget, LayoutArrayError, LayoutArrayItem, LayoutArrayReadRequest,
        MAX_LAYOUT_ARRAY_BATCH_RECORDS, RecordIndex, execution::local_item,
    },
    operations::{apply_overlay, charge, read_exact},
    parsing::{arguments, number, value, words},
    program::ScriptProgram,
    results::PublishedResults,
    runtime::LayoutEntry,
    type_codec,
    value::value_error,
    variables::Variables,
};
use crate::{ByteView, DocumentError, SourceId};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) const MAX_LAZY_ARRAYS: usize = 8;

pub(super) enum LazyArray {
    Packed {
        element: String,
        offset: u64,
        count: u64,
        stride: usize,
    },
    Layout(Box<LocalLayout>),
}

pub(super) struct LocalLayout {
    index: RecordIndex,
    args: Vec<ScriptValue>,
    indexed: bool,
    overlay_revision: usize,
}

impl LazyArray {
    pub fn retained_bytes(&self) -> usize {
        128 + match self {
            Self::Packed { element, .. } => element.len(),
            Self::Layout(layout) => {
                layout.index.descriptor().layout.len()
                    + layout
                        .args
                        .iter()
                        .map(|arg| arg.retained_bytes() + 64)
                        .sum::<usize>()
            }
        }
    }
    pub fn count(&self) -> u64 {
        match self {
            Self::Packed { count, .. } => *count,
            Self::Layout(layout) => layout.index.descriptor().count,
        }
    }
}

pub(super) fn command(command: &str) -> bool {
    matches!(
        command,
        "packed_view" | "layout_view" | "layout_view_indexed" | "close_view" | "field_item"
    )
}

pub(super) fn assignment(rest: &str) -> Option<&str> {
    rest.split_whitespace().nth(1).filter(|name| {
        ["read_item", "array_count", "array_extent"]
            .iter()
            .any(|command| name.eq_ignore_ascii_case(command))
    })
}

pub(super) fn declare(
    command: &str,
    rest: &str,
    line: usize,
    variables: &mut Variables,
    binding: ScriptDocumentBinding,
) -> Result<(), ScriptError> {
    if command == "close_view" {
        return variables.close_array(words(rest, 1, line)?[0], line);
    }
    let args = arguments(rest, line)?;
    let packed = command == "packed_view";
    if (packed && args.len() != 4) || (!packed && !(5..=13).contains(&args.len())) {
        return Err(value_error(
            line,
            "packed_view needs NAME TYPE OFFSET COUNT; layout_view needs NAME LAYOUT OFFSET COUNT SPAN [ARGS]",
        ));
    }
    let offset = number(args[2], line, variables)?;
    let count = number(args[3], line, variables)?;
    if offset > binding.length {
        return Err(ScriptError::OutOfBounds { line });
    }
    let array = if packed {
        let element = variables
            .type_name(args[1])
            .map_err(|error| value_error(line, error.to_string()))?;
        let stride = type_codec::size(variables.types(), &element)
            .map_err(|error| value_error(line, error))?;
        if (stride as u64)
            .checked_mul(count)
            .and_then(|span| offset.checked_add(span))
            .is_none_or(|end| end > binding.length)
        {
            return Err(ScriptError::OutOfBounds { line });
        }
        LazyArray::Packed {
            element,
            offset,
            count,
            stride,
        }
    } else {
        let layout = crate::name_scope::reference(variables.namespace(), args[1])
            .map_err(|error| value_error(line, error))?;
        let end = if args[4] == "*" {
            binding.length
        } else {
            offset
                .checked_add(number(args[4], line, variables)?)
                .filter(|end| *end <= binding.length)
                .ok_or(ScriptError::OutOfBounds { line })?
        };
        let args = args[5..]
            .iter()
            .map(|arg| value(arg, line, variables))
            .collect::<Result<Vec<_>, _>>()?;
        LazyArray::Layout(Box::new(LocalLayout {
            index: RecordIndex::local(binding, layout, offset, count, end),
            args,
            indexed: command == "layout_view_indexed",
            overlay_revision: 0,
        }))
    };
    variables.bind_array(args[0], array, line)
}

pub(super) struct Work<'a> {
    pub view: &'a dyn ByteView,
    pub overlay: &'a BTreeMap<u64, u8>,
    pub overlay_revision: usize,
    pub binding: ScriptDocumentBinding,
    pub limits: ScriptLimits,
    pub statements: &'a mut usize,
    pub accessed: &'a mut usize,
    pub cancel: Option<&'a AtomicBool>,
    pub progress: &'a mut dyn FnMut(usize, usize),
}

enum Item {
    Packed {
        value: ScriptValue,
        element: String,
        offset: u64,
    },
    Layout(LayoutArrayItem),
}

impl Item {
    fn value(self) -> ScriptValue {
        match self {
            Self::Packed { value, .. } => value,
            Self::Layout(item) => item.value,
        }
    }
}

pub(super) fn run_assignment(
    rest: &str,
    line: usize,
    program: &ScriptProgram<'_>,
    variables: &mut Variables,
    work: &mut Work<'_>,
) -> Result<(), ScriptError> {
    let (name, expression) = super::assignment::binding(rest, line)?;
    let args = arguments(expression, line)?;
    let command = args[0].to_ascii_lowercase();
    let result = match (command.as_str(), args.as_slice()) {
        ("array_count", [_, array]) => variables.array(array, line)?.count().into(),
        ("array_extent", [_, array]) => {
            let extent = match variables.array(array, line)? {
                LazyArray::Packed { count, stride, .. } => Some(*count * *stride as u64),
                LazyArray::Layout(layout) if layout.overlay_revision == work.overlay_revision => {
                    layout.index.indexed_byte_len()
                }
                LazyArray::Layout(layout) if layout.index.descriptor().count == 0 => Some(0),
                _ => None,
            };
            extent
                .ok_or_else(|| {
                    value_error(
                        line,
                        "array extent is not indexed; read the final record first",
                    )
                })?
                .into()
        }
        ("read_item", _) => {
            let (args, index) = super::parsing::expression_arguments(expression, 2, line)?;
            let index = number(index, line, variables)?;
            read_item(args[1], index, line, program, variables, work)?.value()
        }
        _ => {
            return Err(value_error(
                line,
                "expected read_item VIEW INDEX, array_count VIEW or array_extent VIEW",
            ));
        }
    };
    variables.assign(name.into(), result, line)
}

fn read_item(
    name: &str,
    at: u64,
    line: usize,
    program: &ScriptProgram<'_>,
    variables: &mut Variables,
    work: &mut Work<'_>,
) -> Result<Item, ScriptError> {
    let view = OverlayView {
        source: work.view,
        overlay: work.overlay,
    };
    if !work.binding.is_current(&view) {
        return Err(ScriptError::StaleDocument);
    }
    let array = variables.array(name, line)?;
    if at >= array.count() {
        return Err(value_error(
            line,
            format!("array index {at} is outside {} items", array.count()),
        ));
    }
    let result = match array {
        LazyArray::Packed {
            element,
            offset,
            stride,
            ..
        } => {
            let element = element.clone();
            let offset = *offset + at * *stride as u64;
            let stride = *stride;
            charge(work.accessed, stride, work.limits.bytes_accessed)?;
            let bytes = if stride == 0 {
                Vec::new()
            } else {
                read_exact(&view, offset, stride, line)?
            };
            let value = type_codec::decode(variables.types(), &element, &bytes)
                .map_err(|error| value_error(line, error))?;
            Item::Packed {
                value,
                element,
                offset,
            }
        }
        LazyArray::Layout(layout) => {
            if layout.overlay_revision != work.overlay_revision {
                layout.index.reset_local();
                layout.overlay_revision = work.overlay_revision;
            }
            Item::Layout(read_layout(layout, &view, at, line, program, work)?)
        }
    };
    if !work.binding.is_current(&view) {
        return Err(ScriptError::StaleDocument);
    }
    if work.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(ScriptError::Cancelled);
    }
    Ok(result)
}

pub(super) fn run_field(
    rest: &str,
    line: usize,
    program: &ScriptProgram<'_>,
    variables: &mut Variables,
    published: &mut PublishedResults,
    work: &mut Work<'_>,
) -> Result<(), ScriptError> {
    let (args, index) = super::parsing::expression_arguments(rest, 2, line)?;
    let name = args[0];
    if !super::operations::valid_variable_name(name) || name.len() > 128 {
        return Err(value_error(
            line,
            "field_item requires a field identifier of at most 128 bytes",
        ));
    }
    let at = number(index, line, variables)?;
    let item = read_item(args[1], at, line, program, variables, work)?;
    let path = published.field_path(name);
    let depth = published.structure_depth();
    let (field, value) = match item {
        Item::Packed {
            value,
            element,
            offset,
        } => {
            use super::fields::observation::{Location, Observer};
            let field = Observer {
                types: variables.types(),
                published,
                line,
            }
            .named(
                &element,
                &value,
                Location {
                    name,
                    offset,
                    path,
                    depth,
                },
            )?;
            (field, value)
        }
        Item::Layout(mut item) => {
            let root = item.field.path.clone();
            item.field.name = name.into();
            rebase_field(&mut item.field, &root, &path, depth, line, published)?;
            (item.field, item.value)
        }
    };
    published.capture_field(name, &value, line)?;
    variables.assign(name.into(), value, line)?;
    published.append_field(field);
    Ok(())
}

fn rebase_field(
    field: &mut crate::StructureField,
    root: &str,
    path: &str,
    depth: usize,
    line: usize,
    published: &mut PublishedResults,
) -> Result<(), ScriptError> {
    if !field.children.is_empty() && depth >= super::structure::MAX_SCRIPT_STRUCTURE_DEPTH {
        return Err(ScriptError::StructureDepthLimit {
            line,
            limit: super::structure::MAX_SCRIPT_STRUCTURE_DEPTH,
        });
    }
    let suffix = field.path.strip_prefix(root).expect("indexed record root");
    field.path = format!("{path}{suffix}");
    published.charge_field(&field.name, &field.r#type, &field.value, &field.path)?;
    for child in &mut field.children {
        rebase_field(child, root, path, depth + 1, line, published)?;
    }
    Ok(())
}

fn read_layout(
    layout: &mut LocalLayout,
    view: &OverlayView<'_>,
    at: u64,
    line: usize,
    program: &ScriptProgram<'_>,
    work: &mut Work<'_>,
) -> Result<LayoutArrayItem, ScriptError> {
    let descriptor = layout.index.descriptor();
    let function = program.qualified_function(&descriptor.layout);
    let id = descriptor.index_id;
    loop {
        let statements = work.limits.statements - *work.statements;
        if statements == 0 {
            return Err(ScriptError::StatementLimit {
                limit: work.limits.statements,
            });
        }
        let bytes_read = work.limits.bytes_accessed - *work.accessed;
        let page = layout
            .index
            .read_with(
                view,
                &LayoutArrayReadRequest {
                    index_id: id,
                    binding: work.binding,
                    start: at,
                    page_size: 1,
                    budget: LayoutArrayBudget {
                        records: MAX_LAYOUT_ARRAY_BATCH_RECORDS,
                        statements,
                        bytes_read,
                    },
                },
                work.cancel,
                |bounds, _, remaining| {
                    let mut args = Vec::new();
                    let fixed = if layout.indexed {
                        args.push(bounds.position.index.into());
                        args.extend(layout.args.iter().cloned());
                        &args
                    } else {
                        &layout.args
                    };
                    local_item(
                        view,
                        program,
                        LayoutEntry {
                            function,
                            args: fixed,
                            line,
                        },
                        bounds,
                        remaining,
                        work.cancel,
                    )
                },
            )
            .map_err(|error| match error {
                LayoutArrayError::Stale => ScriptError::StaleDocument,
                LayoutArrayError::Cancelled => ScriptError::Cancelled,
                LayoutArrayError::Item {
                    error: ScriptError::StatementLimit { .. },
                    ..
                } if statements <= ScriptLimits::default().statements => {
                    ScriptError::StatementLimit {
                        limit: work.limits.statements,
                    }
                }
                LayoutArrayError::Item {
                    error: ScriptError::AccessLimit { .. },
                    ..
                } if bytes_read <= ScriptLimits::default().bytes_accessed => {
                    ScriptError::AccessLimit {
                        limit: work.limits.bytes_accessed,
                    }
                }
                LayoutArrayError::Item { error, .. } => error,
                other => value_error(line, other.to_string()),
            })?;
        *work.statements += page.statements;
        *work.accessed += page.bytes_read;
        (work.progress)(*work.statements, work.limits.statements);
        if let Some(item) = page.items.into_iter().next() {
            return Ok(item);
        }
        if page.records_scanned == 0 {
            return Err(value_error(line, "array index made no progress"));
        }
    }
}

/// Erases the source type for nested interpreter execution and applies the
/// current overlay without converting unavailable source bytes into data.
struct OverlayView<'a> {
    source: &'a dyn ByteView,
    overlay: &'a BTreeMap<u64, u8>,
}

impl ByteView for OverlayView<'_> {
    fn len(&self) -> u64 {
        self.source.len()
    }
    fn revision(&self) -> u64 {
        self.source.revision()
    }
    fn source_id(&self) -> SourceId {
        self.source.source_id()
    }
    fn source_generation(&self) -> u64 {
        self.source.source_generation()
    }
    fn source_is_current(&self) -> bool {
        self.source.source_is_current()
    }
    fn document_instance_id(&self) -> Option<u64> {
        self.source.document_instance_id()
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        let (bytes, flags) = self.read_with_availability(offset, output.len())?;
        if bytes.len() > output.len() || flags.len() != bytes.len() || flags.contains(&false) {
            return Err(DocumentError::Source(crate::SourceError::Unreadable));
        }
        output[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        let (mut bytes, flags) = self.source.read_with_availability(offset, length)?;
        if bytes.len() > length
            || bytes.len() != flags.len()
            || offset
                .checked_add(bytes.len() as u64)
                .is_none_or(|end| end > self.len())
        {
            return Err(DocumentError::Source(crate::SourceError::Unreadable));
        }
        apply_overlay(self.overlay, offset, &mut bytes);
        Ok((bytes, flags))
    }
}
