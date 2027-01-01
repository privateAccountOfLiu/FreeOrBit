use super::FreeOrBitApp;
use crate::tools::script::ScriptAction;
use freeorbit_core::{
    JobOwner, ScriptDebugCommand, ScriptEnvironment, ScriptPermissions, ScriptResultRange,
};

impl FreeOrBitApp {
    pub(super) fn script_window(&mut self, context: &eframe::egui::Context) {
        let document = self.analysis_tools.script.debug_owner().and_then(|owner| {
            self.sessions
                .tabs
                .iter()
                .find(|tab| tab.job_owner() == owner)
                .map(|tab| &tab.document)
        });
        self.analysis_tools.script.poll_debug(&self.jobs, document);
        let preview_is_current = self
            .analysis_tools
            .script
            .preview_owner()
            .is_some_and(|owner| {
                self.sessions.tabs.iter().any(|tab| {
                    tab.job_owner() == owner
                        && self.analysis_tools.script.preview_matches(&tab.document)
                })
            });
        if let Some(action) =
            self.analysis_tools
                .script
                .show(context, self.preferences.language, preview_is_current)
        {
            self.handle_script_action(action);
        }
    }

    pub(super) fn handle_script_action(&mut self, action: ScriptAction) {
        let direct = matches!(action, ScriptAction::Run);
        let debug = matches!(action, ScriptAction::Debug);
        match action {
            ScriptAction::LoadScript | ScriptAction::ReloadLibraries => {
                let path = if matches!(action, ScriptAction::LoadScript) {
                    let Some(path) = rfd::FileDialog::new()
                        .add_filter("FreeOrBit Script", &["fobscript"])
                        .pick_file()
                    else {
                        return;
                    };
                    Some(path)
                } else {
                    None
                };
                let owner = self.current().job_owner();
                self.error = self
                    .analysis_tools
                    .script
                    .load_source(&mut self.jobs, owner, path)
                    .err();
            }
            ScriptAction::Run | ScriptAction::Preview | ScriptAction::Debug => {
                let tab = self.current();
                let snapshot = tab.document.snapshot();
                let environment = ScriptEnvironment::capture(
                    &snapshot,
                    tab.session_metadata(),
                    ScriptPermissions::DESKTOP,
                );
                let cursor = tab.view.cursor;
                let owner = tab.job_owner();
                let tool = &mut self.analysis_tools.script;
                let result = if debug {
                    tool.debug(&mut self.jobs, snapshot, cursor, owner, environment)
                } else if !direct {
                    tool.preview(&mut self.jobs, snapshot, cursor, owner, environment)
                } else {
                    tool.run(&mut self.jobs, snapshot, cursor, owner, environment)
                };
                self.error = result.err();
                if self.error.is_none() && direct {
                    self.current_mut().structure.clear_script_results();
                }
            }
            ScriptAction::ApplyPreview { owner } => {
                let index = self
                    .sessions
                    .tabs
                    .iter()
                    .position(|tab| tab.job_owner() == owner);
                let document = index.map(|index| &mut self.sessions.tabs[index].document);
                match self.analysis_tools.script.apply_preview(document) {
                    Ok(cursor) => {
                        if let Some(index) = index {
                            let tab = &mut self.sessions.tabs[index];
                            tab.move_cursor(cursor, false);
                            tab.structure.document_reloaded();
                            tab.structure.set_script_analysis(
                                self.analysis_tools.script.published_results(),
                                self.analysis_tools.script.generated_structure(),
                                &tab.document,
                            );
                            self.sessions.activate(index);
                        }
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            ScriptAction::Cancel => self.analysis_tools.script.cancel(&self.jobs),
            ScriptAction::Step => {
                self.error = self
                    .analysis_tools
                    .script
                    .resume_debug(ScriptDebugCommand::Step)
                    .err()
            }
            ScriptAction::Continue => {
                self.error = self
                    .analysis_tools
                    .script
                    .resume_debug(ScriptDebugCommand::Continue)
                    .err()
            }
            ScriptAction::StepOver => {
                self.error = self
                    .analysis_tools
                    .script
                    .resume_debug(ScriptDebugCommand::StepOver)
                    .err()
            }
            ScriptAction::StepOut => {
                self.error = self
                    .analysis_tools
                    .script
                    .resume_debug(ScriptDebugCommand::StepOut)
                    .err()
            }
            ScriptAction::Pause => self.error = self.analysis_tools.script.pause_debug().err(),
            ScriptAction::Navigate { owner, range } => {
                self.error = self.navigate_script_result(owner, range).err();
            }
        }
    }
}

impl FreeOrBitApp {
    pub(crate) fn navigate_script_result(
        &mut self,
        owner: JobOwner,
        range: ScriptResultRange,
    ) -> Result<(), String> {
        let index = self
            .sessions
            .tabs
            .iter()
            .position(|tab| tab.session_id == owner.session_id)
            .ok_or("Script result session is no longer open")?;
        let tab = &self.sessions.tabs[index];
        let end = range
            .offset
            .checked_add(range.size)
            .ok_or("Script result offset overflowed")?;
        if tab.job_owner() != owner || end > tab.document.len() {
            return Err("Script result is stale or outside the document".into());
        }
        self.sessions.activate(index);
        let tab = &mut self.sessions.tabs[index];
        tab.move_cursor(range.offset, false);
        if range.size > 0 {
            tab.select_to(end - 1);
        }
        tab.view.first_row = range.offset / tab.view.bytes_per_row;
        Ok(())
    }
}
