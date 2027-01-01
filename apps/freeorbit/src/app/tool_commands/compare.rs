use crate::app::FreeOrBitApp;
use crate::tools::compare::LiveCompareRequest;
use crate::ui::{dock, i18n::localized};
use eframe::egui;
use freeorbit_core::JobOwner;

impl FreeOrBitApp {
    pub(crate) fn compare_tab_ui(&mut self, ui: &mut egui::Ui) {
        let actions = self
            .analysis_tools
            .compare
            .ui(ui, self.preferences.language);
        if actions.cancel {
            self.analysis_tools.compare.cancel(&self.jobs);
        }
        if actions.cancel_export {
            self.analysis_tools.compare.cancel_export(&self.jobs);
        }
        if actions.export {
            self.export_compare_matches();
        }
    }

    pub(in crate::app) fn compare_files(&mut self) {
        let Some(left) = rfd::FileDialog::new()
            .set_title(localized(
                self.language(),
                "Select left file",
                "选择左侧文件",
            ))
            .pick_file()
        else {
            return;
        };
        let Some(right) = rfd::FileDialog::new()
            .set_title(localized(
                self.language(),
                "Select right file",
                "选择右侧文件",
            ))
            .pick_file()
        else {
            return;
        };
        match self
            .analysis_tools
            .compare
            .compare_files(&mut self.jobs, left, right)
        {
            Ok(()) => {
                self.reveal_panel(dock::DockTab::Compare);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app) fn compare_snapshot_to_live(&mut self) {
        let tab = self.current();
        let Some(origin) = tab.snapshot_origin else {
            self.error = Some("The current session is not a memory snapshot".into());
            return;
        };
        let Some(live) = self.sessions.tabs.iter().find(|tab| {
            tab.session_id == origin.live_session_id
                && tab
                    .process_source
                    .as_ref()
                    .is_some_and(|source| source.pid() == origin.pid)
        }) else {
            self.error = Some("The originating LIVE session is no longer open".into());
            return;
        };
        let request = LiveCompareRequest {
            snapshot: tab.document.snapshot(),
            snapshot_owner: JobOwner {
                session_id: tab.session_id,
                revision: tab.document.revision(),
                source_generation: tab.document.source_generation(),
            },
            live_owner: JobOwner {
                session_id: live.session_id,
                revision: live.document.revision(),
                source_generation: live.document.source_generation(),
            },
            source: live
                .process_source
                .as_ref()
                .expect("matched process source")
                .clone(),
            pid: origin.pid,
            start: origin.start,
        };
        match self
            .analysis_tools
            .compare
            .compare_live(&mut self.jobs, request)
        {
            Ok(()) => {
                self.reveal_panel(dock::DockTab::Compare);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn export_compare_matches(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("compare_match_export.txt")
            .save_file()
        else {
            return;
        };
        match self.analysis_tools.compare.export(&mut self.jobs, path) {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }
}
