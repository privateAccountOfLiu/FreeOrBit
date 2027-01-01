//! Owned local scopes, return continuations and stack observations. No byte IO.
use super::{FlowStep, LayoutStep};
use crate::script::{
    ScriptDebugFrame, ScriptError, ScriptValue,
    parsing::value,
    program::{CallableKind, MAX_SCRIPT_CALL_DEPTH, ScriptFunction},
    variables::Variables,
};

pub(super) struct ReturnPoint {
    pub next: usize,
    pub conditional_depth: usize,
    pub loop_depth: usize,
    pub structure_depth: usize,
}
struct Frame {
    function: String,
    kind: CallableKind,
    definition_line: usize,
    call_line: usize,
    destination: String,
    caller: Variables,
    point: ReturnPoint,
}
#[derive(Default)]
pub(super) struct CallStack {
    frames: Vec<Frame>,
}
pub(super) struct Returned {
    pub conditional_depth: usize,
    pub loop_depth: usize,
    pub step: FlowStep,
}
impl CallStack {
    pub fn len(&self) -> usize {
        self.frames.len()
    }
    pub fn enter(
        &mut self,
        function: &ScriptFunction,
        destination: &str,
        args: &[&str],
        variables: &mut Variables,
        line: usize,
        point: ReturnPoint,
    ) -> Result<usize, ScriptError> {
        if self.frames.len() == MAX_SCRIPT_CALL_DEPTH {
            return Err(ScriptError::CallDepthLimit {
                line,
                limit: MAX_SCRIPT_CALL_DEPTH,
            });
        }
        let mut locals = variables.scope();
        for (name, arg) in function.parameters.iter().zip(args) {
            locals.assign(name.clone(), value(arg, line, variables)?, line)?;
        }
        Ok(self.push(function, destination, variables, locals, line, point))
    }

    pub fn enter_record(
        &mut self,
        function: &ScriptFunction,
        args: &[ScriptValue],
        variables: &mut Variables,
        line: usize,
        end: usize,
    ) -> Result<usize, ScriptError> {
        let mut locals = variables.scope();
        for (name, value) in function.parameters.iter().zip(args) {
            locals.assign(name.clone(), value.clone(), line)?;
        }
        Ok(self.push(
            function,
            "__page_item",
            variables,
            locals,
            line,
            ReturnPoint {
                next: end,
                conditional_depth: 0,
                loop_depth: 0,
                structure_depth: 0,
            },
        ))
    }

    fn push(
        &mut self,
        function: &ScriptFunction,
        destination: &str,
        variables: &mut Variables,
        locals: Variables,
        line: usize,
        point: ReturnPoint,
    ) -> usize {
        self.frames.push(Frame {
            function: function.name.clone(),
            kind: function.kind,
            definition_line: function.definition_line,
            call_line: line,
            destination: destination.into(),
            caller: std::mem::replace(variables, locals),
            point,
        });
        function.body_start
    }
    pub fn finish(
        &mut self,
        command: &str,
        rest: &str,
        variables: &mut Variables,
        line: usize,
    ) -> Result<Returned, ScriptError> {
        let frame = self
            .frames
            .last()
            .expect("compiled returns have an active call");
        let result = if frame.kind.is_layout() {
            None
        } else if command == "endfunction" || rest.is_empty() {
            Some(ScriptValue::from(0))
        } else {
            Some(value(rest, line, variables)?)
        };
        let frame = self.frames.pop().expect("active call checked");
        *variables = frame.caller;
        let layout = if let Some(result) = result {
            variables.assign(frame.destination, result, line)?;
            None
        } else {
            Some(LayoutStep::Finish {
                name: frame.destination,
            })
        };
        Ok(Returned {
            conditional_depth: frame.point.conditional_depth,
            loop_depth: frame.point.loop_depth,
            step: FlowStep {
                next: frame.point.next,
                structure_depth: Some(
                    frame.point.structure_depth + usize::from(frame.kind.is_layout()),
                ),
                layout,
            },
        })
    }
    pub fn snapshot(&self, line: usize, variables: &Variables) -> Vec<ScriptDebugFrame> {
        let mut frames = Vec::with_capacity(self.frames.len() + 1);
        let root = self.frames.first().map_or(variables, |call| &call.caller);
        frames.push(ScriptDebugFrame {
            namespace: root.namespace().into(),
            name: "<main>".into(),
            line: self.frames.first().map_or(line, |call| call.call_line),
            definition_line: None,
            source: None,
            definition_source: None,
            variables: root.unsigned_values().clone(),
            values: root.values().clone(),
        });
        for (index, call) in self.frames.iter().enumerate() {
            let next = self.frames.get(index + 1);
            let locals = next.map_or(variables, |call| &call.caller);
            frames.push(ScriptDebugFrame {
                namespace: locals.namespace().into(),
                name: call.function.clone(),
                definition_line: Some(call.definition_line),
                source: None,
                definition_source: None,
                line: next.map_or(line, |call| call.call_line),
                variables: locals.unsigned_values().clone(),
                values: locals.values().clone(),
            });
        }
        frames
    }
}
