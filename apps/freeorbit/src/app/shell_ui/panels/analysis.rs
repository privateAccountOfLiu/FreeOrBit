use crate::app::FreeOrBitApp;
use crate::persistence::ByteOrderPreference;
use crate::tools::{
    hash::HashAction,
    inspector::{InspectorAction, InspectorView},
    static_analysis::StaticAnalysisView,
};
use crate::ui::{controls as widgets, dock::DockTab, i18n::localized, navigation::SearchMode};
use eframe::egui;

impl FreeOrBitApp {
    pub(crate) fn inspector_tab_ui(&mut self, ui: &mut egui::Ui) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        let view = InspectorView {
            owner: tab.job_owner(),
            document: &tab.document,
            cursor: tab.view.cursor,
            selection: tab.selection(),
            language: self.preferences.language,
            byte_order: match self.preferences.byte_order {
                ByteOrderPreference::Little => freeorbit_core::ByteOrder::Little,
                ByteOrderPreference::Big => freeorbit_core::ByteOrder::Big,
            },
            bytes_per_row: tab.view.bytes_per_row,
            process_pid: tab.process_source.as_ref().map(|source| source.pid()),
            device: tab
                .raw_device_source
                .as_ref()
                .map(|source| (source.path(), source.geometry().bytes_per_sector)),
            can_review_process: tab.document.is_dirty()
                && !self.source_tools.write_back.process_busy(),
            can_review_device: self.is_administrator
                && tab.document.is_dirty()
                && !self.source_tools.write_back.device_busy(),
        };
        match self.analysis_tools.inspector.ui(ui, &view) {
            Some(InspectorAction::Search(raw)) => {
                self.navigation.search_mode = SearchMode::Hex;
                self.navigation.search_text = raw
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                self.reveal_panel(DockTab::SearchResults);
                self.search();
            }
            Some(InspectorAction::ReviewProcess) => self.prepare_process_write(),
            Some(InspectorAction::ReviewDevice) => self.prepare_device_write(),
            None => {}
        }
    }

    pub(crate) fn static_analysis_tab_ui(&mut self, ui: &mut egui::Ui) {
        let language = self.preferences.language;
        let source_label = self
            .analysis_tools
            .source_kind
            .get(self.sessions.current())
            .map(|kind| kind.label(language))
            .unwrap_or(localized(language, "binary", "二进制"));
        let tab = &mut self.sessions.tabs[self.sessions.active_tab];
        let view = StaticAnalysisView {
            session_id: tab.session_id,
            name: &crate::ui::i18n::document_name(
                language,
                &tab.name,
                tab.document.path().is_none(),
            ),
            path: tab.document.path(),
            revision: tab.document.revision(),
            address_base: tab.address_base,
            source_generation: tab.document.source_generation(),
            cursor: tab.view.cursor,
            language,
            source_label,
        };
        let actions = tab.static_analysis.ui(ui, &view);
        if actions.cancel
            && let Some(owner) = self.analysis_tools.static_analysis.cancel(&self.jobs)
            && let Some(tab) = self
                .sessions
                .tabs
                .iter_mut()
                .find(|tab| tab.session_id == owner.session_id)
        {
            tab.static_analysis.cache.stop_scan();
        }
        if actions.run {
            self.start_static_analysis();
        }
        if let Some(offset) = actions.jump_to {
            let tab = self.current_mut();
            tab.move_cursor(offset, false);
            tab.view.first_row = offset / tab.view.bytes_per_row;
            self.reveal_editor();
        }
    }

    pub(crate) fn checksum_tab_ui(&mut self, ui: &mut egui::Ui) {
        let owner = self.current().job_owner();
        let selection = self.current().selection();
        let mut hash_action = None;
        let mut byte_action = None;
        widgets::panel_scroll(ui, ("checksum", owner.session_id), |ui| {
            hash_action = self
                .analysis_tools
                .hash
                .ui(ui, self.preferences.language, owner);
            ui.add_space(10.0);
            byte_action =
                self.analysis_tools
                    .byte_operations
                    .ui(ui, self.preferences.language, selection);
        });
        match hash_action {
            Some(HashAction::Calculate) => self.calculate_digest(),
            Some(HashAction::Cancel) => self.analysis_tools.hash.cancel(&self.jobs),
            None => {}
        }
        if let Some(tool) = byte_action {
            self.error = self
                .analysis_tools
                .byte_operations
                .apply(
                    &mut self.sessions.tabs[self.sessions.active_tab].document,
                    selection,
                    tool,
                )
                .err();
        } else if let Some(error) = self.analysis_tools.byte_operations.take_error() {
            self.error = Some(error);
        }
    }
}
