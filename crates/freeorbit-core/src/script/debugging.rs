//! Transport-neutral debugger policy. The host owns suspension and cancellation;
//! the interpreter owns all state and never commits while stepping.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use super::program::ScriptProgram;
use super::runtime::{ExecutionHooks, execute_script_inner};
use super::{
    ScriptDocumentBinding, ScriptEnvironment, ScriptError, ScriptExecution, ScriptRequest,
    ScriptResult,
};
use crate::ByteView;

pub const MAX_SCRIPT_BREAKPOINTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptDebugOptions {
    /// One-based source lines. Blank/comment lines are rejected, not relocated.
    #[serde(default)]
    pub breakpoints: Vec<usize>,
    /// Library path to one-based lines. Root breakpoints remain unchanged.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub module_breakpoints: BTreeMap<String, Vec<usize>>,
    #[serde(default = "default_pause_on_entry")]
    pub pause_on_entry: bool,
}

fn default_pause_on_entry() -> bool {
    true
}

impl Default for ScriptDebugOptions {
    fn default() -> Self {
        Self {
            breakpoints: Vec::new(),
            module_breakpoints: BTreeMap::new(),
            pause_on_entry: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptDebugCommand {
    Step,
    StepOver,
    StepOut,
    Continue,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptDebugReason {
    Entry,
    Step,
    Breakpoint,
    Pause,
}

/// State before the indicated statement. Values include preceding overlay edits;
/// neither a pause state nor its serialized representation grants commit authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptDebugState {
    pub binding: ScriptDocumentBinding,
    pub reason: ScriptDebugReason,
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub namespace: String,
    /// Only linked libraries, retained for source display while suspended.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, String>,
    pub statement: String,
    pub branch_active: bool,
    pub cursor: u64,
    pub statements: usize,
    pub bytes_accessed: usize,
    pub bytes_planned: usize,
    pub variables: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, super::ScriptValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, crate::ScalarTypeDefinition>,
    /// Main-to-current frames, each with its own observed local variables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<ScriptDebugFrame>,
    pub output: String,
    pub results: Vec<ScriptResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structure: Vec<crate::StructureField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptDebugFrame {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub namespace: String,
    pub name: String,
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_source: Option<String>,
    pub definition_line: Option<usize>,
    pub variables: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, super::ScriptValue>,
}

impl ScriptDebugState {
    pub fn evaluate_frame_watch(&self, frame: usize, expression: &str) -> Result<u64, ScriptError> {
        let frame = self.frames.get(frame).ok_or_else(|| ScriptError::Syntax {
            line: self.line,
            message: "watch frame is no longer available".into(),
        })?;
        self.value_watch(
            expression,
            frame.line,
            &frame.variables,
            &frame.values,
            &frame.namespace,
        )?
        .unsigned()
        .map_err(|message| super::value::value_error(frame.line, message))
    }
    pub fn is_current(&self, view: &impl ByteView) -> bool {
        self.binding.matches(view)
    }

    /// Evaluate a pure, checked unsigned expression over observed locals. No
    /// byte reads, script commands, cursor movement or assignments are allowed.
    pub fn evaluate_watch(&self, expression: &str) -> Result<u64, ScriptError> {
        self.evaluate_value_watch(expression)?
            .unsigned()
            .map_err(|message| super::value::value_error(self.line, message))
    }

    pub fn evaluate_value_watch(
        &self,
        expression: &str,
    ) -> Result<super::ScriptValue, ScriptError> {
        self.value_watch(
            expression,
            self.line,
            &self.variables,
            &self.values,
            &self.namespace,
        )
    }
    pub fn evaluate_frame_value_watch(
        &self,
        frame: usize,
        expression: &str,
    ) -> Result<super::ScriptValue, ScriptError> {
        let frame = self.frames.get(frame).ok_or_else(|| {
            super::value::value_error(self.line, "watch frame is no longer available")
        })?;
        self.value_watch(
            expression,
            frame.line,
            &frame.variables,
            &frame.values,
            &frame.namespace,
        )
    }

    fn value_watch(
        &self,
        expression: &str,
        line: usize,
        variables: &BTreeMap<String, u64>,
        typed: &BTreeMap<String, super::ScriptValue>,
        namespace: &str,
    ) -> Result<super::ScriptValue, ScriptError> {
        if expression.len() > 1024 || !crate::name_scope::namespace(namespace) {
            return Err(ScriptError::Syntax {
                line,
                message: "watch expression exceeds 1 KiB or has an invalid namespace".into(),
            });
        }
        let count = typed.len().saturating_add(
            variables
                .keys()
                .filter(|name| !typed.contains_key(*name))
                .count(),
        );
        if count > super::MAX_SCRIPT_VARIABLES {
            return Err(super::value::value_error(
                line,
                "watch locals exceed 1024 variables",
            ));
        }
        let mut bytes = 0_usize;
        for (name, value) in typed {
            if !super::operations::valid_variable_name(name) || name.len() > 128 {
                return Err(super::value::value_error(line, "invalid watch local name"));
            }
            value
                .validate()
                .map_err(|message| super::value::value_error(line, message))?;
            bytes = bytes
                .saturating_add(name.len())
                .saturating_add(value.retained_bytes())
                .saturating_add(64);
        }
        for name in variables.keys().filter(|name| !typed.contains_key(*name)) {
            if !super::operations::valid_variable_name(name) || name.len() > 128 {
                return Err(super::value::value_error(line, "invalid watch local name"));
            }
            bytes = bytes.saturating_add(name.len()).saturating_add(72);
        }
        if bytes > super::MAX_SCRIPT_VALUE_BYTES {
            return Err(super::value::value_error(
                line,
                "watch locals exceed 64 KiB storage",
            ));
        }
        let mut values: BTreeMap<_, _> = variables
            .iter()
            .map(|(name, value)| (name.clone(), super::ScriptValue::from(*value)))
            .collect();
        values.extend(typed.clone());
        let types = crate::NamedScalarRegistry::compile(&self.types)
            .map_err(|error| super::value::value_error(line, error.to_string()))?;
        // All frames share the current suspended cursor, not historical caller
        // positions. This uses already-public snapshot data and performs no IO.
        let position = super::position::Position::new(self.cursor, self.binding.length)
            .map_err(|message| super::value::value_error(line, message))?;
        super::value_expr::evaluate_with_types(
            expression,
            &values,
            &types,
            namespace,
            Some(position),
        )
        .map_err(|message| super::value::value_error(line, message))
    }
}

/// A host callback may wait for user input, but must observe cancellation while
/// suspended. `pause_requested` is consumed at the next statement boundary, not
/// in the middle of a positional read. Only one state needs to be retained.
pub struct ScriptDebugControl<'a> {
    pub options: &'a ScriptDebugOptions,
    pub pause_requested: Option<&'a AtomicBool>,
    pub on_pause: &'a mut dyn FnMut(ScriptDebugState) -> Result<ScriptDebugCommand, ScriptError>,
}

/// Debug a bounded request with the same interpreter, permissions and planning
/// semantics as normal execution. By default pauses before the first statement.
pub fn debug_script_with_progress_in_environment<'a>(
    view: &impl ByteView,
    request: &ScriptRequest,
    environment: &'a ScriptEnvironment,
    cancellation: Option<&'a AtomicBool>,
    control: ScriptDebugControl<'a>,
    progress: impl FnMut(usize, usize),
) -> Result<ScriptExecution, ScriptError> {
    let linked = super::modules::link(
        &request.source,
        &request.modules,
        request.limits.bounded().source_bytes,
        cancellation,
    )?;
    if control.options.breakpoints.len().saturating_add(
        control
            .options
            .module_breakpoints
            .values()
            .map(Vec::len)
            .sum::<usize>(),
    ) > MAX_SCRIPT_BREAKPOINTS
    {
        return Err(super::value::value_error(
            1,
            "debugger accepts at most 64 root/library breakpoints",
        ));
    }
    if control.options.module_breakpoints.len() > super::MAX_SCRIPT_MODULES {
        return Err(super::value::value_error(
            1,
            "too many breakpoint module entries",
        ));
    }
    for module in control.options.module_breakpoints.keys() {
        if !linked.modules.contains(module) {
            return Err(super::value::value_error(
                1,
                format!("breakpoint module {module:?} is not linked"),
            ));
        }
    }
    let mut options = control.options.clone();
    if options
        .breakpoints
        .iter()
        .any(|&line| line == 0 || line > request.source.lines().count())
    {
        return Err(super::value::value_error(
            1,
            "root breakpoint is outside the main source",
        ));
    }
    for (module, lines) in &control.options.module_breakpoints {
        if !linked.modules.contains(module) {
            return Err(super::value::value_error(
                1,
                format!("breakpoint module {module:?} is not linked"),
            ));
        }
        for &line in lines {
            let flat = linked.flattened_lines(module, line);
            if flat.is_empty() {
                return Err(super::value::value_error(
                    line,
                    format!("breakpoint source {module:?} is not linked or line is outside it"),
                ));
            }
            options.breakpoints.extend(flat);
        }
    }
    options.module_breakpoints.clear();
    let mut on_pause = |mut state: ScriptDebugState| {
        linked.remap_state(&mut state);
        state.sources = linked
            .modules
            .iter()
            .map(|name| (name.clone(), request.modules[name].clone()))
            .collect();
        (control.on_pause)(state)
    };
    let mut execution = execute_script_inner(
        view,
        &linked.text,
        request.initial_cursor,
        request.limits.bounded(),
        ExecutionHooks {
            linked: Some(&linked),
            environment: Some(environment),
            cancellation,
            debug: Some(ScriptDebugControl {
                options: &options,
                pause_requested: control.pause_requested,
                on_pause: &mut on_pause,
            }),
        },
        progress,
    )
    .map_err(|error| linked.error(error))?;
    execution.modules = linked.modules;
    Ok(execution)
}

pub(super) struct Debugger<'a> {
    control: ScriptDebugControl<'a>,
    breakpoints: BTreeSet<usize>,
    step: StepPolicy,
    entered: bool,
}

enum StepPolicy {
    None,
    Into,
    Over(usize),
    Out(usize),
}

impl<'a> Debugger<'a> {
    pub fn new(
        control: ScriptDebugControl<'a>,
        program: &ScriptProgram<'_>,
    ) -> Result<Self, ScriptError> {
        // The public request is checked against 64 logical locations before
        // expansion. One physical library breakpoint applies to all its aliases.
        if control.options.breakpoints.len()
            > MAX_SCRIPT_BREAKPOINTS * (super::modules::MAX_IMPORTS + 1)
        {
            return Err(ScriptError::Syntax {
                line: 1,
                message: format!("debugger accepts at most {MAX_SCRIPT_BREAKPOINTS} breakpoints"),
            });
        }
        for &line in &control.options.breakpoints {
            if !program.lines.iter().any(|instruction| {
                instruction.line_number == line
                    && !super::types::is_metadata(&instruction.command_name)
            }) {
                return Err(ScriptError::Syntax {
                    line,
                    message: "breakpoint must refer to an executable, non-comment statement".into(),
                });
            }
        }
        let breakpoints = control.options.breakpoints.iter().copied().collect();
        let pause_on_entry = control.options.pause_on_entry;
        Ok(Self {
            control,
            breakpoints,
            step: StepPolicy::None,
            entered: !pause_on_entry,
        })
    }

    pub fn reason(&mut self, line: usize, call_depth: usize) -> Option<ScriptDebugReason> {
        let requested = self
            .control
            .pause_requested
            .is_some_and(|flag| flag.swap(false, Ordering::Relaxed));
        if !self.entered {
            Some(ScriptDebugReason::Entry)
        } else if requested {
            Some(ScriptDebugReason::Pause)
        } else if self.breakpoints.contains(&line) {
            Some(ScriptDebugReason::Breakpoint)
        } else {
            match self.step {
                StepPolicy::Into => Some(ScriptDebugReason::Step),
                StepPolicy::Over(depth) if call_depth <= depth => Some(ScriptDebugReason::Step),
                StepPolicy::Out(depth) if call_depth < depth => Some(ScriptDebugReason::Step),
                _ => None,
            }
        }
    }

    pub fn pause(&mut self, state: ScriptDebugState) -> Result<(), ScriptError> {
        let depth = state.frames.len().saturating_sub(1);
        self.step = match (self.control.on_pause)(state)? {
            ScriptDebugCommand::Stop => return Err(ScriptError::Cancelled),
            ScriptDebugCommand::Step => StepPolicy::Into,
            ScriptDebugCommand::StepOver => StepPolicy::Over(depth),
            ScriptDebugCommand::StepOut => StepPolicy::Out(depth),
            ScriptDebugCommand::Continue => StepPolicy::None,
        };
        self.entered = true;
        Ok(())
    }
}
