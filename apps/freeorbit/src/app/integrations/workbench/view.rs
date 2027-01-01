use super::{AndroidWorkbenchPage, IntegrationWorkbench, WorkbenchActions};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText, Vec2};

mod adb_page;
mod device_page;
mod frida_page;
mod frida_tools;

impl IntegrationWorkbench {
    pub(in crate::app::integrations) fn show_window(
        &mut self,
        context: &egui::Context,
        language: Language,
    ) -> Option<WorkbenchActions> {
        if !self.visible {
            return None;
        }
        let mut visible = self.visible;
        let mut actions = WorkbenchActions::default();
        widgets::dialog_window(context, localized(
            language,
            "Android workbench",
            "Android / ADB 工作台",
        ), &mut visible, Vec2::new(760.0, 660.0))
            .show(context, |ui| {
                widgets::panel_scroll(ui, "android_workbench_content", |ui| {
                widgets::dialog_header(
                    ui,
                    localized(language, "Android workbench", "Android 工作台"),
                    localized(
                        language,
                        "Connected devices, ADB inspection, and optional Frida instrumentation in one focused workspace.",
                        "在统一工作区中管理设备、ADB 检查和可选的 Frida 插桩。",
                    ),
                );
                ui.horizontal(|ui| {
                    widgets::segmented(
                        ui,
                        &mut self.page,
                        &[
                            (AndroidWorkbenchPage::Device, localized(language, "Device", "设备")),
                            (AndroidWorkbenchPage::Adb, localized(language, "ADB tools", "ADB 工具")),
                            (AndroidWorkbenchPage::Frida, "Frida"),
                        ],
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let status = self
                            .adb_selected_device
                            .and_then(|index| self.adb_devices.get(index))
                            .map_or(localized(language, "No active device", "尚未选择设备"), |device| device.serial.as_str());
                        ui.label(
                            RichText::new(status)
                                .small()
                                .color(theme::colors(context).text_secondary),
                        );
                    });
                });
                ui.separator();
                self.device_page(ui, context, language, &mut actions);
                self.frida_server_page(ui, context, language, &mut actions);
                self.adb_page(ui, context, language, &mut actions);
                self.frida_tools_page(ui, context, language, &mut actions);
                });
            });
        self.visible = visible;
        Some(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_workbench_page_renders_without_the_application_shell() {
        for language in [Language::English, Language::SimplifiedChinese] {
            for page in [
                AndroidWorkbenchPage::Device,
                AndroidWorkbenchPage::Adb,
                AndroidWorkbenchPage::Frida,
            ] {
                let context = egui::Context::default();
                let mut workbench = IntegrationWorkbench {
                    visible: true,
                    page,
                    ..Default::default()
                };
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1024.0, 768.0),
                        )),
                        ..Default::default()
                    },
                    |_ui| {
                        let actions = workbench.show_window(&context, language);
                        assert!(actions.is_some());
                        assert!(actions.is_some_and(|actions| actions.operation.is_none()));
                    },
                );
                output.drop_without_applying_deltas();
            }
        }
    }
}
