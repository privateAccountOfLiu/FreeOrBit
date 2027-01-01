use super::{MenuAction, MenuCapabilities, helpers::command_button};
use crate::{
    command_registry::AppCommand,
    ui::i18n::{Language, Text as UiText, localized, tr},
};
use eframe::egui;

pub(super) fn help_menu(
    ui: &mut egui::Ui,
    language: Language,
    capabilities: &MenuCapabilities,
    actions: &mut Vec<MenuAction>,
) {
    ui.menu_button(tr(language, UiText::Help), |ui| {
        command_button(
            ui,
            crate::ui::i18n::text(ui.ctx(), "About FreeOrBit…"),
            AppCommand::About,
            actions,
        );
        ui.separator();
        ui.label(if capabilities.is_administrator {
            localized(
                language,
                "Security context: Administrator",
                "安全上下文：管理员",
            )
        } else {
            localized(
                language,
                "Security context: Standard user",
                "安全上下文：标准用户",
            )
        });
        if capabilities.debug_privilege_enabled {
            ui.label(crate::ui::i18n::text(
                ui.ctx(),
                "SeDebugPrivilege: Enabled for this run",
            ));
        }
    });
}
