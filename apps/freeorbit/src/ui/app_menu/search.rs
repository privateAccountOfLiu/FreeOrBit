use super::{MenuAction, helpers::command_button};
use crate::{
    command_registry::AppCommand,
    ui::i18n::{Language, Text as UiText, tr},
};
use eframe::egui;

pub(super) fn search_menu(ui: &mut egui::Ui, language: Language, actions: &mut Vec<MenuAction>) {
    ui.menu_button(tr(language, UiText::Search), |ui| {
        command_button(
            ui,
            tr(language, UiText::FindReplace),
            AppCommand::FindReplace,
            actions,
        );
        command_button(
            ui,
            tr(language, UiText::PreviousResult),
            AppCommand::PreviousResult,
            actions,
        );
        command_button(
            ui,
            tr(language, UiText::NextResult),
            AppCommand::NextResult,
            actions,
        );
    });
}
