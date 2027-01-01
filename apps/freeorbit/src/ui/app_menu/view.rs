use super::{
    MenuAction, MenuCapabilities, MenuPreferences,
    helpers::{action_button, enabled_action_button, section_label},
};
use crate::{
    persistence::{ByteOrderPreference, RowWidthPolicy, WorkspaceLayout},
    ui::{
        controls as widgets,
        dock::DockTab,
        i18n::{Language, Text as UiText, localized, tr},
        theme::{ThemePreference, UiDensity},
    },
};
use eframe::egui;

pub(super) fn view_menu(
    ui: &mut egui::Ui,
    language: Language,
    capabilities: &MenuCapabilities,
    preferences: MenuPreferences,
    actions: &mut Vec<MenuAction>,
) {
    ui.menu_button(tr(language, UiText::View), |ui| {
        action_button(
            ui,
            localized(
                language,
                "Command Palette…        Ctrl+Shift+P",
                "命令面板…        Ctrl+Shift+P",
            ),
            MenuAction::OpenCommandPalette,
            actions,
        );
        ui.separator();
        ui.menu_button(localized(language, "Appearance", "外观"), |ui| {
            section_label(ui, tr(language, UiText::Theme));
            for (preference, label) in [
                (ThemePreference::System, tr(language, UiText::System)),
                (ThemePreference::Light, tr(language, UiText::Light)),
                (ThemePreference::Dark, tr(language, UiText::Dark)),
                (
                    ThemePreference::HighContrast,
                    tr(language, UiText::HighContrast),
                ),
            ] {
                if ui
                    .selectable_label(preferences.theme == preference, label)
                    .clicked()
                {
                    actions.push(MenuAction::SetTheme(preference));
                }
            }
            ui.separator();
            section_label(ui, tr(language, UiText::ScaleDensity));
            let mut scale = preferences.scale_percent;
            if ui
                .add(
                    egui::Slider::new(&mut scale, 80..=200)
                        .suffix("%")
                        .step_by(1.0)
                        .text(tr(language, UiText::UiScale)),
                )
                .changed()
            {
                actions.push(MenuAction::SetScale(scale));
            }
            ui.label(localized(
                language,
                "Release to apply scale",
                "松开鼠标后应用缩放",
            ));
            ui.horizontal(|ui| {
                for percent in [100, 125, 150, 200] {
                    if ui
                        .selectable_label(
                            preferences.scale_percent == percent,
                            format!("{percent}%"),
                        )
                        .clicked()
                    {
                        actions.push(MenuAction::SetScale(percent));
                    }
                }
            });
            for (density, label) in [
                (UiDensity::Compact, tr(language, UiText::Compact)),
                (UiDensity::Comfortable, tr(language, UiText::Comfortable)),
                (UiDensity::Spacious, tr(language, UiText::Spacious)),
            ] {
                if ui
                    .selectable_label(preferences.density == density, label)
                    .clicked()
                {
                    actions.push(MenuAction::SetDensity(density));
                }
            }
        });
        ui.menu_button(localized(language, "Editor", "编辑器"), |ui| {
            section_label(ui, tr(language, UiText::EditorDefaults));
            for (policy, label) in [
                (
                    RowWidthPolicy::Adaptive,
                    tr(language, UiText::AdaptiveRowWidth),
                ),
                (
                    RowWidthPolicy::Bytes8,
                    crate::ui::i18n::text(ui.ctx(), "8 bytes per row"),
                ),
                (
                    RowWidthPolicy::Bytes16,
                    crate::ui::i18n::text(ui.ctx(), "16 bytes per row"),
                ),
                (
                    RowWidthPolicy::Bytes32,
                    crate::ui::i18n::text(ui.ctx(), "32 bytes per row"),
                ),
            ] {
                if ui
                    .selectable_label(preferences.row_width == policy, label)
                    .clicked()
                {
                    actions.push(MenuAction::SetRowWidth(policy));
                }
            }
            for (order, label) in [
                (
                    ByteOrderPreference::Little,
                    tr(language, UiText::LittleEndian),
                ),
                (ByteOrderPreference::Big, tr(language, UiText::BigEndian)),
            ] {
                if ui
                    .selectable_label(preferences.byte_order == order, label)
                    .clicked()
                {
                    actions.push(MenuAction::SetByteOrder(order));
                }
            }
        });
        ui.menu_button(localized(language, "Layout", "布局"), |ui| {
            section_label(ui, crate::ui::i18n::text(ui.ctx(), "LAYOUT PRESETS"));
            for (layout, label) in [
                (WorkspaceLayout::Binary, "Binary workspace"),
                (WorkspaceLayout::Memory, "Memory workspace"),
                (WorkspaceLayout::Compare, "Compare workspace"),
            ] {
                if ui
                    .selectable_label(
                        preferences.workspace == layout,
                        crate::ui::i18n::translate(language, label),
                    )
                    .clicked()
                {
                    actions.push(MenuAction::SetWorkspace(layout));
                    ui.close();
                }
            }
        });
        ui.menu_button(localized(language, "Panels", "面板"), |ui| {
            for tab in DockTab::ALL {
                let mut visible = capabilities.visible_panels.contains(tab);
                if widgets::checkbox(ui, &mut visible, tab.title(language)).changed() {
                    actions.push(MenuAction::SetPanel(*tab, visible));
                }
            }
            action_button(
                ui,
                tr(language, UiText::RestorePanels),
                MenuAction::RestorePanels,
                actions,
            );
            enabled_action_button(
                ui,
                capabilities.is_process,
                tr(language, UiText::MemoryMap),
                MenuAction::ShowMemoryMap,
                actions,
            );
        });
        ui.menu_button(localized(language, "Language", "语言"), |ui| {
            section_label(ui, tr(language, UiText::Language));
            for (candidate, label) in [
                (Language::English, tr(language, UiText::English)),
                (
                    Language::SimplifiedChinese,
                    tr(language, UiText::SimplifiedChinese),
                ),
            ] {
                if ui
                    .selectable_label(preferences.language == candidate, label)
                    .clicked()
                {
                    actions.push(MenuAction::SetLanguage(candidate));
                }
            }
        });
    });
}
