use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use super::control_flow::{ControlFlow, LayoutStep};
use super::{assignment, fields, lazy_arrays, variables::Variables, writes};
use crate::alignment;
use crate::{ByteView, Document};

use super::debugging::{Debugger, ScriptDebugControl, ScriptDebugState};
use super::operations::{
    NulReadBound, append_output, apply_overlay, charge, check_range, coalesce_overlay,
    escape_ascii, escape_text, escape_utf8, hex, length, read_exact, read_nul_terminated,
    read_scalar, scalar_at_base, scalar_size,
};
use super::parsing::{move_cursor, number, offset_and_hex, signed_number, words};
use super::program;
use super::results::{self, PublishContext, PublishedResults};
use super::search::{self, SearchContext};
use super::{
    ScriptDocumentBinding, ScriptEnvironment, ScriptError, ScriptExecution, ScriptLimits,
    ScriptRequest,
};

pub fn execute_script(
    view: &impl ByteView,
    source: &str,
    initial_cursor: u64,
    limits: ScriptLimits,
    cancellation: Option<&AtomicBool>,
) -> Result<ScriptExecution, ScriptError> {
    execute_script_with_progress(
        view,
        source,
        initial_cursor,
        limits,
        cancellation,
        |_, _| {},
    )
}

/// Trusted local shortcut that applies resource limits but no host capability
/// checks. Untrusted transports must use `execute_script_request_in_environment`.
pub fn execute_script_request(
    view: &impl ByteView,
    request: &ScriptRequest,
    cancellation: Option<&AtomicBool>,
) -> Result<ScriptExecution, ScriptError> {
    execute_script_request_with_progress(view, request, None, cancellation, |_, _| {})
}

/// Executes a JSON-safe request with host-granted metadata, region and edit
/// permissions. The request cannot grant itself additional capabilities.
pub fn execute_script_request_in_environment(
    view: &impl ByteView,
    request: &ScriptRequest,
    environment: &ScriptEnvironment,
    cancellation: Option<&AtomicBool>,
) -> Result<ScriptExecution, ScriptError> {
    execute_script_request_with_progress(view, request, Some(environment), cancellation, |_, _| {})
}

/// Executes a script and reports statement progress through a bounded callback.
/// The callback reports main statement visits and cumulative work after each
/// lazy-array batch. It never receives values greater than `limits.statements`.
pub fn execute_script_with_progress(
    view: &impl ByteView,
    source: &str,
    initial_cursor: u64,
    limits: ScriptLimits,
    cancellation: Option<&AtomicBool>,
    progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    execute_script_inner(
        view,
        source,
        initial_cursor,
        limits,
        ExecutionHooks {
            linked: None,
            environment: None,
            cancellation,
            debug: None,
        },
        progress,
    )
}

pub fn execute_script_with_progress_in_environment(
    view: &impl ByteView,
    source: &str,
    initial_cursor: u64,
    limits: ScriptLimits,
    environment: &ScriptEnvironment,
    cancellation: Option<&AtomicBool>,
    progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    execute_script_inner(
        view,
        source,
        initial_cursor,
        limits,
        ExecutionHooks {
            linked: None,
            environment: Some(environment),
            cancellation,
            debug: None,
        },
        progress,
    )
}

pub(super) struct ExecutionHooks<'a> {
    pub linked: Option<&'a super::modules::LinkedSource>,
    pub environment: Option<&'a ScriptEnvironment>,
    pub cancellation: Option<&'a AtomicBool>,
    pub debug: Option<ScriptDebugControl<'a>>,
}

/// Execute a complete immutable source bundle. Libraries share all execution
/// limits and permissions; linking cannot open files or grant capabilities.
pub fn execute_script_request_with_progress(
    view: &impl ByteView,
    request: &ScriptRequest,
    environment: Option<&ScriptEnvironment>,
    cancellation: Option<&AtomicBool>,
    progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    let linked = super::modules::link(
        &request.source,
        &request.modules,
        request.limits.bounded().source_bytes,
        cancellation,
    )?;
    let mut execution = execute_script_inner(
        view,
        &linked.text,
        request.initial_cursor,
        request.limits.bounded(),
        ExecutionHooks {
            linked: Some(&linked),
            environment,
            cancellation,
            debug: None,
        },
        progress,
    )
    .map_err(|error| linked.error(error))?;
    execution.modules = linked.modules;
    Ok(execution)
}

pub(super) fn execute_script_inner(
    view: &impl ByteView,
    source: &str,
    initial_cursor: u64,
    limits: ScriptLimits,
    hooks: ExecutionHooks<'_>,
    progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    let binding = ScriptDocumentBinding::capture(view);
    if hooks
        .cancellation
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Err(ScriptError::Cancelled);
    }
    if let Some(environment) = hooks.environment {
        environment.validate(view)?;
    }
    if source.len() > limits.source_bytes {
        return Err(ScriptError::SourceLimit {
            limit: limits.source_bytes,
        });
    }
    if let Some(import) = super::modules::script_imports(source)?.first() {
        return Err(super::value::value_error(
            import.line,
            "imports require a ScriptRequest with host-provided module sources",
        ));
    }
    let program = program::compile(source, hooks.linked)?;
    execute_prepared_program(
        view,
        &program,
        ExecutionSeed {
            cursor: initial_cursor,
            values: BTreeMap::new(),
            binding,
            value_only_from: None,
            record: false,
            entry: None,
        },
        limits,
        hooks,
        progress,
    )
}

/// Internal execution entry for an already validated immutable program. Array
/// indexing compiles once per batch, not once per skipped/returned record.
pub(super) struct LayoutEntry<'a> {
    pub function: &'a program::ScriptFunction,
    pub args: &'a [super::ScriptValue],
    pub line: usize,
}

pub(super) struct ExecutionSeed<'a> {
    pub cursor: u64,
    pub values: BTreeMap<String, super::ScriptValue>,
    pub binding: ScriptDocumentBinding,
    /// Host-only terminal phase. Its restrictions persist into called bodies.
    pub value_only_from: Option<usize>,
    pub record: bool,
    pub entry: Option<LayoutEntry<'a>>,
}

pub(super) fn execute_prepared_program(
    view: &impl ByteView,
    program: &program::ScriptProgram<'_>,
    seed: ExecutionSeed<'_>,
    limits: ScriptLimits,
    hooks: ExecutionHooks<'_>,
    mut progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    let ExecutionHooks {
        linked: _,
        environment,
        cancellation,
        debug,
    } = hooks;
    if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(ScriptError::Cancelled);
    }
    let binding = seed.binding;
    if !binding.matches(view) {
        return Err(ScriptError::StaleDocument);
    }
    if let Some(environment) = environment {
        environment.validate(view)?;
    }
    let mut debugger = debug
        .map(|control| Debugger::new(control, program))
        .transpose()?;
    let mut overlay = BTreeMap::<u64, u8>::new();
    let mut overlay_revision = 0;
    let mut variables = Variables::with_types(program.types.clone());
    for (name, value) in seed.values {
        variables.assign(name, value, 0)?;
    }
    let mut output = String::new();
    let mut published = PublishedResults::new(limits.output_bytes);
    let mut cursor = seed.cursor.min(view.len());
    let mut statements = 0_usize;
    let mut accessed = 0_usize;
    let mut flow = ControlFlow::default();
    let mut pc = 0;
    let mut value_only = false;
    if let Some(entry) = seed.entry {
        pc = flow.enter_record(
            entry.function,
            entry.args,
            &mut variables,
            entry.line,
            program.lines.len(),
        )?;
        published.begin_layout(
            "__page_item",
            &entry.function.name,
            cursor,
            entry.line,
            &variables,
            super::structure::LayoutGeometry {
                union: entry.function.kind == program::CallableKind::UnionLayout,
                member: false,
            },
        )?;
    }

    while pc < program.lines.len() {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(ScriptError::Cancelled);
        }
        // Definitions are metadata, not visited or executed top-level commands.
        if let Some(end) = program.declaration_end(pc) {
            pc = end + 1;
            continue;
        }
        let instruction = &program.lines[pc];
        variables.set_namespace(instruction.namespace);
        let line_number = instruction.line_number;
        let command = instruction.command;
        let rest = instruction.rest;
        let command_name = &instruction.command_name;
        value_only |= seed.value_only_from == Some(pc);
        // Refresh once per statement, before flow predicates/call arguments.
        // Reducers stay value-only, including their nested function scopes.
        variables.set_position(if value_only {
            None
        } else {
            Some(
                super::position::Position::new(cursor, view.len())
                    .map_err(|message| super::value::value_error(line_number, message))?,
            )
        });
        if statements >= limits.statements {
            return Err(ScriptError::StatementLimit {
                limit: limits.statements,
            });
        }
        let branch_active = flow.active();
        if value_only && branch_active && !value_only_command(command_name) {
            return Err(ScriptError::PermissionDenied {
                line: line_number,
                capability: "layout_array_reducer_value_only",
            });
        }
        if seed.record
            && branch_active
            && (lazy_arrays::command(command_name)
                || command_name == "let" && lazy_arrays::assignment(rest).is_some())
        {
            return Err(ScriptError::PermissionDenied {
                line: line_number,
                capability: "nested_array_view",
            });
        }
        let debug_boundary = flow.debug_boundary(command_name);
        if debug_boundary
            && let Some(debugger) = &mut debugger
            && let Some(reason) = debugger.reason(line_number, flow.call_depth())
        {
            if !binding.matches(view) {
                return Err(ScriptError::StaleDocument);
            }
            debugger.pause(ScriptDebugState {
                namespace: variables.namespace().into(),
                binding,
                reason,
                line: line_number,
                source: None,
                sources: BTreeMap::new(),
                statement: if rest.is_empty() {
                    command.to_owned()
                } else {
                    format!("{command} {rest}")
                },
                branch_active,
                cursor,
                statements,
                bytes_accessed: accessed,
                bytes_planned: overlay.len(),
                variables: variables.clone(),
                values: variables.values().clone(),
                types: program.types.definitions().clone(),
                frames: flow.debug_stack(line_number, &variables),
                output: output.clone(),
                results: published.values().to_vec(),
                structure: published.structure_snapshot(cursor),
            })?;
            // A suspended worker may outlive its source or receive cancellation
            // while a host is collecting a command. Never execute after either.
            if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(ScriptError::Cancelled);
            }
            if !binding.matches(view) {
                return Err(ScriptError::StaleDocument);
            }
        }
        statements += 1;
        progress(statements, limits.statements);
        if let Some(step) = flow.dispatch(
            instruction,
            pc,
            program,
            &mut variables,
            published.structure_depth(),
        )? {
            if let Some(depth) = step.structure_depth {
                published.close_structures(depth, &mut cursor, line_number)?;
            }
            match step.layout {
                Some(LayoutStep::Begin {
                    name,
                    type_name,
                    geometry,
                }) => {
                    if environment.is_some_and(|context| !context.permissions.read_bytes) {
                        return Err(ScriptError::PermissionDenied {
                            line: line_number,
                            capability: "read_bytes",
                        });
                    }
                    published.begin_layout(
                        &name,
                        &type_name,
                        cursor,
                        line_number,
                        &variables,
                        geometry,
                    )?;
                }
                Some(LayoutStep::Finish { name }) => {
                    let value = published.finish_layout(&mut cursor, line_number)?;
                    variables.assign(name, value, line_number)?;
                }
                None => {}
            }
            published.observe_cursor(cursor, line_number)?;
            pc = step.next;
            continue;
        }
        if is_edit_command(command_name)
            && environment.is_some_and(|context| !context.permissions.edit_overlay)
        {
            return Err(ScriptError::PermissionDenied {
                line: line_number,
                capability: "edit_overlay",
            });
        }
        if is_read_command(command_name, rest)
            && environment.is_some_and(|context| !context.permissions.read_bytes)
        {
            return Err(ScriptError::PermissionDenied {
                line: line_number,
                capability: "read_bytes",
            });
        }
        match command_name.as_str() {
            "let" | "field_item"
                if command_name == "field_item"
                    || !value_only && lazy_arrays::assignment(rest).is_some() =>
            {
                let mut work = lazy_arrays::Work {
                    view,
                    overlay: &overlay,
                    overlay_revision,
                    binding,
                    limits,
                    statements: &mut statements,
                    accessed: &mut accessed,
                    cancel: cancellation,
                    progress: &mut progress,
                };
                if command_name == "field_item" {
                    lazy_arrays::run_field(
                        rest,
                        line_number,
                        program,
                        &mut variables,
                        &mut published,
                        &mut work,
                    )?;
                } else {
                    lazy_arrays::run_assignment(
                        rest,
                        line_number,
                        program,
                        &mut variables,
                        &mut work,
                    )?;
                }
            }
            name if lazy_arrays::command(name) => {
                lazy_arrays::declare(name, rest, line_number, &mut variables, binding)?;
            }
            "struct" | "array" => published.begin_structure(
                rest,
                command_name == "array",
                cursor,
                line_number,
                &variables,
            )?,
            "endstruct" | "endarray" => published.close_structures(
                published.structure_depth() - 1,
                &mut cursor,
                line_number,
            )?,
            field_command if fields::is_command(field_command) => {
                let (name, value) = fields::run(
                    field_command,
                    rest,
                    line_number,
                    &mut PublishContext {
                        view,
                        overlay: &overlay,
                        variables: &variables,
                        accessed: &mut accessed,
                        access_limit: limits.bytes_accessed,
                        cursor: &mut cursor,
                        published: &mut published,
                    },
                )?;
                published.capture_field(&name, &value, line_number)?;
                variables.assign(name, value, line_number)?;
            }
            publish_command if results::is_command(publish_command) => results::run(
                publish_command,
                rest,
                line_number,
                &mut PublishContext {
                    view,
                    overlay: &overlay,
                    variables: &variables,
                    accessed: &mut accessed,
                    access_limit: limits.bytes_accessed,
                    cursor: &mut cursor,
                    published: &mut published,
                },
            )?,
            "let" if value_only => assignment::run_value_only(rest, line_number, &mut variables)?,
            "let" => assignment::run(
                rest,
                line_number,
                &mut assignment::AssignmentContext {
                    view,
                    overlay: &overlay,
                    variables: &mut variables,
                    cursor: &mut cursor,
                    accessed: &mut accessed,
                    access_limit: limits.bytes_accessed,
                    environment,
                },
            )?,
            "seek" => {
                let arguments = words(rest, 1, line_number)?;
                let target = number(arguments[0], line_number, &variables)?;
                if target > view.len() {
                    return Err(ScriptError::OutOfBounds { line: line_number });
                }
                cursor = target;
            }
            "skip" => {
                let arguments = words(rest, 1, line_number)?;
                cursor = move_cursor(
                    cursor,
                    signed_number(arguments[0], line_number, &variables)?,
                    view.len(),
                    line_number,
                )?;
            }
            "align" => {
                let arguments = words(rest, 1, line_number)?;
                let boundary = number(arguments[0], line_number, &variables)?;
                if !alignment::valid_boundary(boundary) {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "alignment must be a power of two in 2..=4096".into(),
                    });
                }
                let target = alignment::align_up(cursor, boundary)
                    .ok_or(ScriptError::OutOfBounds { line: line_number })?;
                if target > view.len() {
                    return Err(ScriptError::OutOfBounds { line: line_number });
                }
                cursor = target;
            }
            "tell" => {
                if !rest.is_empty() {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "tell does not accept arguments".to_owned(),
                    });
                }
                append_output(&mut output, &format!("0x{cursor:X}"), limits.output_bytes)?;
            }
            "session" => {
                words(rest, 0, line_number)?;
                let context = require_environment(environment, line_number, "inspect_session")?;
                let summary = serde_json::json!({
                    "metadata": &context.session,
                    "length": view.len(),
                });
                append_output(&mut output, &summary.to_string(), limits.output_bytes)?;
            }
            "region_count" => {
                words(rest, 0, line_number)?;
                let context = require_environment(environment, line_number, "inspect_regions")?;
                let summary = serde_json::json!({
                    "count": context.regions.len(),
                    "truncated": context.regions_truncated,
                });
                append_output(&mut output, &summary.to_string(), limits.output_bytes)?;
            }
            "region" => {
                let arguments = words(rest, 1, line_number)?;
                let index = number(arguments[0], line_number, &variables)?;
                let context = require_environment(environment, line_number, "inspect_regions")?;
                let region = usize::try_from(index)
                    .ok()
                    .and_then(|index| context.regions.get(index))
                    .ok_or(ScriptError::OutOfBounds { line: line_number })?;
                let encoded = serde_json::to_string(region).expect("serializable source region");
                append_output(&mut output, &encoded, limits.output_bytes)?;
            }
            "region_at" => {
                let arguments = words(rest, 1, line_number)?;
                let offset = number(arguments[0], line_number, &variables)?;
                if offset > view.len() {
                    return Err(ScriptError::OutOfBounds { line: line_number });
                }
                let context = require_environment(environment, line_number, "inspect_regions")?;
                let region = context.regions.iter().find(|region| {
                    offset >= region.start && offset < region.start.saturating_add(region.len)
                });
                let encoded = serde_json::to_string(&region).expect("serializable source region");
                append_output(&mut output, &encoded, limits.output_bytes)?;
            }
            scalar_command if scalar_size(scalar_command).is_some() => {
                if !rest.is_empty() {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: format!("{scalar_command} does not accept arguments"),
                    });
                }
                let value = read_scalar(
                    view,
                    &overlay,
                    scalar_command,
                    cursor,
                    line_number,
                    &mut accessed,
                    limits.bytes_accessed,
                )?;
                append_output(
                    &mut output,
                    &format!("0x{cursor:X} {scalar_command} {value}"),
                    limits.output_bytes,
                )?;
                cursor += scalar_size(scalar_command).expect("matched above") as u64;
            }
            scalar_command if scalar_at_base(scalar_command).is_some() => {
                let arguments = words(rest, 1, line_number)?;
                let offset = number(arguments[0], line_number, &variables)?;
                let base = scalar_at_base(scalar_command).expect("matched above");
                let value = read_scalar(
                    view,
                    &overlay,
                    base,
                    offset,
                    line_number,
                    &mut accessed,
                    limits.bytes_accessed,
                )?;
                append_output(
                    &mut output,
                    &format!("0x{offset:X} {scalar_command} {value}"),
                    limits.output_bytes,
                )?;
            }
            "read" | "read_next" | "read_ascii" | "read_ascii_next" | "read_utf8"
            | "read_utf8_next" | "read_utf16le" | "read_utf16le_next" => {
                let sequential = command_name.ends_with("_next");
                let arguments = words(rest, if sequential { 1 } else { 2 }, line_number)?;
                let offset = if sequential {
                    cursor
                } else {
                    number(arguments[0], line_number, &variables)?
                };
                let requested =
                    length(arguments[usize::from(!sequential)], line_number, &variables)?;
                let byte_length = if command_name.starts_with("read_utf16le") {
                    requested
                        .checked_mul(2)
                        .ok_or_else(|| ScriptError::Syntax {
                            line: line_number,
                            message: "UTF-16 code-unit count is too large".to_owned(),
                        })?
                } else {
                    requested
                };
                check_range(view.len(), offset, byte_length, line_number)?;
                charge(&mut accessed, byte_length, limits.bytes_accessed)?;
                let mut bytes = read_exact(view, offset, byte_length, line_number)?;
                apply_overlay(&overlay, offset, &mut bytes);
                let display = if command_name.starts_with("read_utf16le") {
                    let units = bytes
                        .chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .collect::<Vec<_>>();
                    escape_text(&String::from_utf16_lossy(&units))
                } else if command_name.starts_with("read_utf8") {
                    escape_utf8(&bytes)
                } else if command_name.starts_with("read_ascii") {
                    escape_ascii(&bytes)
                } else {
                    hex(&bytes)
                };
                append_output(&mut output, &display, limits.output_bytes)?;
                if sequential {
                    cursor = offset + byte_length as u64;
                }
            }
            "read_ascii_z"
            | "read_utf8_z"
            | "read_utf16le_z"
            | "read_ascii_z_next"
            | "read_utf8_z_next"
            | "read_utf16le_z_next" => {
                let sequential = command_name.ends_with("_next");
                let unit_width: usize = if command_name.starts_with("read_utf16le") {
                    2
                } else {
                    1
                };
                let arguments = words(rest, if sequential { 1 } else { 2 }, line_number)?;
                let offset = if sequential {
                    cursor
                } else {
                    number(arguments[0], line_number, &variables)?
                };
                let maximum_units =
                    length(arguments[usize::from(!sequential)], line_number, &variables)?;
                if maximum_units == 0 {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "NUL-terminated read requires a positive maximum".to_owned(),
                    });
                }
                let maximum =
                    maximum_units
                        .checked_mul(unit_width)
                        .ok_or_else(|| ScriptError::Syntax {
                            line: line_number,
                            message: "NUL-terminated read maximum is too large".to_owned(),
                        })?;
                let (bytes, consumed) = read_nul_terminated(
                    view,
                    &overlay,
                    offset,
                    NulReadBound {
                        max_bytes: maximum,
                        unit_width,
                    },
                    line_number,
                    &mut accessed,
                    limits.bytes_accessed,
                )?;
                let display = if unit_width == 2 {
                    let units = bytes
                        .chunks_exact(2)
                        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                        .collect::<Vec<_>>();
                    escape_text(&String::from_utf16_lossy(&units))
                } else if command_name.starts_with("read_utf8") {
                    escape_utf8(&bytes)
                } else {
                    escape_ascii(&bytes)
                };
                append_output(&mut output, &display, limits.output_bytes)?;
                if sequential {
                    cursor = offset + consumed as u64;
                }
            }
            write_command if writes::is_command(write_command) => writes::run(
                write_command,
                rest,
                line_number,
                &mut writes::WriteContext {
                    view,
                    overlay: &mut overlay,
                    variables: &variables,
                    accessed: &mut accessed,
                    access_limit: limits.bytes_accessed,
                },
            )?,
            search_command if search::is_search_command(search_command) => search::run(
                search_command,
                rest,
                line_number,
                &mut SearchContext {
                    view,
                    overlay: &overlay,
                    variables: &variables,
                    limits,
                    accessed: &mut accessed,
                    output: &mut output,
                    cursor: &mut cursor,
                    cancellation,
                },
            )?,
            "assert_value" => {
                if !super::conditions::evaluate(rest, line_number, &variables)? {
                    return Err(ScriptError::ConditionFailed { line: line_number });
                }
            }
            "assert" => {
                let (offset, expected) = offset_and_hex(rest, line_number, &variables)?;
                check_range(view.len(), offset, expected.len(), line_number)?;
                charge(&mut accessed, expected.len(), limits.bytes_accessed)?;
                let mut actual = read_exact(view, offset, expected.len(), line_number)?;
                apply_overlay(&overlay, offset, &mut actual);
                for (index, (&expected, &actual)) in expected.iter().zip(&actual).enumerate() {
                    if expected != actual {
                        return Err(ScriptError::AssertionFailed {
                            line: line_number,
                            offset: offset + index as u64,
                            expected,
                            actual,
                        });
                    }
                }
            }

            "cursor" => {
                if rest.is_empty() {
                    append_output(&mut output, &format!("0x{cursor:X}"), limits.output_bytes)?;
                } else {
                    let arguments = words(rest, 1, line_number)?;
                    let target = number(arguments[0], line_number, &variables)?;
                    if target > view.len() {
                        return Err(ScriptError::OutOfBounds { line: line_number });
                    }
                    cursor = target;
                }
            }
            "message" => append_output(&mut output, rest, limits.output_bytes)?,
            "message_value" => {
                let value = super::parsing::value(rest, line_number, &variables)?;
                let text = match value {
                    super::ScriptValue::Text { value } | super::ScriptValue::Float { value } => {
                        value
                    }
                    super::ScriptValue::Unsigned { value } => value.to_string(),
                    super::ScriptValue::Signed { value } => value.to_string(),
                    super::ScriptValue::Bytes { value } => hex(&value),
                    super::ScriptValue::Array { .. } | super::ScriptValue::Record { .. } => {
                        serde_json::to_string(&value).map_err(ScriptError::Json)?
                    }
                };
                append_output(&mut output, &text, limits.output_bytes)?;
            }
            other => {
                return Err(ScriptError::UnknownCommand {
                    line: line_number,
                    command: other.to_owned(),
                });
            }
        }
        if is_edit_command(command_name) {
            overlay_revision += 1;
        }
        published.observe_cursor(cursor, line_number)?;
        pc += 1;
    }

    if !binding.matches(view) {
        return Err(ScriptError::StaleDocument);
    }
    if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(ScriptError::Cancelled);
    }
    let edits = coalesce_overlay(overlay);
    let bytes_changed = edits.iter().map(|(_, bytes)| bytes.len()).sum();
    let (results, structure) = published.into_parts();
    Ok(ScriptExecution {
        modules: Vec::new(),
        binding,
        edits,
        output,
        cursor,
        statements,
        bytes_changed,
        variables: variables.clone(),
        values: variables.values().clone(),
        types: program.types.definitions().clone(),
        results,
        structure,
    })
}

pub fn apply_script_execution(
    document: &mut Document,
    execution: &ScriptExecution,
) -> Result<(), ScriptError> {
    if !execution.binding.matches(document) {
        return Err(ScriptError::StaleDocument);
    }
    let mut edits = Vec::with_capacity(execution.edits.len());
    for (offset, inserted) in &execution.edits {
        let removed = document.read(*offset, inserted.len())?;
        edits.push((*offset, removed, inserted.clone()));
    }
    document.commit_batch_overwrites(edits)?;
    Ok(())
}

pub(super) fn require_environment<'a>(
    environment: Option<&'a ScriptEnvironment>,
    line: usize,
    capability: &'static str,
) -> Result<&'a ScriptEnvironment, ScriptError> {
    let allowed = environment.is_some_and(|context| match capability {
        "inspect_session" => context.permissions.inspect_session,
        "inspect_regions" => context.permissions.inspect_regions,
        _ => false,
    });
    if allowed {
        Ok(environment.expect("checked environment presence"))
    } else {
        Err(ScriptError::PermissionDenied { line, capability })
    }
}

fn is_edit_command(command: &str) -> bool {
    writes::is_command(command)
}

fn value_only_command(command: &str) -> bool {
    crate::ComparisonOp::from_script_command(command).is_some()
        || matches!(
            command,
            "let"
                | "if"
                | "while"
                | "endwhile"
                | "assert_value"
                | "call"
                | "return"
                | "endfunction"
                | "else"
                | "endif"
                | "repeat"
                | "endrepeat"
                | "break"
                | "continue"
        )
}

fn is_read_command(command: &str, rest: &str) -> bool {
    search::is_search_command(command)
        || results::requires_read(command)
        || fields::is_command(command)
        || matches!(
            command,
            "read"
                | "read_next"
                | "read_ascii"
                | "read_ascii_next"
                | "read_ascii_z"
                | "read_ascii_z_next"
                | "read_utf8"
                | "read_utf8_next"
                | "read_utf8_z"
                | "read_utf8_z_next"
                | "read_utf16le"
                | "read_utf16le_next"
                | "read_utf16le_z"
                | "read_utf16le_z_next"
                | "assert"
                | "copy"
                | "xor"
                | "packed_view"
                | "layout_view"
                | "layout_view_indexed"
                | "field_item"
        )
        || scalar_size(command).is_some()
        || scalar_at_base(command).is_some()
        || command == "let" && assignment::requires_read(rest)
}
