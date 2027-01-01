use eframe::egui::{self, Vec2};
use freeorbit_core::SessionId;

use super::{controls as widgets, i18n::Language};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseTarget {
    Session(SessionId),
    Application,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseChoice {
    Save(CloseTarget),
    Discard(CloseTarget),
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReloadChoice {
    Reload(SessionId),
    Cancel,
}

#[derive(Default)]
pub(crate) struct SessionDialogs {
    close: Option<CloseTarget>,
    reload: Option<SessionId>,
    keep: Option<SessionId>,
}

impl SessionDialogs {
    pub(crate) fn is_pending(&self) -> bool {
        self.close.is_some() || self.reload.is_some()
    }

    pub(crate) fn closing_others(&self) -> Option<SessionId> {
        self.keep
    }

    pub(crate) fn continue_closing_others(&mut self, keep: SessionId) {
        self.keep = Some(keep);
    }

    pub(crate) fn request_close(&mut self, session: SessionId) {
        self.keep = None;
        self.close = Some(CloseTarget::Session(session));
    }

    pub(crate) fn request_exit(&mut self) {
        self.keep = None;
        self.reload = None;
        self.close = Some(CloseTarget::Application);
    }

    pub(crate) fn request_reload(&mut self, session: SessionId) {
        self.reload = Some(session);
    }

    pub(crate) fn has_close_request(&self) -> bool {
        self.close.is_some()
    }

    pub(crate) fn close_target(&self) -> Option<CloseTarget> {
        self.close
    }

    pub(crate) fn reload_session(&self) -> Option<SessionId> {
        self.reload
    }

    pub(crate) fn dismiss_close(&mut self) {
        self.keep = None;
        self.close = None;
    }

    pub(crate) fn dismiss_reload(&mut self) {
        self.reload = None;
    }

    pub(crate) fn show_close(
        &self,
        context: &egui::Context,
        language: Language,
        document_name: Option<&str>,
    ) -> Option<CloseChoice> {
        let target = self.close?;
        if context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return Some(CloseChoice::Cancel);
        }
        let name = match target {
            CloseTarget::Session(_) => document_name.unwrap_or("document"),
            CloseTarget::Application => match language {
                Language::English => "all modified documents",
                Language::SimplifiedChinese => "所有已修改的文档",
            },
        };
        let detail = match language {
            Language::English => {
                format!("Changes to {name} will be lost if you do not save them.")
            }
            Language::SimplifiedChinese => match target {
                CloseTarget::Application => "如果不保存，所有文档的未保存更改都将丢失。".to_owned(),
                CloseTarget::Session(_) => format!("如果不保存，对“{name}”的更改将会丢失。"),
            },
        };
        let mut choice = None;
        widgets::fixed_footer_modal_window(
            context,
            super::i18n::localized(language, "Unsaved Changes", "未保存的更改"),
            Vec2::new(430.0, 208.0),
        )
        .id(egui::Id::new("unsaved_changes_dialog_v3"))
        .order(egui::Order::Foreground)
        .show(context, |ui| {
            ui.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
            widgets::dialog_body_scroll(ui, "unsaved_changes_dialog_body", 56.0, |ui| {
                widgets::dialog_header(
                    ui,
                    super::i18n::localized(
                        language,
                        "Save changes before closing?",
                        "关闭前保存更改？",
                    ),
                    &detail,
                );
            });
            widgets::action_bar(ui, |ui| {
                if ui
                    .add(widgets::primary_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Save"),
                    ))
                    .clicked()
                {
                    choice = Some(CloseChoice::Save(target));
                }
                if ui
                    .add(widgets::destructive_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Don't Save"),
                    ))
                    .clicked()
                {
                    choice = Some(CloseChoice::Discard(target));
                }
                if ui
                    .add(widgets::secondary_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Cancel"),
                    ))
                    .clicked()
                {
                    choice = Some(CloseChoice::Cancel);
                }
            });
        });
        choice
    }

    pub(crate) fn show_reload(
        &self,
        context: &egui::Context,
        language: Language,
        document_name: Option<&str>,
    ) -> Option<ReloadChoice> {
        let session = self.reload?;
        if context.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return Some(ReloadChoice::Cancel);
        }
        let name = document_name.unwrap_or("document");
        let detail = match language {
            Language::English => {
                format!("Reloading {name} from disk will discard all unsaved changes.")
            }
            Language::SimplifiedChinese => {
                format!("从磁盘重新加载“{name}”将放弃所有未保存的更改。")
            }
        };
        let mut choice = None;
        widgets::fixed_footer_modal_window(
            context,
            super::i18n::localized(language, "Reload File", "重新加载文件"),
            Vec2::new(430.0, 208.0),
        )
        .id(egui::Id::new("reload_file_dialog_v3"))
        .order(egui::Order::Foreground)
        .show(context, |ui| {
            ui.memory_mut(|memory| memory.set_modal_layer(ui.layer_id()));
            widgets::dialog_body_scroll(ui, "reload_file_dialog_body", 56.0, |ui| {
                widgets::dialog_header(
                    ui,
                    super::i18n::localized(
                        language,
                        "Discard changes and reload?",
                        "放弃更改并重新加载？",
                    ),
                    &detail,
                );
            });
            widgets::action_bar(ui, |ui| {
                if ui
                    .add(widgets::destructive_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Discard and Reload"),
                    ))
                    .clicked()
                {
                    choice = Some(ReloadChoice::Reload(session));
                }
                if ui
                    .add(widgets::secondary_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Cancel"),
                    ))
                    .clicked()
                {
                    choice = Some(ReloadChoice::Cancel);
                }
            });
        });
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_and_reload_requests_keep_stable_session_identity() {
        let first = SessionId::new();
        let second = SessionId::new();
        let mut dialogs = SessionDialogs::default();
        dialogs.request_close(first);
        dialogs.request_reload(second);

        assert_eq!(dialogs.close, Some(CloseTarget::Session(first)));
        assert_eq!(dialogs.reload, Some(second));
        dialogs.dismiss_close();
        dialogs.dismiss_reload();
        assert!(!dialogs.has_close_request());
        assert_eq!(dialogs.reload, None);
    }
}
