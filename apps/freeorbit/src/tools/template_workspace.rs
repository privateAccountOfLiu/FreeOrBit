//! Draft analysis/debugging is a tool, not a responsibility of the sidebar or
//! application composition root. Results never install a template or edit bytes.
use super::{debug_transport::DebugClient, task::TaskSlot};
use freeorbit_core::{
    AnalysisDocumentBinding, CompiledTemplate, JobOwner, StructureAnalysis, TemplateDebugCommand,
    TemplateDebugState,
};

mod controller;
pub(crate) use controller::PREVIEW_LIMITS;
#[cfg(test)]
mod tests;
mod view;

pub(crate) enum TemplateWorkspaceAction {
    Start,
    Resume(TemplateDebugCommand),
    Pause,
    Stop,
    Navigate { offset: u64, size: u64 },
}

#[derive(Clone)]
struct Target {
    owner: JobOwner,
    binding: AnalysisDocumentBinding,
    source: String,
}

struct Run {
    target: Target,
    transport: Option<DebugClient<TemplateDebugCommand, TemplateDebugState>>,
}

/// Distinct from background sidebar StructureAnalysis results.
struct DraftResult(TemplatePreview);

pub(crate) struct TemplatePreview {
    pub template: CompiledTemplate,
    pub analysis: StructureAnalysis,
}

enum WorkspaceNotice {
    Running,
    Finished,
    Stopped,
    Error(String),
}

pub(crate) struct TemplateCompletion {
    pub owner: JobOwner,
    pub source: String,
    pub preview: Result<TemplatePreview, String>,
}

pub(crate) struct TemplateWorkspace {
    visible: bool,
    reveal: bool,
    target: Option<Target>,
    run: Option<Run>,
    task: TaskSlot<DraftResult>,
    state: Option<TemplateDebugState>,
    breakpoints: String,
    pause_on_entry: bool,
    watch: String,
    message: Option<WorkspaceNotice>,
}

impl Default for TemplateWorkspace {
    fn default() -> Self {
        Self {
            visible: false,
            reveal: false,
            target: None,
            run: None,
            task: TaskSlot::default(),
            state: None,
            breakpoints: String::new(),
            pause_on_entry: true,
            watch: String::new(),
            message: None,
        }
    }
}
