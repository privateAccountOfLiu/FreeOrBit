use crate::app::{
    FreeOrBitApp, document_lifecycle, reveal_in_file_manager, tool_commands::StringSourceKind,
};
use crate::ui::{
    dock::DockTab,
    i18n::localized,
    workspace_bar::{self, Action, WorkspaceBar},
};
use eframe::egui;
use freeorbit_core::format_bytes;

impl FreeOrBitApp {
    pub(super) fn workspace_bar(&mut self, ui: &mut egui::Ui) {
        let language = self.preferences.language;
        let tab = self.sessions.current();
        let size = if tab.document.is_empty() {
            String::new()
        } else {
            format_bytes(tab.document.len())
        };
        let source = if tab.raw_device_source.is_some() {
            localized(language, "Disk", "磁盘")
        } else if tab.document.is_empty() {
            ""
        } else {
            match self.analysis_tools.source_kind.get(tab) {
                Some(StringSourceKind::Pe) => "PE",
                Some(StringSourceKind::Elf) => "ELF",
                Some(StringSourceKind::MachO) => "Mach-O",
                Some(StringSourceKind::Memory) => localized(language, "Memory", "内存"),
                None => localized(language, "Binary", "二进制"),
            }
        };
        let visible = std::iter::once(DockTab::Documents)
            .chain(DockTab::ALL.iter().copied())
            .filter(|tab| self.panels.visible(*tab))
            .collect::<Vec<_>>();
        let tabs = self
            .sessions
            .tabs
            .iter()
            .map(|tab| crate::ui::document_tabs::TabView {
                session_id: tab.session_id,
                name: crate::ui::i18n::document_name(
                    language,
                    &tab.name,
                    tab.document.path().is_none(),
                ),
                dirty: tab.document.is_dirty(),
                path: tab.document.path(),
            })
            .collect::<Vec<_>>();

        let action = workspace_bar::show(
            ui,
            WorkspaceBar {
                language,
                tabs: &tabs,
                active: self.sessions.active_tab,
                single: self.panels.single_panel(),
                visible: &visible,
                mode: self.panels.mode,
                source,
                size: &size,
                read_only: tab.export_only(),
                scanning: self
                    .analysis_tools
                    .static_analysis
                    .running_for(tab.job_owner()),
            },
        );
        match action {
            Some(Action::Layout(mode)) => {
                self.panels.mode = mode;
                self.panels.adapt(ui.ctx().content_rect().width());
            }
            Some(Action::Panel(tab)) => self.reveal_panel(tab),
            Some(Action::Document(action)) => self.handle_tab_action(action, ui.ctx()),
            None => {}
        }
    }

    fn handle_tab_action(
        &mut self,
        action: crate::ui::document_tabs::TabAction,
        context: &egui::Context,
    ) {
        match action {
            crate::ui::document_tabs::TabAction::Activate(session) => {
                if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session)
                {
                    self.activate_tab(index);
                }
            }
            crate::ui::document_tabs::TabAction::Close(session) => {
                self.close_session(session);
            }
            crate::ui::document_tabs::TabAction::CloseOthers(keep) => {
                for index in (0..self.sessions.tabs.len()).rev() {
                    if self.sessions.tabs[index].session_id == keep {
                        continue;
                    }
                    self.close_tab(index);
                    if self.session_dialogs.has_close_request() {
                        break;
                    }
                }
            }
            crate::ui::document_tabs::TabAction::CopyPath(path) => {
                context.copy_text(path.display().to_string());
            }
            crate::ui::document_tabs::TabAction::RevealPath(path) => {
                reveal_in_file_manager(&path);
            }
        }
    }
}
