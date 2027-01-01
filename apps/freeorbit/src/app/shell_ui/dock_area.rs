use crate::app::FreeOrBitApp;
use crate::ui::{
    dock::{self, DockTab},
    theme,
};
use eframe::egui;
use egui_dock::TabViewer;

impl FreeOrBitApp {
    pub(in crate::app) fn workspace_area(&mut self, ui: &mut egui::Ui) {
        let single = self.panels.single_panel();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::colors(ui.ctx()).background))
            .show(ui, |ui| {
                if let Some(mut tab) = single {
                    egui::Frame::new()
                        .fill(theme::colors(ui.ctx()).layer)
                        .inner_margin(5)
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            ui.push_id(tab, |ui| DockTabViewer { app: self }.ui(ui, &mut tab));
                        });
                } else {
                    let mut tree = self.panels.begin_render();
                    egui_dock::DockArea::new(&mut tree)
                        .style(dock::dock_style(ui))
                        .show_close_buttons(true)
                        .show_leaf_close_all_buttons(false)
                        .show_inside(ui, &mut DockTabViewer { app: self });
                    if self.panels.end_render(tree) {
                        self.mark_layout_customized();
                    }
                }
            });
    }
}

/// Bridges egui_dock tab rendering into the app's panel content methods.
struct DockTabViewer<'a> {
    app: &'a mut FreeOrBitApp,
}

impl TabViewer for DockTabViewer<'_> {
    type Tab = DockTab;

    fn id(&mut self, tab: &mut DockTab) -> egui::Id {
        egui::Id::new(*tab)
    }

    fn title(&mut self, tab: &mut DockTab) -> egui::WidgetText {
        tab.title(self.app.language()).into()
    }

    // Each tool owns its scrolling viewport. A second, horizontally scrolling
    // dock viewport feeds the previous content width back into the next frame.
    fn scroll_bars(&self, _tab: &DockTab) -> [bool; 2] {
        [false, false]
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut DockTab) {
        match tab {
            DockTab::Documents => self.app.hex_view_contents(ui),
            DockTab::Explorer => self.app.explorer_tab_ui(ui),
            DockTab::Bookmarks => self.app.bookmarks_tab_ui(ui),
            DockTab::SearchResults => self.app.search_results_tab_ui(ui),
            DockTab::Structure => self.app.structure_tab_ui(ui),
            DockTab::StaticAnalysis => self.app.static_analysis_tab_ui(ui),
            DockTab::Inspector => self.app.inspector_tab_ui(ui),
            DockTab::Checksum => self.app.checksum_tab_ui(ui),
            DockTab::Compare => self.app.compare_tab_ui(ui),
            DockTab::Disassembly => self.app.disassembly_tab_ui(ui),
        }
    }

    fn is_closeable(&self, tab: &DockTab) -> bool {
        *tab != DockTab::Documents
    }

    fn on_close(&mut self, _tab: &mut DockTab) -> egui_dock::tab_viewer::OnCloseResponse {
        self.app.mark_layout_customized();
        egui_dock::tab_viewer::OnCloseResponse::Close
    }
}
