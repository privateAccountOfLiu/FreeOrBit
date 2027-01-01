use crate::app::FreeOrBitApp;
use eframe::egui;
use freeorbit_windows::{enable_debug_privilege, restart_as_administrator};

impl FreeOrBitApp {
    pub(in crate::app) fn windows_integration_windows(&mut self, context: &egui::Context) {
        let toggles = self
            .windows_integration
            .show_associations(context, self.preferences.language);
        for (extension, enabled) in toggles {
            if let Err(error) = self
                .windows_integration
                .set_association(&extension, enabled)
            {
                self.error = Some(format!("Windows integration: {error}"));
                break;
            }
        }
        if self
            .windows_integration
            .show_debug_confirmation(context, self.preferences.language)
        {
            match enable_debug_privilege() {
                Ok(()) => {
                    self.debug_privilege_enabled = true;
                    self.error = Some("SeDebugPrivilege enabled for this run".to_owned());
                }
                Err(error) => self.error = Some(format!("SeDebugPrivilege: {error}")),
            }
        }
    }

    pub(in crate::app) fn restart_as_admin(&mut self, context: &egui::Context) {
        if self.is_administrator {
            self.error = Some("FreeOrBit is already running as administrator".to_owned());
            return;
        }
        if self.sessions.tabs.iter().any(|tab| tab.document.is_dirty()) {
            self.error = Some(
                "Save, export or undo all modified sessions before restarting as administrator"
                    .to_owned(),
            );
            return;
        }
        let executable = match std::env::current_exe() {
            Ok(executable) => executable,
            Err(error) => {
                self.error = Some(format!("Locate executable: {error}"));
                return;
            }
        };
        let arguments = std::env::args().skip(1).collect::<Vec<_>>();
        match restart_as_administrator(&executable, &arguments) {
            Ok(()) => {
                self.allow_exit = true;
                self.error = Some("Administrator instance started; closing this window".to_owned());
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => self.error = Some(format!("Restart as administrator: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_rejects_dirty_session_before_os_launch() {
        let mut app = FreeOrBitApp {
            is_administrator: false,
            ..FreeOrBitApp::default()
        };
        app.sessions.tabs[0].document.insert(0, b"changed").unwrap();
        app.restart_as_admin(&egui::Context::default());
        assert!(!app.allow_exit);
        assert!(app.error.as_deref().unwrap().contains("modified sessions"));
    }

    #[test]
    fn elevation_rejects_already_elevated_session() {
        let mut app = FreeOrBitApp {
            is_administrator: true,
            ..FreeOrBitApp::default()
        };
        app.restart_as_admin(&egui::Context::default());
        assert!(!app.allow_exit);
        assert!(app.error.as_deref().unwrap().contains("already running"));
    }
}
