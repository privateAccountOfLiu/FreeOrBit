//! Document-independent flow engine. Calls own local scopes; all calls share
//! the interpreter's cursor, overlay, permissions and cumulative budgets.
use super::parsing::{arguments, value};
use super::program::{CallableKind, ScriptLine, ScriptProgram};
use super::structure::LayoutGeometry;
use super::variables::Variables;
use super::{ScriptDebugFrame, ScriptError};
use crate::ComparisonOp;
mod calls;
mod loops;
use calls::{CallStack, ReturnPoint};
use loops::LoopFrame;

struct ConditionalFrame {
    parent_active: bool,
    matched: bool,
    else_seen: bool,
}
impl ConditionalFrame {
    fn active(&self) -> bool {
        self.parent_active && (self.matched != self.else_seen)
    }
}
pub(super) struct FlowStep {
    pub next: usize,
    pub structure_depth: Option<usize>,
    pub layout: Option<LayoutStep>,
}
pub(super) enum LayoutStep {
    Begin {
        name: String,
        type_name: String,
        geometry: LayoutGeometry,
    },
    Finish {
        name: String,
    },
}
impl From<usize> for FlowStep {
    fn from(next: usize) -> Self {
        Self {
            next,
            structure_depth: None,
            layout: None,
        }
    }
}

#[derive(Default)]
pub(super) struct ControlFlow {
    conditionals: Vec<ConditionalFrame>,
    loops: Vec<LoopFrame>,
    calls: CallStack,
}

impl ControlFlow {
    pub fn enter_record(
        &mut self,
        function: &super::program::ScriptFunction,
        args: &[super::ScriptValue],
        variables: &mut Variables,
        line: usize,
        end: usize,
    ) -> Result<usize, ScriptError> {
        self.calls
            .enter_record(function, args, variables, line, end)
    }

    pub fn active(&self) -> bool {
        self.conditionals
            .last()
            .is_none_or(ConditionalFrame::active)
    }
    pub fn call_depth(&self) -> usize {
        self.calls.len()
    }
    pub fn debug_boundary(&self, command: &str) -> bool {
        self.active()
            || matches!(command, "else" | "endif")
                && self
                    .conditionals
                    .last()
                    .is_some_and(|frame| frame.parent_active)
    }

    pub fn debug_stack(&self, line: usize, variables: &Variables) -> Vec<ScriptDebugFrame> {
        self.calls.snapshot(line, variables)
    }

    /// Some(step) handles a flow instruction or an inactive ordinary command;
    /// None lets the interpreter execute the current non-flow command.
    pub fn dispatch(
        &mut self,
        instruction: &ScriptLine<'_>,
        pc: usize,
        program: &ScriptProgram<'_>,
        variables: &mut Variables,
        structure_depth: usize,
    ) -> Result<Option<FlowStep>, ScriptError> {
        let command = instruction.command_name.as_str();
        let rest = instruction.rest;
        let line = instruction.line_number;
        match command {
            "if" => {
                let parent_active = self.active();
                let matched = parent_active && super::conditions::evaluate(rest, line, variables)?;
                self.conditionals.push(ConditionalFrame {
                    parent_active,
                    matched,
                    else_seen: false,
                });
                return Ok(Some((pc + 1).into()));
            }
            "if_eq" | "if_ne" | "if_lt" | "if_le" | "if_gt" | "if_ge" => {
                let args = arguments(rest, line)?;
                let parent_active = self.active();
                let matched = if parent_active {
                    value(args[0], line, variables)?
                        .compare(
                            &value(args[1], line, variables)?,
                            ComparisonOp::from_script_command(command)
                                .expect("validated conditional"),
                        )
                        .map_err(|message| super::value::value_error(line, message))?
                } else {
                    false
                };
                self.conditionals.push(ConditionalFrame {
                    parent_active,
                    matched,
                    else_seen: false,
                });
                return Ok(Some((pc + 1).into()));
            }
            "else" => {
                self.conditionals
                    .last_mut()
                    .expect("validated conditional")
                    .else_seen = true;
                return Ok(Some((pc + 1).into()));
            }
            "endif" => {
                self.conditionals.pop().expect("validated conditional");
                return Ok(Some((pc + 1).into()));
            }
            _ => {}
        }
        if !self.active() {
            return Ok(Some((pc + 1).into()));
        }
        if let Some(step) =
            self.dispatch_loop(instruction, pc, program, variables, structure_depth)?
        {
            return Ok(Some(step));
        }
        match command {
            "call" | "field_layout" | "view" => {
                let args = arguments(rest, line)?;
                let function = program.function(args[1], variables.namespace());
                let next = self.calls.enter(
                    function,
                    args[0],
                    &args[2..],
                    variables,
                    line,
                    ReturnPoint {
                        next: pc + 1,
                        conditional_depth: self.conditionals.len(),
                        loop_depth: self.loops.len(),
                        structure_depth,
                    },
                )?;
                Ok(Some(FlowStep {
                    next,
                    structure_depth: None,
                    layout: function.kind.is_layout().then(|| LayoutStep::Begin {
                        name: args[0].into(),
                        type_name: function.name.clone(),
                        geometry: LayoutGeometry {
                            union: function.kind == CallableKind::UnionLayout,
                            member: command == "view",
                        },
                    }),
                }))
            }
            "return" | "endfunction" | "endlayout" | "endunion_layout" => {
                let returned = self.calls.finish(command, rest, variables, line)?;
                self.conditionals.truncate(returned.conditional_depth);
                self.loops.truncate(returned.loop_depth);
                Ok(Some(returned.step))
            }
            _ => Ok(None),
        }
    }
}
