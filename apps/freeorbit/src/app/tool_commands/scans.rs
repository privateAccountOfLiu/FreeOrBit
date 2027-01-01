use crate::app::FreeOrBitApp;
use crate::tools::{
    numeric_search::{NumericSearchAction, NumericSearchConfig},
    orf::OrfView,
};
use eframe::egui;
use freeorbit_core::JobOwner;

impl FreeOrBitApp {
    pub(in crate::app) fn open_orf(&mut self) {
        self.analysis_tools
            .orf
            .open(self.current().session_id, &self.jobs);
    }

    pub(in crate::app) fn start_orf_scan(&mut self) {
        let Some(session) = self.analysis_tools.orf.bound_session() else {
            return;
        };
        let Some(tab) = self
            .sessions
            .tabs
            .iter()
            .find(|tab| tab.session_id == session)
        else {
            self.analysis_tools.orf.close(&self.jobs);
            self.error = Some("ORF: the bound session is no longer open".into());
            return;
        };
        let snapshot = tab.document.snapshot();
        let owner = JobOwner {
            session_id: tab.session_id,
            revision: tab.document.revision(),
            source_generation: tab.document.source_generation(),
        };
        let selection = tab.selection();
        match self
            .analysis_tools
            .orf
            .run(&mut self.jobs, snapshot, owner, selection)
        {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app) fn numeric_search_window(&mut self, context: &egui::Context) {
        let Some(session_id) = self.analysis_tools.numeric_search.bound_session() else {
            return;
        };
        let Some(tab_index) = self
            .sessions
            .tabs
            .iter()
            .position(|tab| tab.session_id == session_id)
        else {
            self.analysis_tools.numeric_search.close(&self.jobs);
            self.error = Some("Numeric search: the bound session is no longer open".to_owned());
            return;
        };

        match self.analysis_tools.numeric_search.show(context) {
            Some(NumericSearchAction::RequestScan(config)) => {
                self.start_numeric_scan(tab_index, config);
            }
            Some(NumericSearchAction::Navigate { offset, width }) => {
                if !self
                    .analysis_tools
                    .numeric_search
                    .navigation_is_current(self.sessions.tabs[tab_index].job_owner())
                {
                    self.error = Some("Numeric search result is stale; scan again".into());
                    return;
                }
                let Some(end) = offset.checked_add(width) else {
                    self.error = Some("Numeric search: result offset overflowed".to_owned());
                    return;
                };
                if end > self.sessions.tabs[tab_index].document.len() {
                    self.error = Some(
                        "Numeric search: the document changed and this result is out of range"
                            .to_owned(),
                    );
                    return;
                }
                self.activate_tab(tab_index);
                let tab = &mut self.sessions.tabs[tab_index];
                tab.view.cursor = offset;
                tab.view.selection_anchor = Some(end - 1);
                tab.reveal_cursor = true;
            }
            Some(NumericSearchAction::Error(error)) => self.error = Some(error),
            Some(NumericSearchAction::Cancel) => {
                self.analysis_tools.numeric_search.cancel(&self.jobs)
            }
            Some(NumericSearchAction::Close) => {
                self.analysis_tools.numeric_search.close(&self.jobs)
            }
            None => {}
        }
    }

    fn start_numeric_scan(&mut self, tab_index: usize, config: NumericSearchConfig) {
        let tab = &self.sessions.tabs[tab_index];
        self.error = self
            .analysis_tools
            .numeric_search
            .start_scan(
                &mut self.jobs,
                tab.document.snapshot(),
                tab.job_owner(),
                tab.selection(),
                tab.view.cursor,
                config,
            )
            .err();
    }

    pub(in crate::app) fn orf_window(&mut self, context: &egui::Context) {
        let Some(session) = self.analysis_tools.orf.bound_session() else {
            return;
        };
        let Some(index) = self
            .sessions
            .tabs
            .iter()
            .position(|tab| tab.session_id == session)
        else {
            self.analysis_tools.orf.close(&self.jobs);
            self.error = Some("ORF: the bound session is no longer open".into());
            return;
        };
        let tab = &self.sessions.tabs[index];
        let owner = JobOwner {
            session_id: tab.session_id,
            revision: tab.document.revision(),
            source_generation: tab.document.source_generation(),
        };
        let view = OrfView {
            session_id: session,
            name: &crate::ui::i18n::document_name(
                self.preferences.language,
                &tab.name,
                tab.document.path().is_none(),
            ),
            cursor: tab.view.cursor,
            result_is_current: self.analysis_tools.orf.result_is_current(owner),
            language: self.preferences.language,
        };
        let actions = self.analysis_tools.orf.show(context, &view);
        if actions.close {
            self.analysis_tools.orf.close(&self.jobs);
        } else if actions.cancel {
            self.analysis_tools.orf.cancel(&self.jobs);
        } else if actions.scan {
            self.start_orf_scan();
        }
        if let Some(offset) = actions.navigate
            && self.analysis_tools.orf.result_is_current(owner)
            && offset < self.sessions.tabs[index].document.len()
        {
            self.activate_tab(index);
            self.sessions.tabs[index].move_cursor(offset, false);
        }
    }
}
