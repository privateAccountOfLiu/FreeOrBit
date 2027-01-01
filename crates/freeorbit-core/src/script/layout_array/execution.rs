//! Shared DSL execution and record-local source fencing, not another parser.
use super::*;
use crate::script::{
    ScriptEnvironment, ScriptPermissions,
    runtime::{ExecutionHooks, ExecutionSeed, LayoutEntry, execute_prepared_program},
    variables::Variables,
};
use crate::{AddressSpace, DocumentError, SessionId, SessionKind, SourceId, StructureField};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize};

pub(super) struct PreparedSource {
    linked: modules::LinkedSource,
    reducer_line: Option<usize>,
}
pub(super) struct PreparedProgram<'a> {
    program: program::ScriptProgram<'a>,
    reducer_pc: Option<usize>,
}
impl PreparedSource {
    pub fn compile(&self) -> Result<PreparedProgram<'_>, LayoutArrayError> {
        let program = program::compile(&self.linked.text, Some(&self.linked))
            .map_err(|error| self.linked.error(error))?;
        let reducer_pc = self
            .reducer_line
            .map(|local| {
                program
                    .lines
                    .iter()
                    .position(|line| {
                        self.linked.location(line.line_number) == (None, local)
                            && line.command_name == "call"
                            && line.rest.split_whitespace().next() == Some("__page_next")
                    })
                    .ok_or_else(|| {
                        LayoutArrayError::InvalidRequest("missing generated reducer call".into())
                    })
            })
            .transpose()?;
        Ok(PreparedProgram {
            program,
            reducer_pc,
        })
    }
    pub fn error(&self, error: ScriptError) -> ScriptError {
        self.linked.error(error)
    }
}

pub(super) fn prepare(
    definition: &LayoutArrayDefinition,
) -> Result<PreparedSource, LayoutArrayError> {
    let limit = ScriptLimits::default().source_bytes;
    modules::validate_sources(&definition.source, &definition.modules, limit)?;
    if definition.layout.len() > 2304
        || crate::name_scope::reference("", &definition.layout).is_err()
    {
        return invalid("invalid layout reference or more than 2304 bytes");
    }
    if definition.arguments.len()
        + usize::from(definition.index_argument)
        + usize::from(definition.carry.is_some())
        > 8
    {
        return invalid("at most eight layout arguments are allowed");
    }
    let mut values = Variables::default();
    if definition.index_argument || definition.carry.is_some() {
        values.assign("__page_index".into(), u64::MAX.into(), 0)?;
    }
    if let Some(carry) = &definition.carry {
        if carry.reducer.len() > 2304 || crate::name_scope::reference("", &carry.reducer).is_err() {
            return invalid("invalid state reducer reference or more than 2304 bytes");
        }
        CarriedState::validate(&carry.initial).map_err(LayoutArrayError::InvalidRequest)?;
        values.assign("__page_state".into(), carry.initial.clone(), 0)?;
    }
    for (index, value) in definition.arguments.iter().enumerate() {
        value.validate().map_err(LayoutArrayError::InvalidRequest)?;
        values.assign(format!("__page_arg{index}"), value.clone(), 0)?;
    }
    let declarations = modules::link(&definition.source, &definition.modules, limit, None)?;
    let program = program::compile(&declarations.text, Some(&declarations))
        .map_err(|e| declarations.error(e))?;
    let mut pc = 0;
    while pc < program.lines.len() {
        match program.declaration_end(pc) {
            Some(end) => pc = end + 1,
            None => return invalid("layout array source must contain declarations/imports only"),
        }
    }
    let mut source = definition.source.clone();
    source.push_str(&format!("\nfield_layout __page_item {}", definition.layout));
    if definition.index_argument {
        source.push_str(" $__page_index");
    }
    if definition.carry.is_some() {
        source.push_str(" $__page_state");
    }
    for index in 0..definition.arguments.len() {
        source.push_str(&format!(" $__page_arg{index}"));
    }
    source.push('\n');
    let reducer_line = definition.carry.as_ref().map(|carry| {
        let line = source.lines().count() + 1;
        source.push_str(&format!(
            "call __page_next {} $__page_state $__page_item $__page_index\n",
            carry.reducer
        ));
        line
    });
    let linked = modules::link(&source, &definition.modules, limit, None)?;
    let source = PreparedSource {
        linked,
        reducer_line,
    };
    source.compile()?;
    Ok(source)
}

struct RecordView<'a, V> {
    view: &'a V,
    start: u64,
    limit: u64,
    bytes: AtomicUsize,
    end: AtomicU64,
}
impl<V: ByteView> ByteView for RecordView<'_, V> {
    fn len(&self) -> u64 {
        self.limit
    }
    fn revision(&self) -> u64 {
        self.view.revision()
    }
    fn source_id(&self) -> SourceId {
        self.view.source_id()
    }
    fn source_generation(&self) -> u64 {
        self.view.source_generation()
    }
    fn source_is_current(&self) -> bool {
        self.view.source_is_current()
    }
    fn document_instance_id(&self) -> Option<u64> {
        self.view.document_instance_id()
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        if offset < self.start
            || offset
                .checked_add(output.len() as u64)
                .is_none_or(|end| end > self.len())
        {
            return Err(DocumentError::OutOfBounds);
        }
        if output.is_empty() {
            return Ok(0);
        }
        let (bytes, available) = self.view.read_with_availability(offset, output.len())?;
        self.bytes.fetch_add(bytes.len(), Ordering::Relaxed);
        if bytes.len() > output.len()
            || bytes.len() != available.len()
            || available.iter().any(|byte| !*byte)
        {
            return Err(DocumentError::Source(crate::SourceError::Unreadable));
        }
        self.end
            .fetch_max(offset + bytes.len() as u64, Ordering::Relaxed);
        output[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}

pub(in crate::script) struct Attempt {
    pub(super) result: Result<(LayoutArrayItem, Option<CarriedState>), ScriptError>,
    pub(super) statements: usize,
    pub(super) bytes_read: usize,
}

pub(super) struct RecordArguments<'a> {
    pub fixed: &'a [ScriptValue],
    pub index_argument: bool,
    pub carry: Option<&'a ScriptValue>,
}

pub(in crate::script) struct RecordBounds {
    pub position: LayoutArrayPosition,
    pub end: u64,
}

pub(super) fn item(
    view: &impl ByteView,
    prepared: &PreparedProgram<'_>,
    args: RecordArguments<'_>,
    bounds: RecordBounds,
    limits: ScriptLimits,
    cancel: Option<&AtomicBool>,
) -> Attempt {
    let mut initial = args
        .fixed
        .iter()
        .enumerate()
        .map(|(index, value)| (format!("__page_arg{index}"), value.clone()))
        .collect::<BTreeMap<_, _>>();
    if args.index_argument || args.carry.is_some() {
        initial.insert("__page_index".into(), bounds.position.index.into());
    }
    if let Some(carry) = args.carry {
        initial.insert("__page_state".into(), carry.clone());
    }
    execute_record(
        view,
        &prepared.program,
        RecordInvocation {
            initial,
            entry: None,
            reducer_pc: prepared.reducer_pc,
        },
        bounds,
        limits,
        cancel,
    )
}

pub(in crate::script) fn local_item(
    view: &impl ByteView,
    program: &program::ScriptProgram<'_>,
    entry: LayoutEntry<'_>,
    bounds: RecordBounds,
    limits: ScriptLimits,
    cancel: Option<&AtomicBool>,
) -> Attempt {
    execute_record(
        view,
        program,
        RecordInvocation {
            initial: BTreeMap::new(),
            entry: Some(entry),
            reducer_pc: None,
        },
        bounds,
        limits,
        cancel,
    )
}

struct RecordInvocation<'a> {
    initial: BTreeMap<String, ScriptValue>,
    entry: Option<LayoutEntry<'a>>,
    reducer_pc: Option<usize>,
}

fn execute_record(
    view: &impl ByteView,
    program: &program::ScriptProgram<'_>,
    invocation: RecordInvocation<'_>,
    bounds: RecordBounds,
    limits: ScriptLimits,
    cancel: Option<&AtomicBool>,
) -> Attempt {
    let position = bounds.position;
    let record = RecordView {
        view,
        start: position.offset,
        limit: bounds.end,
        bytes: AtomicUsize::new(0),
        end: AtomicU64::new(position.offset),
    };
    let session = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: String::new(),
        source_generation: view.source_generation(),
    };
    // Record decoding must not depend on host/session metadata or region labels.
    let environment = ScriptEnvironment::capture(
        &record,
        session,
        ScriptPermissions {
            read_bytes: true,
            ..Default::default()
        },
    );
    let mut statements = 0;
    let result = execute_prepared_program(
        &record,
        program,
        ExecutionSeed {
            cursor: position.offset,
            values: invocation.initial,
            binding: AnalysisDocumentBinding::capture(&record),
            value_only_from: invocation.reducer_pc,
            record: true,
            entry: invocation.entry,
        },
        limits,
        ExecutionHooks {
            linked: None,
            environment: Some(&environment),
            cancellation: cancel,
            debug: None,
        },
        |done, _| statements = done,
    )
    .and_then(|mut execution| {
        if execution.cursor < position.offset
            || execution.cursor < record.end.load(Ordering::Relaxed)
        {
            return Err(super::super::value::value_error(
                0,
                "layout cursor must cover its record reads and cannot move backwards",
            ));
        }
        if execution.structure.len() != 1 || !execution.planned_edits().is_empty() {
            return Err(super::super::value::value_error(
                0,
                "layout must produce one read-only record",
            ));
        }
        let mut field = execution.structure.remove(0);
        let value = execution
            .values
            .remove("__page_item")
            .expect("layout returns its observed record");
        let size = execution.cursor - position.offset;
        if field.offset != position.offset
            || field.size != size
            || !within(&field, position.offset, execution.cursor)
        {
            return Err(super::super::value::value_error(
                0,
                "layout fields must stay inside their sequential record extent",
            ));
        }
        let old = field.path.clone();
        let path = format!("items[{}]", position.index);
        rebase(&mut field, &old, &path);
        field.name = format!("[{}]", position.index);
        let state = if let Some(reducer_pc) = invocation.reducer_pc {
            let next = execution
                .values
                .remove("__page_next")
                .expect("validated reducer returns a value");
            Some(CarriedState::new(next).map_err(|message| {
                super::super::value::value_error(program.lines[reducer_pc].line_number, message)
            })?)
        } else {
            None
        };
        Ok((
            LayoutArrayItem {
                index: position.index,
                offset: position.offset,
                size,
                value,
                field,
            },
            state,
        ))
    });
    Attempt {
        result,
        statements,
        bytes_read: record.bytes.load(Ordering::Relaxed),
    }
}

fn within(field: &StructureField, start: u64, end: u64) -> bool {
    field.offset >= start
        && field
            .offset
            .checked_add(field.size)
            .is_some_and(|at| at <= end)
        && field.children.iter().all(|field| within(field, start, end))
}
fn rebase(field: &mut StructureField, old: &str, new: &str) {
    let suffix = field
        .path
        .strip_prefix(old)
        .expect("fields retain their generated root");
    field.path = format!("{new}{suffix}");
    for child in &mut field.children {
        rebase(child, old, new);
    }
}
pub(super) fn is_budget_error(error: &ScriptError) -> bool {
    match error {
        ScriptError::StatementLimit { .. } | ScriptError::AccessLimit { .. } => true,
        ScriptError::Module { error, .. } => is_budget_error(error),
        _ => false,
    }
}
pub(super) fn field_nodes(field: &StructureField) -> usize {
    1 + field.children.iter().map(field_nodes).sum::<usize>()
}
pub(super) fn retained_bytes(item: &LayoutArrayItem) -> Result<usize, LayoutArrayError> {
    // Includes the full typed value, all display/range metadata and JSON escaping.
    Ok(serde_json::to_vec(item)?.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepared_execution_retains_the_entry_binding_instead_of_blessing_a_new_revision() {
        let source = "let x 1";
        let program = program::compile(source, None).unwrap();
        let mut document =
            crate::Document::new(std::sync::Arc::new(crate::MemorySource::new(vec![0])));
        let seed = ExecutionSeed {
            cursor: 0,
            values: BTreeMap::new(),
            binding: AnalysisDocumentBinding::capture(&document),
            value_only_from: None,
            record: false,
            entry: None,
        };
        document.overwrite(0, &[1]).unwrap();
        assert!(matches!(
            execute_prepared_program(
                &document,
                &program,
                seed,
                ScriptLimits::default(),
                ExecutionHooks {
                    linked: None,
                    environment: None,
                    cancellation: None,
                    debug: None
                },
                |_, _| {}
            ),
            Err(ScriptError::StaleDocument)
        ));
    }
}
