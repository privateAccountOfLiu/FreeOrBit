//! Shared declarations and static call checks for value functions and layouts.
use std::collections::{BTreeMap, BTreeSet};

use super::{MAX_SCRIPT_FUNCTION_PARAMETERS, MAX_SCRIPT_FUNCTIONS, ScriptLine};
use crate::script::{
    ScriptError, operations::valid_variable_name, parsing::arguments, value::value_error,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::script) enum CallableKind {
    Function,
    Layout,
    UnionLayout,
}
impl CallableKind {
    pub fn declaration(command: &str) -> Option<Self> {
        Some(match command {
            "function" => Self::Function,
            "layout" => Self::Layout,
            "union_layout" => Self::UnionLayout,
            _ => return None,
        })
    }
    pub fn is_layout(self) -> bool {
        self != Self::Function
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Layout => "layout",
            Self::UnionLayout => "union_layout",
        }
    }
    pub fn end(self) -> &'static str {
        match self {
            Self::Function => "endfunction",
            Self::Layout => "endlayout",
            Self::UnionLayout => "endunion_layout",
        }
    }
}
pub(in crate::script) struct ScriptFunction {
    pub name: String,
    pub parameters: Vec<String>,
    pub definition_line: usize,
    pub body_start: usize,
    pub kind: CallableKind,
}

pub(super) fn declare(
    instruction: &ScriptLine<'_>,
    pc: usize,
    top_level: bool,
    kind: CallableKind,
    functions: &mut BTreeMap<String, ScriptFunction>,
) -> Result<String, ScriptError> {
    let args: Vec<_> = instruction.rest.split_whitespace().collect();
    let line = instruction.line_number;
    if !top_level
        || args.is_empty()
        || args.len() > MAX_SCRIPT_FUNCTION_PARAMETERS + 1
        || args
            .iter()
            .any(|name| !valid_variable_name(name) || name.len() > 64)
        || args[1..].iter().collect::<BTreeSet<_>>().len() != args.len() - 1
    {
        return Err(value_error(
            line,
            format!(
                "{} expects a top-level NAME and up to 8 distinct parameter names, each at most 64 bytes",
                kind.label()
            ),
        ));
    }
    let name = crate::name_scope::reference(instruction.namespace, args[0])
        .map_err(|m| value_error(line, m))?;
    if functions.len() == MAX_SCRIPT_FUNCTIONS || functions.contains_key(&name) {
        return Err(value_error(
            line,
            "duplicate callable or more than 64 functions/layouts",
        ));
    }
    functions.insert(
        name.clone(),
        ScriptFunction {
            name: name.clone(),
            parameters: args[1..].iter().map(|s| (*s).into()).collect(),
            definition_line: line,
            body_start: pc + 1,
            kind,
        },
    );
    Ok(name)
}

pub(super) fn validate_calls(
    lines: &[ScriptLine<'_>],
    functions: &BTreeMap<String, ScriptFunction>,
) -> Result<(), ScriptError> {
    for instruction in lines {
        let view = matches!(
            instruction.command_name.as_str(),
            "layout_view" | "layout_view_indexed"
        );
        let layout = match instruction.command_name.as_str() {
            "call" => false,
            "field_layout" | "view" | "layout_view" | "layout_view_indexed" => true,
            _ => continue,
        };
        let args = arguments(instruction.rest, instruction.line_number)?;
        let line = instruction.line_number;
        let prefix = if view { 5 } else { 2 };
        let implicit = usize::from(instruction.command_name == "layout_view_indexed");
        if args.len() < prefix
            || args.len() + implicit > MAX_SCRIPT_FUNCTION_PARAMETERS + prefix
            || !valid_variable_name(args[0])
            || args[0].len() > if layout { 128 } else { 64 }
        {
            return Err(value_error(
                line,
                format!(
                    "{} expects {} followed by up to 8 argument expressions",
                    instruction.command_name,
                    if view {
                        "NAME LAYOUT OFFSET COUNT SPAN"
                    } else {
                        "RESULT NAME"
                    },
                ),
            ));
        }
        let name = crate::name_scope::reference(instruction.namespace, args[1])
            .map_err(|m| value_error(line, m))?;
        let expected = if layout { "layout" } else { "function" };
        let function = functions
            .get(&name)
            .ok_or_else(|| value_error(line, format!("unknown {expected} {name}")))?;
        if function.kind.is_layout() != layout {
            return Err(value_error(
                line,
                format!(
                    "{} requires a {}, not a {}",
                    instruction.command_name,
                    expected,
                    function.kind.label()
                ),
            ));
        }
        if args.len() - prefix + implicit != function.parameters.len() {
            return Err(value_error(
                line,
                format!(
                    "{} {} expects {} arguments, got {}",
                    function.kind.label(),
                    name,
                    function.parameters.len(),
                    args.len() - prefix + implicit
                ),
            ));
        }
    }
    Ok(())
}
