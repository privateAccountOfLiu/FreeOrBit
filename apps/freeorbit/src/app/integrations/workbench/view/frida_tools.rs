use crate::app::integrations::workbench::{
    AndroidWorkbenchPage, FridaLaunchMode, IntegrationWorkbench, JobBackend, WorkbenchAction,
    WorkbenchActions,
};
use crate::ui::{controls as widgets, i18n::Language, theme};
use eframe::egui::{self, FontId, RichText};

impl IntegrationWorkbench {
    pub(super) fn frida_tools_page(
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
                    crate::ui::i18n::text(ui.ctx(), "MEMORY AND BUILT-IN AGENTS"),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(crate::ui::i18n::text(ui.ctx(), "Dump VA"));
                    ui.add(
                        widgets::text_input(&mut self.frida_dump_address)
                            .desired_width(120.0)
                            .hint_text("0x7FF…"),
                    );
                    ui.label(crate::ui::i18n::text(ui.ctx(), "Bytes"));
                    ui.add(widgets::text_input(&mut self.frida_dump_size).desired_width(80.0));
                    if ui
                        .add_enabled(
                            self.frida_job.is_none()
                                && self.frida_launch_mode == FridaLaunchMode::Attach
                                && !self.frida_target.trim().is_empty(),
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Dump to tab")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::DumpFridaMemory);
                    }
                    ui.label(crate::ui::i18n::text(ui.ctx(), "Absolute VA · max 1 MiB"));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(crate::ui::i18n::text(ui.ctx(), "Module"));
                    ui.add(
                        widgets::text_input(&mut self.frida_dump_module)
                            .desired_width(180.0)
                            .hint_text("libil2cpp.so"),
                    );
                    ui.label(crate::ui::i18n::text(ui.ctx(), "RVA"));
                    ui.add(widgets::text_input(&mut self.frida_dump_rva).desired_width(110.0));
                    let available = self.frida_job.is_none()
                        && self.frida_launch_mode == FridaLaunchMode::Attach
                        && !self.frida_target.trim().is_empty();
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Dump RVA to tab")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::DumpFridaModuleMemory);
                    }
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Modules JSON")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::RunModuleAgent);
                    }
                    if ui
                        .add_enabled(
                            available,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "IL2CPP summary")),
                        )
                        .clicked()
                    {
                        actions.request(WorkbenchAction::RunIl2CppAgent);
                    }
                });
                ui.label(
                    RichText::new(crate::ui::i18n::text(ui.ctx(), "Built-in agents are one-shot, bounded and cleaned up after Attach; output is strict marker JSON, not a persistent RPC session."))
                        .small()
                        .color(theme::colors(context).text_secondary),
                );
            });
        }
        if self.page == AndroidWorkbenchPage::Frida {
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Target mode"));
                widgets::segmented(
                    ui,
                    &mut self.frida_launch_mode,
                    &[
                        (
                            FridaLaunchMode::Attach,
                            crate::ui::i18n::text(ui.ctx(), "Attach"),
                        ),
                        (
                            FridaLaunchMode::Spawn,
                            crate::ui::i18n::text(ui.ctx(), "Spawn"),
                        ),
                    ],
                );
            });
            if self.frida_launch_mode == FridaLaunchMode::Spawn {
                ui.add(
                    widgets::text_area(&mut self.frida_spawn_arguments)
                        .desired_width(ui.available_width())
                        .desired_rows(3)
                        .hint_text(crate::ui::i18n::text(
                            ui.ctx(),
                            "Spawn arguments: one argv item per line (max 32 / 8 KiB)",
                        )),
                );
                ui.label(
                        RichText::new(
                            crate::ui::i18n::text(ui.ctx(), "Spawn mode always uses --kill-on-exit so a failed or timed-out probe does not leave an orphan target."),
                        )
                        .small()
                        .color(theme::colors(context).text_secondary),
                    );
            }
            ui.separator();
            ui.label(
                RichText::new(crate::ui::i18n::text(ui.ctx(), "FRIDA SIDECAR"))
                    .small()
                    .strong(),
            );
            ui.label(
                    RichText::new(
                        crate::ui::i18n::text(ui.ctx(), "Optional and isolated: CLI failures do not affect ADB or the editor. Uses the selected ADB serial when present."),
                    )
                    .small()
                    .color(theme::colors(context).text_secondary),
                );
            ui.horizontal(|ui| {
                if ui
                    .add(
                        widgets::text_input(&mut self.frida_executable)
                            .desired_width(340.0)
                            .hint_text(crate::ui::i18n::text(
                                ui.ctx(),
                                "frida or absolute frida.exe path",
                            )),
                    )
                    .changed()
                {
                    actions.settings_changed = true;
                }
                let available = self.frida_job.is_none();
                if ui
                    .add_enabled(
                        available,
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Probe version")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::ProbeFrida);
                }
                if ui
                    .add_enabled(
                        available,
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "List processes")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::ListFridaProcesses);
                }
                if self.frida_job.is_some() {
                    ui.spinner();
                    if ui
                        .add(widgets::compact_button(crate::ui::i18n::text(
                            ui.ctx(),
                            "Cancel",
                        )))
                        .clicked()
                    {
                        actions.cancel = Some(JobBackend::Frida);
                    }
                }
            });
            if let Some(version) = &self.frida_version {
                if language == Language::SimplifiedChinese {
                    ui.label(format!(
                        "Frida {version} · {} 个进程",
                        self.frida_processes.len()
                    ));
                } else {
                    ui.label(format!(
                        "Frida {version} · {} process(es)",
                        self.frida_processes.len()
                    ));
                }
            }
            if !self.frida_processes.is_empty() {
                let processes = self
                    .frida_processes
                    .iter()
                    .map(|process| (process.pid, process.name.clone()))
                    .collect::<Vec<_>>();
                let specs = [
                    widgets::tree_grid::ColumnSpec {
                        title: "PID",
                        default_width: 76.0,
                        min_width: 54.0,
                        flex: false,
                    },
                    widgets::tree_grid::ColumnSpec {
                        title: "Process",
                        default_width: 360.0,
                        min_width: 120.0,
                        flex: true,
                    },
                ];
                let table = widgets::tree_grid::TableLayout::show_header(
                    ui,
                    &specs,
                    &mut self.frida_process_column_widths,
                    [egui::Align::Max, egui::Align::Min],
                );

                let colors = theme::colors(ui.ctx());
                egui::ScrollArea::vertical()
                    .id_salt("frida_processes")
                    .max_height(150.0)
                    .auto_shrink([false, false])
                    .show_rows(
                        ui,
                        widgets::tree_grid::ROW_HEIGHT,
                        processes.len(),
                        |ui, range| {
                            for index in range {
                                let (pid, name) = &processes[index];
                                let response = widgets::tree_grid::begin_row(
                                    ui,
                                    table.width.max(ui.available_width()),
                                    widgets::tree_grid::ROW_HEIGHT,
                                    false,
                                    index % 2 == 1,
                                    colors,
                                );
                                let row = response.rect;
                                response.on_hover_text(name);
                                table.paint(
                                    ui.painter(),
                                    row,
                                    0,
                                    &pid.to_string(),
                                    FontId::monospace(11.0),
                                    colors.text_secondary,
                                );
                                table.paint(
                                    ui.painter(),
                                    row,
                                    1,
                                    name,
                                    FontId::proportional(11.0),
                                    colors.text,
                                );
                            }
                        },
                    );
            }
            ui.horizontal(|ui| {
                ui.add(
                    widgets::text_input(&mut self.frida_target)
                        .desired_width(240.0)
                        .hint_text(crate::ui::i18n::text(
                            ui.ctx(),
                            "PID or application identifier",
                        )),
                );
                if ui
                    .add(widgets::button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Choose GumJS / IL2CPP .js…",
                    )))
                    .clicked()
                {
                    actions.request(WorkbenchAction::ChooseFridaScript);
                }
                if ui
                    .add_enabled(
                        !self.frida_output.is_empty(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Export output…")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::ExportFridaOutput);
                }
                if let Some(path) = &self.frida_script_path {
                    ui.label(
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("script.js"),
                    )
                    .on_hover_text(path.display().to_string());
                }
                if ui
                    .add_enabled(
                        self.frida_job.is_none()
                            && self.frida_script_path.is_some()
                            && !self.frida_target.trim().is_empty(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Run once")),
                    )
                    .on_hover_text(crate::ui::i18n::text(
                        ui.ctx(),
                        "Quiet execution, 15-second inner timeout, bounded output",
                    ))
                    .clicked()
                {
                    actions.request(WorkbenchAction::RunFridaScript);
                }
            });
            ui.add(
                widgets::text_area(&mut self.frida_output)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(ui.available_width())
                    .desired_rows(5)
                    .interactive(false),
            );
        }
    }
}
