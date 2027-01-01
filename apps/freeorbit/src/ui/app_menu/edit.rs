use super::{
    MenuAction, MenuCapabilities,
    helpers::{action_button, enabled_action_button, enabled_command_button},
};
use crate::{
    command_registry::AppCommand,
    ui::i18n::{Language, Text as UiText, tr},
};
use eframe::egui;

pub(super) fn edit_menu(
    ui: &mut egui::Ui,
    language: Language,
    capabilities: &MenuCapabilities,
    actions: &mut Vec<MenuAction>,
) {
    ui.menu_button(tr(language, UiText::Edit), |ui| {
        enabled_command_button(
            ui,
            capabilities.can_undo,
            tr(language, UiText::Undo),
            AppCommand::Undo,
            actions,
        );
        enabled_command_button(
            ui,
            capabilities.can_redo,
            tr(language, UiText::Redo),
            AppCommand::Redo,
            actions,
        );
        ui.separator();
        enabled_action_button(
            ui,
            capabilities.has_bytes && capabilities.can_resize,
            tr(language, UiText::Cut),
            MenuAction::Cut,
            actions,
        );
        enabled_action_button(
            ui,
            capabilities.has_bytes,
            tr(language, UiText::CopyHex),
            MenuAction::CopyHex,
            actions,
        );
        enabled_action_button(
            ui,
            capabilities.has_bytes,
            tr(language, UiText::CopyAscii),
            MenuAction::CopyAscii,
            actions,
        );
        ui.separator();
        action_button(
            ui,
            crate::ui::i18n::text(ui.ctx(), "Fill selection with 00"),
            MenuAction::Fill(0),
            actions,
        );
        action_button(
            ui,
            crate::ui::i18n::text(ui.ctx(), "Fill selection with FF"),
            MenuAction::Fill(0xFF),
            actions,
        );
        ui.separator();
        action_button(
            ui,
            crate::ui::i18n::text(ui.ctx(), "Locate structure field       Ctrl+J"),
            MenuAction::LocateStructure,
            actions,
        );
    });
}
