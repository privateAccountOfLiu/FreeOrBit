//! Resolve document ownership here; tool modules never reach into app tabs.
use super::FreeOrBitApp;
use crate::tools::template_workspace::TemplateWorkspaceAction;
use freeorbit_core::JobEvent;

impl FreeOrBitApp {
    fn template_workspace_current(&self) -> bool {
        self.analysis_tools
            .template_workspace
            .owner()
            .is_some_and(|owner| {
                self.sessions.tabs.iter().any(|tab| {
                    tab.job_owner() == owner
                        && self
                            .analysis_tools
                            .template_workspace
                            .matches(&tab.document, tab.structure.template_draft_source())
                })
            })
    }

    fn cancel_template_workspace(&mut self) {
        if self.analysis_tools.template_workspace.running() {
            let owner = self.analysis_tools.template_workspace.owner();
            let source = self
                .analysis_tools
                .template_workspace
                .source()
                .map(str::to_owned);
            self.analysis_tools.template_workspace.cancel(&self.jobs);
            if let Some(tab) = self
                .sessions
                .tabs
                .iter_mut()
                .find(|tab| owner.is_some_and(|owner| tab.session_id == owner.session_id))
                && tab.structure.template_draft_source() == source.as_deref()
            {
                tab.structure.template_editor_failed(
                    crate::ui::i18n::localized(
                        self.preferences.language,
                        "Template task stopped; no changes applied.",
                        "模板任务已停止，未应用任何修改。",
                    )
                    .into(),
                );
            }
        }
    }

    pub(super) fn open_template_debugger(&mut self, source: String) {
        self.cancel_template_workspace();
        let tab = self.current();
        let snapshot = tab.document.snapshot();
        let owner = tab.job_owner();
        self.analysis_tools
            .template_workspace
            .open(&self.jobs, &snapshot, owner, source);
    }

    pub(super) fn submit_template_preview(&mut self, source: String, debug: bool) {
        self.cancel_template_workspace();
        let tab = self.current();
        let owner = tab.job_owner();
        let snapshot = tab.document.snapshot();
        match self.analysis_tools.template_workspace.submit(
            &mut self.jobs,
            snapshot,
            owner,
            source,
            debug,
        ) {
            Ok(()) => {
                self.current_mut().structure.template_preview_pending();
                self.error = None;
            }
            Err(error) => {
                self.current_mut()
                    .structure
                    .template_editor_failed(error.clone());
                self.error = Some(error);
            }
        }
    }

    pub(super) fn template_workspace_window(&mut self, context: &eframe::egui::Context) {
        let current = self.template_workspace_current();
        if !current {
            self.cancel_template_workspace();
        }
        self.analysis_tools.template_workspace.poll();
        let Some(action) = self.analysis_tools.template_workspace.show(
            context,
            self.preferences.language,
            current,
        ) else {
            return;
        };
        match action {
            TemplateWorkspaceAction::Start => {
                if !current {
                    return;
                }
                let owner = self.analysis_tools.template_workspace.owner();
                let source = self
                    .analysis_tools
                    .template_workspace
                    .source()
                    .map(str::to_owned);
                if let Some(index) = self
                    .sessions
                    .tabs
                    .iter()
                    .position(|tab| Some(tab.job_owner()) == owner)
                {
                    self.sessions.activate(index);
                    if let Some(source) = source {
                        self.submit_template_preview(source, true);
                    }
                }
            }
            TemplateWorkspaceAction::Resume(command) => {
                self.error = self.analysis_tools.template_workspace.resume(command).err()
            }
            TemplateWorkspaceAction::Pause => {
                self.error = self.analysis_tools.template_workspace.request_pause().err()
            }
            TemplateWorkspaceAction::Stop => self.cancel_template_workspace(),
            TemplateWorkspaceAction::Navigate { offset, size } => {
                if !current {
                    return;
                }
                let owner = self.analysis_tools.template_workspace.owner();
                if let Some(index) = self
                    .sessions
                    .tabs
                    .iter()
                    .position(|tab| Some(tab.job_owner()) == owner)
                {
                    if offset >= self.sessions.tabs[index].document.len() {
                        self.error = Some("Field is outside document".into());
                        return;
                    }
                    self.sessions.activate(index);
                    self.current_mut().navigate_document_range(offset, size);
                }
            }
        }
    }

    pub(super) fn handle_template_workspace_event(&mut self, event: JobEvent) {
        let current = self.template_workspace_current();
        if let Some(completion) = self
            .analysis_tools
            .template_workspace
            .handle_event(event, current)
            && let Some(tab) = self
                .sessions
                .tabs
                .iter_mut()
                .find(|tab| tab.session_id == completion.owner.session_id)
        {
            let preview = if tab.job_owner() == completion.owner {
                completion.preview
            } else {
                Err("Template preview discarded because document changed".into())
            };
            tab.structure
                .accept_template_preview(&completion.source, &tab.document, preview);
        }
    }
}
