use super::{
    FreeOrBitApp, preferences::AppPreferences, recent_history::RecentHistory, session_persistence,
    template_catalog::TemplateCatalog,
};
use crate::persistence::{Settings, Workspace};
use crate::ui::{dock, navigation::NavigationState};
use std::path::PathBuf;

impl FreeOrBitApp {
    #[cfg(test)]
    pub fn with_files(paths: Vec<PathBuf>) -> Self {
        Self::with_files_and_settings(paths, Settings::default(), None)
    }

    pub fn with_files_and_settings(
        paths: Vec<PathBuf>,
        settings: Settings,
        warning: Option<String>,
    ) -> Self {
        let preferences = AppPreferences::from_settings(&settings);
        let templates = TemplateCatalog::from_directories(settings.template_directories);
        let mut app = Self {
            preferences,
            templates,
            panels: dock::preset_for(settings.workspace_layout)
                .unwrap_or_else(dock::binary_preset)
                .into(),
            navigation: NavigationState::with_goto_history(settings.goto_history),
            recents: RecentHistory::from_files(settings.recent_files),
            error: warning,
            ..Self::default()
        };
        app.integration_workbench
            .set_frida_executable(settings.frida_executable);
        let mut errors = Vec::new();
        for (index, path) in paths.into_iter().enumerate() {
            if let Err(error) = app.open_path(&path, index == 0) {
                errors.push(format!("{}: {error}", path.display()));
            }
        }
        if !errors.is_empty() {
            app.error = Some(errors.join(" | "));
        }
        app
    }

    pub fn restore_workspace(&mut self, workspace: Workspace) -> Vec<String> {
        let restored = session_persistence::restore_workspace(workspace, self.templates.entries());
        if !restored.tabs.is_empty() {
            self.sessions.restore(restored.tabs, restored.active_tab);
        }
        if let Some(dock) = restored.dock {
            self.panels = dock.into();
        }
        if !restored.warnings.is_empty() {
            self.error = Some(restored.warnings.join(" | "));
        }
        self.persistence_coordinator.workspace_restored();
        restored.warnings
    }

    pub fn disable_workspace_persistence(&mut self) {
        self.persistence_coordinator.disable_workspace();
    }
}
