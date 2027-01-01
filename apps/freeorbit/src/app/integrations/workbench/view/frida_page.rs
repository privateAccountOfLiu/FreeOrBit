use crate::app::integrations::workbench::{
    AndroidWorkbenchPage, FRIDA_SERVER_REMOTE, IntegrationWorkbench, WorkbenchAction,
    WorkbenchActions,
};
use crate::ui::{controls as widgets, i18n::Language, theme};
use eframe::egui::{self, RichText};

impl IntegrationWorkbench {
    pub(super) fn frida_server_page(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        language: Language,
        actions: &mut WorkbenchActions,
    ) {
        if self.page == AndroidWorkbenchPage::Frida {
            widgets::card(ui, |ui| {
                widgets::section_header(
                    ui,
                    crate::ui::i18n::text(ui.ctx(), "FRIDA SERVER LIFECYCLE"),
                );
                ui.label(
                    RichText::new(crate::ui::i18n::text(
                        ui.ctx(),
                        "Authorized devices only · local binary · fixed FreeOrBit remote path",
                    ))
                    .small()
                    .color(theme::colors(context).text_secondary),
                );
                ui.monospace(FRIDA_SERVER_REMOTE);
                if let Some(abi) = &self.frida_device_abi {
                    let identity = self
                        .frida_device_identity
                        .as_deref()
                        .unwrap_or(crate::ui::i18n::text(ui.ctx(), "unknown"));
                    let remote = self.frida_server_remote_version.as_deref().unwrap_or(
                        crate::ui::i18n::text(ui.ctx(), "not installed / unavailable"),
                    );
                    if language == Language::SimplifiedChinese {
                        ui.label(format!("探测：ABI {abi} · 标识 {identity} · 远端 {remote}"));
                    } else {
                        ui.label(format!(
                            "Probe: ABI {abi} · identity {identity} · remote {remote}"
                        ));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(widgets::button(crate::ui::i18n::text(
                            ui.ctx(),
                            "Choose local server…",
                        )))
                        .clicked()
                    {
                        actions.request(WorkbenchAction::ChooseFridaServer);
                    }
                    if let Some(path) = &self.frida_server_path {
                        ui.label(
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("frida-server"),
                        )
                        .on_hover_text(path.display().to_string());
                    }
                    let available = self.adb_selected_device.is_some() && self.adb_job.is_none();
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Probe")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::ProbeFridaServer);
                    }
                    if ui
                        .add_enabled(
                            available && self.frida_server_path.is_some(),
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Push + chmod")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::InstallFridaServer);
                    }
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Start")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::StartFridaServer);
                    }
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Stop + cleanup")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::CleanupFridaServer);
                    }
                });
                widgets::checkbox(
                    ui,
                    &mut self.frida_server_authorized,
                    "I am authorized to instrument this device and accept root/process risk.",
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(crate::ui::i18n::text(ui.ctx(), "Type FRIDA SERVER"));
                    ui.add(
                        widgets::text_input(&mut self.frida_server_confirmation)
                            .desired_width(180.0),
                    );
                });
                ui.label(
                        RichText::new(crate::ui::i18n::text(ui.ctx(), "No automatic download is performed: verify the official source, version and architecture before selecting the binary."))
                            .small()
                            .color(theme::colors(context).text_secondary),
                    );
            });
        }
        ui.add_space(8.0);
    }
}
