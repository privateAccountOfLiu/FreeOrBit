//! Repeat and predicate loops share nearest-loop transfers and group unwinding.
use super::*;
use crate::script::parsing::number;
enum LoopKind {
    Repeat {
        remaining: u64,
        iteration: u64,
        index_name: Option<String>,
    },
    While,
}
pub(super) struct LoopFrame {
    start: usize,
    kind: LoopKind,
    conditional_depth: usize,
    structure_depth: usize,
}
impl ControlFlow {
    pub(super) fn dispatch_loop(
        &mut self,
        instruction: &ScriptLine<'_>,
        pc: usize,
        program: &ScriptProgram<'_>,
        variables: &mut Variables,
        structure_depth: usize,
    ) -> Result<Option<FlowStep>, ScriptError> {
        let line = instruction.line_number;
        let mut unwind = None;
        let next = match instruction.command_name.as_str() {
            "repeat" | "while" => {
                let kind = if instruction.command_name == "while" {
                    if !crate::script::conditions::evaluate(instruction.rest, line, variables)? {
                        return Ok(Some((program.loop_end(pc) + 1).into()));
                    }
                    LoopKind::While
                } else {
                    let args = arguments(instruction.rest, line)?;
                    let count = number(args[0], line, variables)?;
                    if count == 0 {
                        return Ok(Some((program.loop_end(pc) + 1).into()));
                    }
                    let index_name = args.get(1).map(|name| (*name).to_owned());
                    if let Some(name) = &index_name {
                        variables.assign(name.clone(), 0.into(), line)?;
                    }
                    LoopKind::Repeat {
                        remaining: count,
                        iteration: 0,
                        index_name,
                    }
                };
                self.loops.push(LoopFrame {
                    start: pc,
                    kind,
                    conditional_depth: self.conditionals.len(),
                    structure_depth,
                });
                pc + 1
            }
            "endrepeat" => {
                let frame = self.loops.last_mut().expect("active repeat was entered");
                let LoopKind::Repeat {
                    remaining,
                    iteration,
                    index_name,
                } = &mut frame.kind
                else {
                    unreachable!("validated repeat end")
                };
                if *remaining > 1 {
                    *remaining -= 1;
                    *iteration += 1;
                    if let Some(name) = index_name {
                        variables.assign(name.clone(), (*iteration).into(), line)?;
                    }
                    frame.start + 1
                } else {
                    self.loops.pop();
                    pc + 1
                }
            }
            "endwhile" => {
                let frame = self.loops.pop().expect("active while was entered");
                debug_assert!(matches!(frame.kind, LoopKind::While));
                frame.start
            }
            "break" => {
                let frame = self
                    .loops
                    .pop()
                    .expect("break has an active enclosing loop");
                self.conditionals.truncate(frame.conditional_depth);
                unwind = Some(frame.structure_depth);
                program.loop_end(frame.start) + 1
            }
            "continue" => {
                let frame = self
                    .loops
                    .last()
                    .expect("continue has an active enclosing loop");
                self.conditionals.truncate(frame.conditional_depth);
                unwind = Some(frame.structure_depth);
                program.loop_end(frame.start)
            }
            _ => return Ok(None),
        };
        Ok(Some(FlowStep {
            next,
            structure_depth: unwind,
            layout: None,
        }))
    }
}
