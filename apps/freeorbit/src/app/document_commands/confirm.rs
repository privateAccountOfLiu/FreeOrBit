use crate::app::{FreeOrBitApp, document_lifecycle};
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn close_confirmation(&mut self, context: &egui::Context) {
        use crate::ui::session_dialogs::{CloseChoice, CloseTarget};

        let name = self
            .session_dialogs
            .close_target()
            .and_then(|target| match target {
                CloseTarget::Session(session) => {
                    document_lifecycle::session_index(&self.sessions.tabs, session)
                        .map(|index| self.sessions.tabs[index].name.clone())
                }
                CloseTarget::Application => None,
            });
        let Some(choice) =
            self.session_dialogs
                .show_close(context, self.preferences.language, name.as_deref())
        else {
            return;
        };
        match choice {
            CloseChoice::Save(target) => {
                let saved = match target {
                    CloseTarget::Session(session) => {
                        document_lifecycle::session_index(&self.sessions.tabs, session)
                            .is_some_and(|index| self.save_tab(index))
                    }
                    CloseTarget::Application => self.save_all_dirty_tabs(),
                };
                if saved {
                    self.finish_close(context, target);
                }
            }
            CloseChoice::Discard(target) => self.finish_close(context, target),
            CloseChoice::Cancel => self.session_dialogs.dismiss_close(),
        }
    }

    pub(in crate::app) fn finish_close(
        &mut self,
        context: &egui::Context,
        target: crate::ui::session_dialogs::CloseTarget,
    ) {
        use crate::ui::session_dialogs::CloseTarget;

        self.session_dialogs.dismiss_close();
        match target {
            CloseTarget::Session(session) => {
                if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session)
                {
                    self.remove_tab(index);
                }
            }
            CloseTarget::Application => {
                self.allow_exit = true;
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(in crate::app) fn reload_confirmation(&mut self, context: &egui::Context) {
        use crate::ui::session_dialogs::ReloadChoice;

        let name = self
            .session_dialogs
            .reload_session()
            .and_then(|session| document_lifecycle::session_index(&self.sessions.tabs, session))
            .map(|index| self.sessions.tabs[index].name.clone());
        match self
            .session_dialogs
            .show_reload(context, self.preferences.language, name.as_deref())
        {
            Some(ReloadChoice::Reload(session)) => {
                self.session_dialogs.dismiss_reload();
                if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session)
                {
                    self.reload_tab(index);
                }
            }
            Some(ReloadChoice::Cancel) => self.session_dialogs.dismiss_reload(),
            None => {}
        }
    }
}
