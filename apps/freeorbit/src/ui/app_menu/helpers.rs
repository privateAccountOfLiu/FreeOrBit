use super::MenuAction;
use crate::{command_registry::AppCommand, ui::theme};
use eframe::egui::{self, RichText};

pub(super) fn section_label(ui: &mut egui::Ui, label: &'static str) {
    ui.label(
        RichText::new(label)
            .size(10.0)
            .color(theme::colors(ui.ctx()).text_secondary),
    );
}

pub(super) fn command_button(
    ui: &mut egui::Ui,
    label: &'static str,
    command: AppCommand,
    actions: &mut Vec<MenuAction>,
) {
    enabled_command_button(ui, true, label, command, actions);
}

pub(super) fn enabled_command_button(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &'static str,
    command: AppCommand,
    actions: &mut Vec<MenuAction>,
) {
    let button = egui::Button::new(label).shortcut_text(command.shortcut());
    if ui.add_enabled(enabled, button).clicked() {
        actions.push(MenuAction::Command(command));
        ui.close();
    }
}

pub(super) fn action_button(
    ui: &mut egui::Ui,
    label: &'static str,
    action: MenuAction,
    actions: &mut Vec<MenuAction>,
) {
    if ui.button(label).clicked() {
        actions.push(action);
        ui.close();
    }
}

pub(super) fn enabled_action_button(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &'static str,
    action: MenuAction,
    actions: &mut Vec<MenuAction>,
) {
    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
        actions.push(action);
        ui.close();
    }
}

pub(super) fn enabled_action_button_with_hint(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &'static str,
    hint: &'static str,
    action: MenuAction,
    actions: &mut Vec<MenuAction>,
) {
    if ui
        .add_enabled(enabled, egui::Button::new(label))
        .on_disabled_hover_text(hint)
        .clicked()
    {
        actions.push(action);
        ui.close();
    }
}
