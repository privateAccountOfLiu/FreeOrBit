use crate::app::integrations::workbench::{
    AndroidWorkbenchPage, IntegrationWorkbench, JobBackend, WorkbenchAction, WorkbenchActions,
};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};
use eframe::egui;

impl IntegrationWorkbench {
    pub(super) fn device_page(
        &mut self,
        ui: &mut egui::Ui,
        _context: &egui::Context,
        language: Language,
        actions: &mut WorkbenchActions,
    ) {
        if self.page == AndroidWorkbenchPage::Device {
            ui.horizontal(|ui| {
                ui.label(crate::ui::i18n::text(ui.ctx(), "ADB executable"));
                ui.add(
                    widgets::text_input(&mut self.adb_executable)
                        .desired_width(340.0)
                        .hint_text(crate::ui::i18n::text(
                            ui.ctx(),
                            "adb or absolute platform-tools path",
                        )),
                );
                if ui
                    .add_enabled(
                        self.adb_job.is_none(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Refresh devices")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::RefreshDevices);
                }
                if self.adb_job.is_some() {
                    ui.spinner();
                    if ui
                        .add(widgets::compact_button(crate::ui::i18n::text(
                            ui.ctx(),
                            "Cancel",
                        )))
                        .clicked()
                    {
                        actions.cancel = Some(JobBackend::Adb);
                    }
                }
            });
            ui.add_space(8.0);
            widgets::card(ui, |ui| {
                widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "DEVICE"));
                let selected_text = self
                    .adb_selected_device
                    .and_then(|index| self.adb_devices.get(index))
                    .map_or(
                        crate::ui::i18n::text(ui.ctx(), "No device selected").to_owned(),
                        |device| {
                            format!(
                                "{} · {} · {}",
                                device.serial,
                                device.state,
                                device
                                    .model
                                    .as_deref()
                                    .unwrap_or(crate::ui::i18n::text(ui.ctx(), "unknown model")),
                            )
                        },
                    );
                let labels = self
                    .adb_devices
                    .iter()
                    .map(|device| {
                        format!(
                            "{} · {} · {}",
                            device.serial,
                            device.state,
                            device
                                .model
                                .as_deref()
                                .unwrap_or(crate::ui::i18n::text(ui.ctx(), "unknown"))
                        )
                    })
                    .collect::<Vec<_>>();
                let items = labels
                    .iter()
                    .enumerate()
                    .map(|(index, label)| (Some(index), label.as_str()))
                    .collect::<Vec<_>>();
                let width = ui.available_width().clamp(1.0, 420.0);
                widgets::combo(
                    ui,
                    "adb_device",
                    crate::ui::i18n::text(ui.ctx(), "Android device"),
                    &mut self.adb_selected_device,
                    &selected_text,
                    &items,
                    width,
                );
            });
            if self.adb_devices.is_empty() {
                ui.add_space(8.0);
                widgets::info_banner(
                    ui,
                    localized(language, "Connect an Android device", "连接 Android 设备"),
                    localized(
                        language,
                        "Enable USB debugging, authorize this computer, then refresh. The selected device is shared by ADB and Frida.",
                        "启用 USB 调试并授权此电脑，然后刷新。ADB 与 Frida 会共享当前所选设备。",
                    ),
                );
            }
        }
        ui.add_space(8.0);
    }
}
