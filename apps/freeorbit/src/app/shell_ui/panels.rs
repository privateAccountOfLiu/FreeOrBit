mod analysis;
mod explorer;

use crate::app::FreeOrBitApp;
use crate::app::tool_commands::bookmark_view;
use crate::tools::bookmarks::BookmarkAction;
use crate::ui::panels::{search_results::SearchResultsView, structure};
use eframe::egui;

impl FreeOrBitApp {
    pub(crate) fn bookmarks_tab_ui(&mut self, ui: &mut egui::Ui) {
        let view = bookmark_view(&mut self.sessions.tabs[self.sessions.active_tab]);
        match self
            .analysis_tools
            .bookmarks
            .ui(ui, self.preferences.language, view)
        {
            Some(BookmarkAction::Import) => self.import_bookmarks(),
            Some(BookmarkAction::Export) => self.export_bookmarks(),
            Some(BookmarkAction::Navigate(offset)) => {
                let tab = self.current_mut();
                tab.move_cursor(offset, false);
                tab.view.first_row = offset / tab.view.bytes_per_row;
                self.reveal_editor();
            }
            None => {}
        }
        if let Some(message) = self.analysis_tools.bookmarks.take_message() {
            self.error = Some(message);
        }
    }

    pub(crate) fn search_results_tab_ui(&mut self, ui: &mut egui::Ui) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        let view = SearchResultsView {
            session: tab.session_id,
            results: &tab.search_results,
            active_result: tab.active_result,
            address_base: tab.address_base,
            language: self.preferences.language,
        };
        if let Some((index, _offset)) = self.analysis_tools.search_results_panel.ui(ui, view) {
            self.current_mut().select_search_result(index);
            self.reveal_editor();
        }
    }

    pub(crate) fn structure_tab_ui(&mut self, ui: &mut egui::Ui) {
        let action = {
            let tab = &mut self.sessions.tabs[self.sessions.active_tab];
            structure::panel(
                ui,
                &mut tab.structure,
                &tab.document,
                tab.view.cursor,
                self.templates.library(),
            )
        };
        if let Some(action) = action {
            self.handle_structure_action(action);
        }
    }
}
