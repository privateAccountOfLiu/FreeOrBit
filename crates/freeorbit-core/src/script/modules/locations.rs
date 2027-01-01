use super::ScriptError;

#[derive(Debug, Clone)]
pub(crate) struct SourceRange {
    pub module: Option<String>,
    pub namespace: String,
    pub first: usize,
    pub lines: usize,
}

pub(crate) struct LinkedSource {
    pub text: String,
    pub modules: Vec<String>,
    pub ranges: Vec<SourceRange>,
}

impl LinkedSource {
    pub fn namespace(&self, line: usize) -> &str {
        self.ranges
            .iter()
            .find(|range| line >= range.first && line < range.first + range.lines)
            .map_or("", |range| range.namespace.as_str())
    }
    pub fn location(&self, line: usize) -> (Option<&str>, usize) {
        self.ranges
            .iter()
            .find(|r| line >= r.first && line < r.first + r.lines)
            .map_or((None, line), |r| (r.module.as_deref(), line - r.first + 1))
    }
    pub fn flattened_lines(&self, module: &str, line: usize) -> Vec<usize> {
        self.ranges
            .iter()
            .filter(|r| r.module.as_deref() == Some(module) && line > 0 && line <= r.lines)
            .map(|r| r.first + line - 1)
            .collect()
    }
    pub fn error(&self, mut error: ScriptError) -> ScriptError {
        let line = match &mut error {
            ScriptError::Syntax { line, .. }
            | ScriptError::UnknownCommand { line, .. }
            | ScriptError::CallDepthLimit { line, .. }
            | ScriptError::StructureDepthLimit { line, .. }
            | ScriptError::PermissionDenied { line, .. }
            | ScriptError::OutOfBounds { line }
            | ScriptError::IncompleteRead { line, .. }
            | ScriptError::UnterminatedString { line, .. }
            | ScriptError::AssertionFailed { line, .. }
            | ScriptError::ConditionFailed { line }
            | ScriptError::SearchNotFound { line } => line,
            _ => return error,
        };
        let (module, local) = self.location(*line);
        *line = local;
        match module {
            Some(module) => ScriptError::Module {
                module: module.into(),
                line: local,
                error: Box::new(error),
            },
            None => error,
        }
    }
    pub fn remap_state(&self, state: &mut super::super::ScriptDebugState) {
        let (module, line) = self.location(state.line);
        state.source = module.map(str::to_owned);
        state.line = line;
        for frame in &mut state.frames {
            let (module, line) = self.location(frame.line);
            frame.source = module.map(str::to_owned);
            frame.line = line;
            if let Some(line) = frame.definition_line {
                let (module, line) = self.location(line);
                frame.definition_source = module.map(str::to_owned);
                frame.definition_line = Some(line);
            }
        }
    }
}
