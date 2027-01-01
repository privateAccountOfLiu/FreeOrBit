use crate::app::FreeOrBitApp;
use crate::command_registry::{AppCommand, CommandAvailability};
use crate::persistence::WorkspaceLayout;
use crate::ui::dock;
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn command_availability(&self) -> CommandAvailability {
        let current = self.current();
        CommandAvailability {
            can_undo: current.document.can_undo(),
            can_redo: current.document.can_redo(),
            has_search_results: !current.search_results.is_empty(),
            multiple_tabs: self.sessions.tabs.len() >= 2,
            has_reload_source: current.document.path().is_some()
                || current.process_source.is_some()
                || current.raw_device_source.is_some(),
            has_document_bytes: !current.document.is_empty(),
        }
    }

    pub(in crate::app) fn execute_command(&mut self, context: &egui::Context, command: AppCommand) {
        if self
            .command_availability()
            .disabled_reason(command)
            .is_some()
        {
            return;
        }
        match command {
            AppCommand::NewDocument => self.new_document(),
            AppCommand::OpenFile => self.open(),
            AppCommand::OpenProcess => self.open_process_picker(),
            AppCommand::OpenRawDevice => self.open_raw_device_dialog(),
            AppCommand::Save => self.save_current(),
            AppCommand::SaveAs => self.save_as(),
            AppCommand::Reload => self.request_reload(),
            AppCommand::CloseTab => self.close_tab(self.sessions.active_tab),
            AppCommand::PreviousTab => self.cycle_tab(true),
            AppCommand::NextTab => self.cycle_tab(false),
            AppCommand::Undo => {
                if let Err(error) = self.current_mut().document.undo() {
                    self.error = Some(error.to_string());
                }
            }
            AppCommand::Redo => {
                if let Err(error) = self.current_mut().document.redo() {
                    self.error = Some(error.to_string());
                }
            }
            AppCommand::FindReplace => self.navigation.open_replace(),
            AppCommand::GoToAddress => self.navigation.request_goto_focus(),
            AppCommand::AddBookmark => self.add_bookmark_at_cursor(),
            AppCommand::PreviousResult => self.next_result(true),
            AppCommand::NextResult => self.next_result(false),
            AppCommand::StaticAnalysis => self.open_static_analysis(),
            AppCommand::Checksum => {
                self.reveal_panel(dock::DockTab::Checksum);
                self.calculate_digest();
            }
            AppCommand::CompareFiles => self.compare_files(),
            AppCommand::Disassembly => {
                self.reveal_panel(dock::DockTab::Disassembly);
                self.refresh_disassembly();
            }
            AppCommand::Orf => self.open_orf(),
            AppCommand::NumericSearch => {
                self.analysis_tools
                    .numeric_search
                    .open(self.current().session_id, &self.jobs);
            }
            AppCommand::Script => self.analysis_tools.script.open(),
            AppCommand::AndroidWorkbench => self.integration_workbench.open(),
            AppCommand::BinaryWorkspace => self.apply_workspace_layout(WorkspaceLayout::Binary),
            AppCommand::MemoryWorkspace => self.apply_workspace_layout(WorkspaceLayout::Memory),
            AppCommand::CompareWorkspace => {
                self.apply_workspace_layout(WorkspaceLayout::Compare);
            }
            AppCommand::ToggleExplorer => self.toggle_panel(dock::DockTab::Explorer),
            AppCommand::ToggleInspector => self.toggle_panel(dock::DockTab::Inspector),
            AppCommand::About => self.about_dialog.open(),
        }
        context.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_command_snapshot_tracks_document_and_tab_changes() {
        let mut app = FreeOrBitApp::default();
        assert!(
            app.command_availability()
                .disabled_reason(AppCommand::StaticAnalysis)
                .is_some()
        );
        app.current_mut().document.insert(0, &[0x90]).unwrap();
        let ready = app.command_availability();
        assert_eq!(ready.disabled_reason(AppCommand::StaticAnalysis), None);
        assert_eq!(ready.disabled_reason(AppCommand::Undo), None);

        app.new_document();
        let next = app.command_availability();
        assert_eq!(next.disabled_reason(AppCommand::NextTab), None);
        assert!(next.disabled_reason(AppCommand::StaticAnalysis).is_some());
    }
}
