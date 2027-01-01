use super::ScriptError;
use super::operations::valid_variable_name;
use super::parsing::arguments;
use crate::ComparisonOp;
use std::collections::{BTreeMap, BTreeSet};
mod callables;
pub(super) use callables::{CallableKind, ScriptFunction};

const MAX_BLOCK_DEPTH: usize = 32;
pub const MAX_SCRIPT_FUNCTIONS: usize = 64;
pub const MAX_SCRIPT_FUNCTION_PARAMETERS: usize = 8;
pub const MAX_SCRIPT_CALL_DEPTH: usize = 32;

pub(super) struct ScriptLine<'a> {
    pub command: &'a str,
    pub command_name: String,
    pub rest: &'a str,
    pub line_number: usize,
    pub namespace: &'a str,
}

pub(super) struct ScriptProgram<'a> {
    pub lines: Vec<ScriptLine<'a>>,
    loop_end: Vec<Option<usize>>,
    function_end: Vec<Option<usize>>,
    functions: BTreeMap<String, ScriptFunction>,
    pub types: std::rc::Rc<crate::NamedScalarRegistry>,
}

enum Block {
    Conditional {
        line: usize,
        else_seen: bool,
    },
    Loop {
        line: usize,
        start: usize,
        conditional: bool,
    },
    Structure {
        line: usize,
        array: bool,
    },
    Function {
        line: usize,
        name: String,
        kind: CallableKind,
        views: BTreeSet<String>,
    },
}

impl ScriptProgram<'_> {
    pub fn declaration_end(&self, pc: usize) -> Option<usize> {
        self.function_end[pc]
    }
    pub fn function(&self, name: &str, namespace: &str) -> &ScriptFunction {
        let name =
            crate::name_scope::reference(namespace, name).expect("validated function reference");
        self.qualified_function(&name)
    }
    pub fn qualified_function(&self, name: &str) -> &ScriptFunction {
        self.functions
            .get(name)
            .expect("function calls are validated before execution")
    }
    pub fn loop_end(&self, start: usize) -> usize {
        self.loop_end[start].expect("validated loop has a matching end")
    }
}

pub(super) fn compile<'a>(
    source: &'a str,
    linked: Option<&'a super::modules::LinkedSource>,
) -> Result<ScriptProgram<'a>, ScriptError> {
    let mut lines = Vec::new();
    let mut loop_end = Vec::new();
    let mut function_end = Vec::new();
    let mut functions = BTreeMap::<String, ScriptFunction>::new();
    let mut blocks = Vec::<Block>::new();
    let mut types = super::types::TypeDeclarations::default();

    for (index, raw_line) in source.lines().enumerate() {
        let raw_line = if index == 0 {
            raw_line.strip_prefix('\u{feff}').unwrap_or(raw_line)
        } else {
            raw_line
        };
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line_number = index + 1;
        let namespace = linked.map_or("", |linked| linked.namespace(line_number));
        let (command, rest) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(command, rest)| (command, rest.trim()));
        let command_name = command.to_ascii_lowercase();
        if let Some(Block::Function {
            kind: CallableKind::UnionLayout,
            views,
            ..
        }) = blocks.last_mut()
        {
            match command_name.as_str() {
                "view" => {
                    let args = arguments(rest, line_number)?;
                    if args
                        .first()
                        .is_some_and(|name| !views.insert((*name).into()))
                    {
                        return Err(super::value::value_error(
                            line_number,
                            "duplicate union view name",
                        ));
                    }
                }
                "endunion_layout" if !views.is_empty() => {}
                "endunion_layout" => {
                    return Err(super::value::value_error(
                        line_number,
                        "union_layout requires at least one view",
                    ));
                }
                _ => {
                    return Err(super::value::value_error(
                        line_number,
                        "union_layout accepts only view NAME LAYOUT [ARGS] declarations",
                    ));
                }
            }
        } else if command_name == "view" {
            return Err(super::value::value_error(
                line_number,
                "view requires a union_layout declaration",
            ));
        }
        let metadata = types.consume(
            &command_name,
            rest,
            line_number,
            lines.len(),
            blocks.is_empty(),
            namespace,
        )?;
        match if metadata { "" } else { command_name.as_str() } {
            "function" | "layout" | "union_layout" => {
                let kind = CallableKind::declaration(&command_name).expect("callable declaration");
                let declaration = ScriptLine {
                    command,
                    command_name: command_name.clone(),
                    rest,
                    line_number,
                    namespace,
                };
                let name = callables::declare(
                    &declaration,
                    lines.len(),
                    blocks.is_empty(),
                    kind,
                    &mut functions,
                )?;
                blocks.push(Block::Function {
                    line: line_number,
                    name,
                    kind,
                    views: BTreeSet::new(),
                });
            }
            "endfunction" | "endlayout" | "endunion_layout" => {
                if !rest.is_empty()
                    || !matches!(blocks.last(), Some(Block::Function { kind, .. }) if kind.end() == command_name)
                {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: format!(
                            "{command_name} requires its matching declaration, closed inner blocks and no arguments"
                        ),
                    });
                }
                let Some(Block::Function { name, .. }) = blocks.pop() else {
                    unreachable!()
                };
                let function = functions
                    .get(&name)
                    .expect("function declaration was recorded");
                function_end[function.body_start - 1] = Some(lines.len());
            }
            "return" => {
                let kind = blocks.iter().find_map(|block| match block {
                    Block::Function { kind, .. } => Some(*kind),
                    _ => None,
                });
                if kind.is_none() || kind.is_some_and(CallableKind::is_layout) && !rest.is_empty() {
                    return Err(ScriptError::Syntax { line: line_number, message: "return requires an enclosing function/layout; layouts return their fields and accept no return expression".into() });
                }
            }
            "if" | "while" | "if_eq" | "if_ne" | "if_lt" | "if_le" | "if_gt" | "if_ge"
            | "repeat" | "struct" | "array" => {
                if blocks
                    .iter()
                    .filter(|block| !matches!(block, Block::Function { .. }))
                    .count()
                    >= MAX_BLOCK_DEPTH
                {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: format!("block nesting exceeds {MAX_BLOCK_DEPTH}"),
                    });
                }
                let arguments = arguments(rest, line_number)?;
                if matches!(command_name.as_str(), "struct" | "array") {
                    if arguments.len() != 1
                        || !valid_variable_name(arguments[0])
                        || arguments[0].len() > 128
                    {
                        return Err(ScriptError::Syntax {
                            line: line_number,
                            message: format!(
                                "{command_name} expects one identifier of at most 128 bytes"
                            ),
                        });
                    }
                    blocks.push(Block::Structure {
                        line: line_number,
                        array: command_name == "array",
                    });
                } else if matches!(command_name.as_str(), "repeat" | "while") {
                    if command_name == "while" {
                        super::conditions::validate(rest, line_number)?;
                    } else if !(1..=2).contains(&arguments.len())
                        || arguments
                            .get(1)
                            .is_some_and(|name| !valid_variable_name(name))
                    {
                        return Err(ScriptError::Syntax {
                            line: line_number,
                            message: "repeat expects COUNT and an optional index variable".into(),
                        });
                    }
                    blocks.push(Block::Loop {
                        line: line_number,
                        start: lines.len(),
                        conditional: command_name == "while",
                    });
                } else {
                    debug_assert!(
                        command_name == "if"
                            || ComparisonOp::from_script_command(&command_name).is_some()
                    );
                    if command_name == "if" {
                        super::conditions::validate(rest, line_number)?;
                    } else if arguments.len() != 2 {
                        return Err(ScriptError::Syntax {
                            line: line_number,
                            message: "condition expects two expressions".into(),
                        });
                    }
                    blocks.push(Block::Conditional {
                        line: line_number,
                        else_seen: false,
                    });
                }
            }
            "else" => {
                let Some(Block::Conditional { else_seen, .. }) = blocks.last_mut() else {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "else without a matching conditional".into(),
                    });
                };
                if !rest.is_empty() || *else_seen {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "else must have no arguments and appear once".into(),
                    });
                }
                *else_seen = true;
            }
            "endif" => {
                if !rest.is_empty() || !matches!(blocks.last(), Some(Block::Conditional { .. })) {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "endif requires an open conditional and no arguments".into(),
                    });
                }
                blocks.pop();
            }
            "endstruct" | "endarray" => {
                if !rest.is_empty()
                    || !matches!(blocks.last(), Some(Block::Structure { array, .. }) if *array == (command_name == "endarray"))
                {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: format!(
                            "{command_name} requires its matching group, closed inner blocks and no arguments"
                        ),
                    });
                }
                blocks.pop();
            }
            "endrepeat" | "endwhile" => {
                if !rest.is_empty()
                    || !matches!(blocks.last(), Some(Block::Loop {conditional,..}) if *conditional==(command_name=="endwhile"))
                {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: format!(
                            "{command_name} requires its matching loop and no arguments"
                        ),
                    });
                }
                let Some(Block::Loop { start, .. }) = blocks.pop() else {
                    unreachable!("repeat block was checked")
                };
                loop_end[start] = Some(lines.len());
            }
            "break" | "continue"
                if !rest.is_empty()
                    || !blocks
                        .iter()
                        .any(|block| matches!(block, Block::Loop { .. })) =>
            {
                return Err(ScriptError::Syntax {
                    line: line_number,
                    message: format!("{command_name} requires an enclosing loop and no arguments"),
                });
            }
            "assert_value" => super::conditions::validate(rest, line_number)?,
            _ => {}
        }
        lines.push(ScriptLine {
            command,
            command_name,
            rest,
            line_number,
            namespace,
        });
        loop_end.push(None);
        function_end.push(None);
    }
    if let Some(block) = blocks.last() {
        let (line, message) = match block {
            Block::Conditional { line, .. } => (*line, "conditional is missing endif"),
            Block::Loop {
                line, conditional, ..
            } => (
                *line,
                if *conditional {
                    "while is missing endwhile"
                } else {
                    "repeat is missing endrepeat"
                },
            ),
            Block::Structure { line, array } => (
                *line,
                if *array {
                    "array is missing endarray"
                } else {
                    "struct is missing endstruct"
                },
            ),
            Block::Function { line, kind, .. } => {
                return Err(super::value::value_error(
                    *line,
                    format!("{} is missing {}", kind.label(), kind.end()),
                ));
            }
        };
        return Err(ScriptError::Syntax {
            line,
            message: message.into(),
        });
    }
    callables::validate_calls(&lines, &functions)?;
    let registry = types.finish()?;
    for (start, end) in types.ends {
        function_end[start] = Some(end);
    }
    Ok(ScriptProgram {
        lines,
        loop_end,
        function_end,
        functions,
        types: std::rc::Rc::new(registry),
    })
}
