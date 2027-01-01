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
                    document_lifecycle::session_index(&self.sessions.tabs, session).map(|index| {
                        let tab = &self.sessions.tabs[index];
                        crate::ui::i18n::document_name(
                            self.preferences.language,
                            &tab.name,
                            tab.document.path().is_none(),
                        )
                        .into_owned()
                    })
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
                    self.finish_close(context, target, false);
                }
            }
            CloseChoice::Discard(target) => self.finish_close(context, target, true),
            CloseChoice::Cancel => self.session_dialogs.dismiss_close(),
        }
    }

    pub(in crate::app) fn finish_close(
        &mut self,
        context: &egui::Context,
        target: crate::ui::session_dialogs::CloseTarget,
        discard: bool,
    ) {
        use crate::ui::session_dialogs::CloseTarget;

        let closing_others = self.session_dialogs.closing_others();
        self.session_dialogs.dismiss_close();
        match target {
            CloseTarget::Session(session) => {
                if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session)
                {
                    self.remove_tab(index);
                    if let Some(keep) = closing_others {
                        self.close_other_tabs(keep);
                    }
                }
            }
            CloseTarget::Application => {
                if !self.persist_exit(discard) && discard {
                    // Leave the buffers open if an old recovery file could not
                    // be replaced. The user can retry without losing work.
                    return;
                }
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
