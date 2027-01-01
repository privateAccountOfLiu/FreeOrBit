use super::{FreeOrBitApp, session_persistence, workspace_panels::PanelChange};
use crate::document_tab::DocumentTab;
use crate::persistence::{Settings, WorkspaceLayout};
use crate::ui::{dock, dock::DockTab, i18n::Language};

impl FreeOrBitApp {
    fn settings(&self) -> Settings {
        let mut settings = Settings {
            template_directories: self.templates.directories().to_vec(),
            frida_executable: self.integration_workbench.frida_executable().to_owned(),
            goto_history: self.navigation.goto_history.clone(),
            recent_files: self.recents.files().to_vec(),
            ..Settings::default()
        };
        self.preferences.write_to_settings(&mut settings);
        settings
    }

    pub(super) fn persist_settings_if_needed(&mut self) {
        if !self.persistence_coordinator.settings_dirty() {
            return;
        }
        let settings = self.settings();
        if let Some(error) = self.persistence_coordinator.persist_settings(&settings) {
            self.error = Some(error);
        }
    }

    pub(super) fn persist_workspace(&mut self, force: bool) {
        if !self.persistence_coordinator.workspace_due(force) {
            return;
        }
        let workspace = session_persistence::build_workspace(
            &self.sessions.tabs,
            self.sessions.active_tab,
            self.panels.tree(),
        );
        if let Some(error) = self.persistence_coordinator.persist_workspace(workspace) {
            self.error = Some(error);
        }
    }

    /// Save only the disk-backed state on explicit discard. Do this before
    /// sending Close because a programmatic close may skip the next UI frame.
    pub(super) fn persist_exit(&mut self, discard: bool) -> bool {
        if !self.persistence_coordinator.workspace_due(true) {
            return true;
        }
        let snapshot = if discard {
            session_persistence::after_discard
        } else {
            session_persistence::build_workspace
        };
        let workspace = snapshot(
            &self.sessions.tabs,
            self.sessions.active_tab,
            self.panels.tree(),
        );
        if let Some(error) = self.persistence_coordinator.persist_workspace(workspace) {
            self.error = Some(error);
            return false;
        }
        // A subsequent close event must not persist the discarded buffers.
        self.persistence_coordinator.disable_workspace();
        true
    }

    pub(super) fn current(&self) -> &DocumentTab {
        self.sessions.current()
    }

    pub(super) fn current_mut(&mut self) -> &mut DocumentTab {
        self.sessions.current_mut()
    }

    pub(super) fn apply_workspace_layout(&mut self, layout: WorkspaceLayout) {
        self.preferences.workspace_layout = layout;
        if let Some(preset) = dock::preset_for(layout) {
            self.panels.reset(preset);
        }
        if layout == WorkspaceLayout::Memory && self.current().process_source.is_some() {
            self.source_tools.memory_map.show_memory_map = true;
        }
        self.persistence_coordinator.mark_settings();
        self.persistence_coordinator.mark_workspace();
    }

    pub(crate) fn set_panel_visible(&mut self, tab: DockTab, visible: bool) {
        let change = if visible {
            PanelChange::Reveal(tab)
        } else {
            PanelChange::Close(tab)
        };
        if self.panels.request(change) {
            self.mark_layout_customized();
        }
    }

    pub(super) fn toggle_panel(&mut self, tab: DockTab) {
        if let Some(active) = self.panels.single_panel() {
            self.reveal_panel(if active == tab {
                DockTab::Documents
            } else {
                tab
            });
        } else {
            self.set_panel_visible(tab, !self.panels.contains(tab));
        }
    }

    pub(crate) fn reveal_panel(&mut self, tab: DockTab) {
        self.set_panel_visible(tab, true);
    }

    pub(super) fn reveal_editor(&mut self) {
        self.reveal_panel(DockTab::Documents);
    }

    pub(super) fn open_static_analysis(&mut self) {
        self.reveal_panel(DockTab::StaticAnalysis);
        if self
            .analysis_tools
            .static_analysis
            .running_for(self.current().job_owner())
        {
            return;
        }
        let needs_analysis = !self.current().static_analysis.cache.is_current(
            self.current().document.revision(),
            self.current().document.source_generation(),
        );
        if needs_analysis && !self.current().document.is_empty() {
            self.start_static_analysis();
        }
    }

    pub(crate) fn language(&self) -> Language {
        self.preferences.language
    }

    pub(crate) fn mark_layout_customized(&mut self) {
        self.preferences.workspace_layout = WorkspaceLayout::Custom;
        self.persistence_coordinator.mark_settings();
        self.persistence_coordinator.mark_workspace();
    }
}
