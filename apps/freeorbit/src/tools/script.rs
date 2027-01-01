use std::collections::BTreeMap;

use freeorbit_core::{JobId, JobOwner, ScriptExecution, ScriptResult, ScriptResultRange};

#[cfg(test)]
mod composite_tests;
mod composite_view;
#[cfg(test)]
mod condition_tests;
mod controller;
mod debugger;
#[cfg(test)]
mod debugger_tests;
mod debugger_view;
mod diagnostics;
#[cfg(test)]
mod field_layout_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod lazy_array_tests;
#[cfg(test)]
mod module_tests;
mod reference;
mod source_files;
mod source_view;
mod stack_view;
mod structure_view;
#[cfg(test)]
mod tests;
mod type_view;
mod value_view;
mod view;

pub(crate) enum ScriptAction {
    LoadScript,
    ReloadLibraries,
    Run,
    Preview,
    Debug,
    Step,
    StepOver,
    StepOut,
    Continue,
    Pause,
    ApplyPreview {
        owner: JobOwner,
    },
    Cancel,
    Navigate {
        owner: JobOwner,
        range: ScriptResultRange,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptRunMode {
    Run,
    Preview,
    Debug,
}

struct ScriptPreview {
    execution: ScriptExecution,
    owner: JobOwner,
    source: String,
    modules: BTreeMap<String, String>,
}

pub(crate) struct ScriptTool {
    visible: bool,
    source: String,
    source_path: Option<std::path::PathBuf>,
    modules: BTreeMap<String, String>,
    job_modules: Option<BTreeMap<String, String>>,
    loading: bool,
    reveal_source: bool,
    output: String,
    published: Vec<ScriptResult>,
    structure: Vec<freeorbit_core::StructureField>,
    published_owner: Option<JobOwner>,
    job: Option<JobId>,
    progress: Option<(u64, u64)>,
    mode: ScriptRunMode,
    job_source: Option<String>,
    preview: Option<ScriptPreview>,
    reveal_preview: bool,
    reveal_structure: bool,
    reveal_results: bool,
    variables: BTreeMap<String, u64>,
    values: BTreeMap<String, freeorbit_core::ScriptValue>,
    types: BTreeMap<String, freeorbit_core::ScalarTypeDefinition>,
    breakpoint_source: String,
    debug_pause_on_entry: bool,
    watch_expression: String,
    watch_frame: Option<usize>,
    debug: Option<debugger::DebugRun>,
    reveal_debug: bool,
    failure: Option<freeorbit_core::ScriptDiagnostic>,
    reveal_failure: bool,
    source_jump: Option<usize>,
}

impl Default for ScriptTool {
    fn default() -> Self {
        Self {
            visible: false,
            failure: None,
            reveal_failure: false,
            source_jump: None,
            source: "# FreeOrBit Script (bounded DSL)\ntell\nmessage done".into(),
            source_path: None,
            modules: BTreeMap::new(),
            job_modules: None,
            loading: false,
            reveal_source: false,
            output: String::new(),
            published: Vec::new(),
            structure: Vec::new(),
            published_owner: None,
            job: None,
            progress: None,
            mode: ScriptRunMode::Run,
            job_source: None,
            preview: None,
            reveal_preview: false,
            reveal_structure: false,
            reveal_results: false,
            variables: BTreeMap::new(),
            values: BTreeMap::new(),
            types: BTreeMap::new(),
            breakpoint_source: String::new(),
            debug_pause_on_entry: true,
            watch_expression: String::new(),
            watch_frame: None,
            debug: None,
            reveal_debug: false,
        }
    }
}
