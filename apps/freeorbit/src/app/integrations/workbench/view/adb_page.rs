use crate::app::integrations::workbench::{
    AndroidWorkbenchPage, IntegrationWorkbench, WorkbenchAction, WorkbenchActions,
};
use crate::ui::{controls as widgets, i18n::Language, theme};
use eframe::egui::{self, FontId, RichText, Sense};

impl IntegrationWorkbench {
    pub(super) fn adb_page(
        &mut self,
        ui: &mut egui::Ui,
        context: &egui::Context,
        language: Language,
        actions: &mut WorkbenchActions,
    ) {
        if self.page == AndroidWorkbenchPage::Adb {
            if self.adb_selected_device.is_none() {
                widgets::info_banner(
                    ui,
                    crate::ui::i18n::text(ui.ctx(), "No active device"),
                    crate::ui::i18n::text(
                        ui.ctx(),
                        "Select a connected device on the Device page before running ADB tools.",
                    ),
                );
                ui.add_space(8.0);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.adb_selected_device.is_some() && self.adb_job.is_none(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Packages")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::RefreshPackages);
                }
                if ui
                    .add_enabled(
                        self.adb_selected_device.is_some() && self.adb_job.is_none(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Processes")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::RefreshProcesses);
                }
                if ui
                    .add_enabled(
                        self.adb_selected_device.is_some() && self.adb_job.is_none(),
                        widgets::button(crate::ui::i18n::text(ui.ctx(), "Logcat (500)")),
                    )
                    .clicked()
                {
                    actions.request(WorkbenchAction::CaptureLog);
                }
            });
            ui.horizontal(|ui| {
                ui.label(crate::ui::i18n::text(ui.ctx(), "Filter"));
                let summary = if language == Language::SimplifiedChinese {
                    format!(
                        "{} 个软件包 · {} 个进程",
                        self.adb_packages.len(),
                        self.adb_processes.len()
                    )
                } else {
                    format!(
                        "{} packages · {} processes",
                        self.adb_packages.len(),
                        self.adb_processes.len()
                    )
                };
                ui.add(
                    widgets::text_input(&mut self.adb_filter)
                        .desired_width(260.0)
                        .hint_text(crate::ui::i18n::text(ui.ctx(), "Filter packages/processes")),
                );
                ui.label(
                    RichText::new(summary)
                        .small()
                        .color(theme::colors(context).text_secondary),
                );
            });
            let filter = self.adb_filter.trim().to_ascii_lowercase();
            let filtered_packages = self
                .adb_packages
                .iter()
                .filter(|package| {
                    filter.is_empty() || package.to_ascii_lowercase().contains(&filter)
                })
                .cloned()
                .collect::<Vec<_>>();
            let filtered_processes = self
                .adb_processes
                .iter()
                .filter(|process| {
                    filter.is_empty()
                        || process.name.to_ascii_lowercase().contains(&filter)
                        || process.pid.to_string().contains(&filter)
                })
                .map(|process| (process.pid, process.name.clone()))
                .collect::<Vec<_>>();
            ui.columns(2, |columns| {
                let package_size = egui::vec2(columns[0].available_width(), 220.0);
                let (package_rect, _) =
                    columns[0].allocate_exact_size(package_size, Sense::hover());
                widgets::fixed_card(&mut columns[0], package_rect, "adb_packages", |ui| {
                    widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "PACKAGES"));
                    let specs = [widgets::tree_grid::ColumnSpec {
                        title: "Package",
                        default_width: 260.0,
                        min_width: 100.0,
                        flex: true,
                    }];
                    widgets::tree_grid::ensure_widths(&specs, &mut self.adb_package_column_widths);
                    let widths = widgets::tree_grid::resolve_widths(
                        &specs,
                        &self.adb_package_column_widths,
                        ui.available_width(),
                    );
                    widgets::tree_grid::header(
                        ui,
                        &specs,
                        &mut self.adb_package_column_widths,
                        &widths,
                        None,
                    );
                    let colors = theme::colors(ui.ctx());
                    egui::ScrollArea::vertical()
                        .id_salt("adb_package_rows")
                        .auto_shrink([false, false])
                        .show_rows(
                            ui,
                            widgets::tree_grid::ROW_HEIGHT,
                            filtered_packages.len(),
                            |ui, range| {
                                for index in range {
                                    let package = &filtered_packages[index];
                                    let response = widgets::tree_grid::begin_row(
                                        ui,
                                        ui.available_width(),
                                        widgets::tree_grid::ROW_HEIGHT,
                                        false,
                                        index % 2 == 1,
                                        colors,
                                    );
                                    let row = response.rect;
                                    response.on_hover_text(package);
                                    widgets::tree_grid::paint_cell(
                                        ui.painter(),
                                        row,
                                        row.left(),
                                        widths[0],
                                        package,
                                        FontId::monospace(11.0),
                                        colors.text,
                                    );
                                }
                            },
                        );
                });
                let process_size = egui::vec2(columns[1].available_width(), 220.0);
                let (process_rect, _) =
                    columns[1].allocate_exact_size(process_size, Sense::hover());
                widgets::fixed_card(&mut columns[1], process_rect, "adb_processes", |ui| {
                    widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "PROCESSES"));
                    let specs = [
                        widgets::tree_grid::ColumnSpec {
                            title: "PID",
                            default_width: 72.0,
                            min_width: 52.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Name",
                            default_width: 180.0,
                            min_width: 90.0,
                            flex: true,
                        },
                    ];
                    let table = widgets::tree_grid::TableLayout::show_header(
                        ui,
                        &specs,
                        &mut self.adb_process_column_widths,
                        [egui::Align::Max, egui::Align::Min],
                    );

                    let colors = theme::colors(ui.ctx());
                    egui::ScrollArea::vertical()
                        .id_salt("adb_process_rows")
                        .auto_shrink([false, false])
                        .show_rows(
                            ui,
                            widgets::tree_grid::ROW_HEIGHT,
                            filtered_processes.len(),
                            |ui, range| {
                                for index in range {
                                    let (pid, name) = &filtered_processes[index];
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
                });
            });
            ui.add_space(8.0);
            ui.columns(2, |columns| {
                widgets::card(&mut columns[0], |ui| {
                widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "SAFE SHELL"));
                ui.horizontal_wrapped(|ui| {
                    let can_run = self.adb_selected_device.is_some() && self.adb_job.is_none();
                    let response = ui.add(
                        widgets::text_input(&mut self.adb_shell_argv)
                            .desired_width(320.0)
                            .hint_text("getprop ro.build.version.release"),
                    );
                    if ui
                        .add_enabled(can_run, widgets::button(crate::ui::i18n::text(ui.ctx(), "Run")))
                        .clicked()
                        || can_run
                            && response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        actions.request(WorkbenchAction::RunShell);
                    }
                });
                ui.label(
                    RichText::new(
                        crate::ui::i18n::text(ui.ctx(), "Arguments are split on whitespace and passed directly after `adb shell --`; quoting, pipes, redirection and shell operators are intentionally unsupported."),
                    )
                    .small()
                    .color(theme::colors(context).text_secondary),
                );
                });
                widgets::card(&mut columns[1], |ui| {
                    widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "PULL AND OPEN"));
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            widgets::text_input(&mut self.adb_remote_path)
                                .desired_width(320.0)
                                .hint_text("/sdcard/Download/sample.bin"),
                        );
                        if ui
                            .add_enabled(
                                self.adb_selected_device.is_some() && self.adb_job.is_none(),
                                widgets::button(crate::ui::i18n::text(ui.ctx(), "Pull…")),
                            )
                            .clicked()
                        {
                            actions.request(WorkbenchAction::Pull);
                        }
                    });
                    ui.label(
                        RichText::new(crate::ui::i18n::text(ui.ctx(), "Choose a local destination, then open the pulled file in a new tab."))
                            .small()
                            .color(theme::colors(context).text_secondary),
                    );
                });
                });
            ui.add_space(8.0);
            widgets::card(ui, |ui| {
                widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "OUTPUT"));
                ui.add(
                    widgets::text_area(&mut self.adb_output)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(ui.available_width())
                        .desired_rows(5)
                        .interactive(false),
                );
            });
        }
    }
}
