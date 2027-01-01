use crate::persistence::{self, Settings, Workspace};
use std::time::{Duration, Instant};

pub(in crate::app) struct PersistenceCoordinator {
    settings_dirty: bool,
    workspace_enabled: bool,
    workspace_dirty: bool,
    workspace_last_save: Instant,
}

impl Default for PersistenceCoordinator {
    fn default() -> Self {
        Self {
            settings_dirty: false,
            workspace_enabled: true,
            workspace_dirty: true,
            workspace_last_save: Instant::now(),
        }
    }
}

impl PersistenceCoordinator {
    pub(in crate::app) fn mark_settings(&mut self) {
        self.settings_dirty = true;
    }

    pub(in crate::app) fn mark_workspace(&mut self) {
        self.workspace_dirty = true;
    }

    #[cfg(test)]
    pub(in crate::app) fn settings_dirty(&self) -> bool {
        self.settings_dirty
    }

    pub(in crate::app) fn workspace_restored(&mut self) {
        self.workspace_dirty = false;
        self.workspace_last_save = Instant::now();
    }

    pub(in crate::app) fn disable_workspace(&mut self) {
        self.workspace_enabled = false;
        self.workspace_dirty = false;
    }

    pub(in crate::app) fn discard_settings_changes(&mut self) {
        self.settings_dirty = false;
    }

    pub(in crate::app) fn persist_settings(&mut self, settings: &Settings) -> Option<String> {
        if !self.settings_dirty {
            return None;
        }
        let Some(path) = persistence::settings_path() else {
            return Some("Settings: LOCALAPPDATA is unavailable".to_owned());
        };
        match persistence::save(&path, settings) {
            Ok(()) => {
                self.settings_dirty = false;
                None
            }
            Err(error) => Some(format!("Settings: {error}")),
        }
    }

    pub(in crate::app) fn workspace_due(&self, force: bool) -> bool {
        self.workspace_enabled
            && (force
                || self.workspace_dirty
                    && self.workspace_last_save.elapsed() >= Duration::from_secs(10))
    }

    pub(in crate::app) fn persist_workspace(
        &mut self,
        workspace: Result<Workspace, String>,
    ) -> Option<String> {
        let Some(path) = persistence::workspace_path() else {
            return Some("Workspace: LOCALAPPDATA is unavailable".to_owned());
        };
        match workspace.and_then(|workspace| persistence::save_workspace(&path, &workspace)) {
            Ok(()) => {
                self.workspace_dirty = false;
                self.workspace_last_save = Instant::now();
                None
            }
            Err(error) => Some(format!("Workspace autosave: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_autosave_is_throttled_but_force_bypasses_delay() {
        let coordinator = PersistenceCoordinator::default();
        assert!(!coordinator.workspace_due(false));
        assert!(coordinator.workspace_due(true));
    }

    #[test]
    fn disabled_workspace_never_becomes_due() {
        let mut coordinator = PersistenceCoordinator::default();
        coordinator.disable_workspace();
        assert!(!coordinator.workspace_due(false));
        assert!(!coordinator.workspace_due(true));
    }
}
