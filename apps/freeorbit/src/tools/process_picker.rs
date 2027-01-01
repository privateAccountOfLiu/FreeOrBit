use super::source_requests::ProcessAttachRequest;
use crate::ui::i18n::{Language, localized};
use crate::ui::{controls as widgets, theme};
use eframe::egui::{self, FontId, RichText, Vec2};
use freeorbit_windows::ProcessInfo;
const PROCESS_ROW_HEIGHT: f32 = 28.0;

fn process_architecture(process: &ProcessInfo, language: Language) -> &'static str {
    use freeorbit_windows::ProcessArchitecture::*;
    match &process.architecture {
        Some(X86) => "x86",
        Some(X86_64) => "x64",
        Some(Arm32) => "ARM32",
        Some(Arm64) => "ARM64",
        Some(Unknown(_)) | None => localized(language, "Unknown", "未知"),
    }
}
#[derive(Default)]
pub(crate) struct ProcessActions {
    pub(crate) refresh: bool,
    pub(crate) attach: bool,
}
#[derive(Default)]
pub(crate) struct ProcessPicker {
    pub(crate) show_process_picker: bool,
    process_filter: String,
    process_picker_column_widths: Vec<f32>,
    pub(crate) processes: Vec<ProcessInfo>,
    pub(crate) selected_process: Option<usize>,
    process_base_text: String,
}
impl ProcessPicker {
    pub(crate) fn request(&self) -> Result<ProcessAttachRequest, &'static str> {
        let index = self.selected_process.ok_or("Select a process first")?;
        let process = self
            .processes
            .get(index)
            .ok_or("Selected process is no longer available")?;
        let base = if self.process_base_text.trim().is_empty() {
            None
        } else {
            Some(
                super::source_input::parse_offset(&self.process_base_text)
                    .ok_or("Invalid process start VA")?,
            )
        };
        Ok(ProcessAttachRequest {
            pid: process.pid,
            name: process.name.clone(),
            base,
        })
    }
    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        language: Language,
        busy: bool,
        attaching: bool,
    ) -> ProcessActions {
        let mut actions = ProcessActions::default();
        if !self.show_process_picker {
            return actions;
        }
        let mut visible = self.show_process_picker;
        let mut cancel = false;
        widgets::dialog_window(
            context,
            localized(language, "Open Process", "打开进程"),
            &mut visible,
            Vec2::new(840., 456.),
        )
        .id(egui::Id::new("process_picker"))
        .title_bar(false)
        .hscroll(false)
        .vscroll(false)
        .show(context, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(7., 4.);
            cancel = widgets::tool_heading(
                ui,
                widgets::Icon::Analysis,
                localized(language, "Process picker", "进程选择器"),
            );
            let colors = theme::colors(context);
            let narrow = ui.available_width() < 620.;
            let tiny = ui.available_height() < 250.;
            let (rows, filter_changed) = ui
                .horizontal(|ui| {
                    let width = (ui.available_width() - if narrow { 113. } else { 166. }).max(68.);
                    let hint = crate::ui::i18n::text(ui.ctx(), "Filter by name, PID or path");
                    let changed =
                        widgets::search_input(ui, &mut self.process_filter, hint, width).changed();
                    if busy || attaching {
                        ui.add(egui::Spinner::new().size(19.));
                    } else {
                        actions.refresh = widgets::icon_button(
                            ui,
                            widgets::Icon::Refresh,
                            "",
                            crate::ui::i18n::text(ui.ctx(), "Refresh"),
                        )
                        .clicked();
                    }
                    let rows = self.filtered_indices();
                    let summary = if narrow {
                        format!("{}/{}", rows.len(), self.processes.len())
                    } else {
                        format!(
                            "{} / {} {}",
                            rows.len(),
                            self.processes.len(),
                            localized(language, "processes", "个进程")
                        )
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(summary)
                                    .size(12.)
                                    .color(colors.text_secondary),
                            )
                            .truncate(),
                        );
                    });
                    (rows, changed)
                })
                .inner;
            let permission = localized(
                language,
                "Read-only · Requests query and VM_READ rights only",
                "只读会话 · 仅申请查询和读取权限",
            );
            if !tiny {
                ui.label(
                    RichText::new(permission)
                        .size(12.)
                        .color(colors.text_secondary),
                );
            }
            let process_rows_height =
                (ui.available_height() - if narrow { 120. } else { 84. }).max(PROCESS_ROW_HEIGHT);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                actions.attach = self.process_grid(
                    ui,
                    language,
                    &rows,
                    process_rows_height,
                    filter_changed,
                    !attaching && !busy,
                );
            });
            ui.separator();
            let selected = self.selected_process.and_then(|i| self.processes.get(i));
            let summary = selected.map_or_else(
                || localized(language, "Select a process", "请选择进程").to_owned(),
                |p| {
                    format!(
                        "PID {} · {} · {}",
                        p.pid,
                        process_architecture(p, language),
                        p.name
                    )
                },
            );
            if narrow {
                ui.horizontal(|ui| {
                    ui.label(localized(language, "Start VA", "起始地址"));
                    ui.add(
                        widgets::text_input(&mut self.process_base_text)
                            .hint_text(crate::ui::i18n::text(ui.ctx(), "First readable region"))
                            .desired_width(ui.available_width().max(48.)),
                    );
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        selected.is_some() && !attaching && !busy,
                        widgets::primary_action_button(
                            ui,
                            crate::ui::i18n::text(ui.ctx(), "Attach read-only"),
                        ),
                    )
                    .on_hover_text(permission)
                    .on_disabled_hover_text(permission)
                    .clicked()
                {
                    actions.attach = true;
                }
                cancel |= ui
                    .add(widgets::secondary_action_button(
                        ui,
                        localized(language, "Cancel", "取消"),
                    ))
                    .clicked();
                if !narrow {
                    ui.add(
                        widgets::text_input(&mut self.process_base_text)
                            .hint_text(crate::ui::i18n::text(ui.ctx(), "First readable region"))
                            .desired_width(151.),
                    )
                    .on_hover_text(crate::ui::i18n::text(
                        ui.ctx(),
                        "Hex-view addresses are relative to this virtual address",
                    ));
                    ui.label(localized(language, "Start VA", "起始地址"));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&summary).size(12.)).truncate())
                        .on_hover_text(&summary);
                });
            });
        });
        self.show_process_picker = visible && !cancel;
        actions
    }

    fn filtered_indices(&mut self) -> Vec<usize> {
        let filter = self.process_filter.trim().to_ascii_lowercase();
        let rows: Vec<usize> = self
            .processes
            .iter()
            .enumerate()
            .filter(|(_, process)| {
                filter.is_empty()
                    || process.name.to_ascii_lowercase().contains(&filter)
                    || process.pid.to_string().contains(&filter)
                    || process
                        .image_path
                        .as_deref()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&filter)
            })
            .map(|(index, _)| index)
            .collect();
        if self
            .selected_process
            .is_some_and(|selected| !rows.contains(&selected))
        {
            self.selected_process = None;
        }
        rows
    }

    fn process_grid(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        rows: &[usize],
        height: f32,
        filter_changed: bool,
        can_attach: bool,
    ) -> bool {
        let mut attach = false;
        let process_rows_height = height;
        let available_table_width =
            (ui.available_width() - ui.spacing().scroll.allocated_width()).max(1.0);
        if self.process_picker_column_widths.len() != 4 {
            let initial = process_column_widths(ui, &self.processes, rows, available_table_width);
            self.process_picker_column_widths = vec![
                initial.pid,
                initial.name,
                initial.architecture,
                initial.path,
            ];
        }
        let specs = [
            widgets::tree_grid::ColumnSpec {
                title: "PID",
                default_width: 84.0,
                min_width: 56.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: "Process",
                default_width: 220.0,
                min_width: 100.0,
                flex: true,
            },
            widgets::tree_grid::ColumnSpec {
                title: "Architecture",
                default_width: 120.0,
                min_width: 82.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: "Image path",
                default_width: 400.0,
                min_width: 140.0,
                flex: true,
            },
        ];
        let table = widgets::tree_grid::TableLayout::show_header(
            ui,
            &specs,
            &mut self.process_picker_column_widths,
            [
                egui::Align::Max,
                egui::Align::Min,
                egui::Align::Center,
                egui::Align::Min,
            ],
        );

        let colors = theme::colors(ui.ctx());
        if rows.is_empty() {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), process_rows_height),
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.label(localized(
                        language,
                        "No matching processes",
                        "没有匹配的进程",
                    ));
                },
            );
            return false;
        }
        let scroll = egui::ScrollArea::vertical()
            .id_salt("process_picker_rows")
            .min_scrolled_height(process_rows_height)
            .max_height(process_rows_height)
            .auto_shrink([false, false]);
        let scroll = if filter_changed {
            scroll.vertical_scroll_offset(0.)
        } else {
            scroll
        };
        scroll.show_rows(ui, PROCESS_ROW_HEIGHT, rows.len(), |ui, range| {
            let keyboard_page_rows =
                (process_rows_height / PROCESS_ROW_HEIGHT).floor().max(1.0) as usize;
            let range_start = range.start;
            for row in range {
                let index = rows[row];
                let process = &self.processes[index];
                let selected = self.selected_process == Some(index);
                let image_path = process
                    .image_path
                    .as_deref()
                    .unwrap_or(crate::ui::i18n::text(ui.ctx(), "Unavailable"));
                let architecture = process_architecture(process, language);
                let response = widgets::tree_grid::begin_row_with_id(
                    ui,
                    egui::Id::new(("process_picker_row", process.pid)),
                    table.width.max(ui.available_width()),
                    PROCESS_ROW_HEIGHT,
                    selected,
                    row % 2 == 1,
                    colors,
                );
                let row_rect = response.rect;
                ui.painter().hline(
                    row_rect.x_range(),
                    row_rect.bottom(),
                    egui::Stroke::new(0.6, colors.border),
                );
                let primary = if selected { colors.accent } else { colors.text };
                let secondary = if selected {
                    colors.accent
                } else {
                    colors.text_secondary
                };
                table.paint(
                    ui.painter(),
                    row_rect,
                    0,
                    &process.pid.to_string(),
                    FontId::monospace(12.0),
                    secondary,
                );
                table.paint(
                    ui.painter(),
                    row_rect,
                    1,
                    &process.name,
                    FontId::proportional(13.0),
                    primary,
                );
                table.paint(
                    ui.painter(),
                    row_rect,
                    2,
                    architecture,
                    FontId::monospace(12.0),
                    if architecture.starts_with("ARM") {
                        colors.warning
                    } else {
                        secondary
                    },
                );
                table.paint(
                    ui.painter(),
                    row_rect,
                    3,
                    image_path,
                    FontId::monospace(12.0),
                    secondary,
                );
                let response = widgets::selectable_table_row(
                    ui,
                    response,
                    selected,
                    format!(
                        "{} · PID {} · {} · {}",
                        process.name, process.pid, architecture, image_path
                    ),
                )
                .on_hover_text(format!(
                    "{}\nPID {} · {}\n{}\n{}",
                    process.name,
                    process.pid,
                    architecture,
                    image_path,
                    localized(
                        language,
                        "↑/↓ to select · Double-click to attach read-only",
                        "↑/↓ 选择 · 双击只读附加"
                    )
                ));
                if response.has_focus()
                    && let Some(key) = ui.input_mut(|input| {
                        [
                            egui::Key::Home,
                            egui::Key::End,
                            egui::Key::PageUp,
                            egui::Key::PageDown,
                            egui::Key::ArrowUp,
                            egui::Key::ArrowDown,
                        ]
                        .into_iter()
                        .find(|key| input.consume_key(egui::Modifiers::NONE, *key))
                    })
                {
                    let selected_row = self
                        .selected_process
                        .and_then(|selected| rows.iter().position(|index| *index == selected))
                        .unwrap_or(row);
                    let target_row = process_row_keyboard_target(
                        selected_row,
                        rows.len(),
                        keyboard_page_rows,
                        key,
                    );
                    let target_index = rows[target_row];
                    let target_pid = self.processes[target_index].pid;
                    self.selected_process = Some(target_index);
                    ui.memory_mut(|memory| {
                        memory.request_focus(egui::Id::new(("process_picker_row", target_pid)));
                    });
                    let row_stride = PROCESS_ROW_HEIGHT + ui.spacing().item_spacing.y;
                    let content_top = ui.max_rect().top() - range_start as f32 * row_stride;
                    let target_rect = egui::Rect::from_min_size(
                        egui::pos2(
                            ui.max_rect().left(),
                            content_top + target_row as f32 * row_stride,
                        ),
                        egui::vec2(row_rect.width(), PROCESS_ROW_HEIGHT),
                    );
                    ui.scroll_to_rect_animation(
                        target_rect,
                        None,
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if response.clicked() {
                    self.selected_process = Some(index);
                }
                if response.double_clicked() && can_attach {
                    self.selected_process = Some(index);
                    attach = true;
                }
            }
        });
        attach
    }
}

use super::source_layout::padded_text_width;
#[derive(Debug, Clone, Copy, PartialEq)]
struct ProcessColumnWidths {
    pid: f32,
    name: f32,
    architecture: f32,
    path: f32,
}

fn allocate_process_flexible_columns(
    available: f32,
    name_natural: f32,
    path_natural: f32,
) -> (f32, f32) {
    const NAME_MIN: f32 = 200.0;
    const PATH_MIN: f32 = 280.0;
    if name_natural + path_natural <= available {
        return (name_natural, available - name_natural);
    }
    if available <= NAME_MIN + PATH_MIN {
        return (available * 0.4, available * 0.6);
    }
    let extra = available - NAME_MIN - PATH_MIN;
    let name_need = (name_natural - NAME_MIN).max(0.0);
    let path_need = (path_natural - PATH_MIN).max(0.0);
    let total_need = name_need + path_need;
    if total_need <= f32::EPSILON {
        (NAME_MIN + extra * 0.4, PATH_MIN + extra * 0.6)
    } else {
        (
            NAME_MIN + extra * (name_need / total_need),
            PATH_MIN + extra * (path_need / total_need),
        )
    }
}

fn process_column_widths(
    ui: &mut egui::Ui,
    processes: &[ProcessInfo],
    rows: &[usize],
    available_width: f32,
) -> ProcessColumnWidths {
    let font = FontId::default();
    let mut pid = padded_text_width(ui, "PID", &font);
    let mut name = padded_text_width(ui, "Process", &font);
    let mut architecture = padded_text_width(ui, "Architecture", &font);
    let mut path = padded_text_width(ui, "Image path", &font);
    for index in rows {
        let process = &processes[*index];
        pid = pid.max(padded_text_width(ui, &process.pid.to_string(), &font));
        name = name.max(padded_text_width(ui, &process.name, &font));
        architecture = architecture.max(padded_text_width(
            ui,
            process_architecture(process, crate::ui::i18n::language(ui.ctx())),
            &font,
        ));
        path = path.max(padded_text_width(
            ui,
            process.image_path.as_deref().unwrap_or("Unavailable"),
            &font,
        ));
    }
    let pid = pid.clamp(56.0, 96.0);
    let architecture = architecture.clamp(76.0, 140.0);
    let name_natural = name.clamp(160.0, 520.0);
    let path_natural = path.clamp(220.0, 960.0);
    let gaps = widgets::tree_grid::COLUMN_GAP * 3.0;
    let flexible = (available_width - pid - architecture - gaps).max(240.0);
    let (name, path) = allocate_process_flexible_columns(flexible, name_natural, path_natural);
    ProcessColumnWidths {
        pid,
        name,
        architecture,
        path,
    }
}

fn process_row_keyboard_target(
    current: usize,
    total_rows: usize,
    page_rows: usize,
    key: egui::Key,
) -> usize {
    let last = total_rows.saturating_sub(1);
    let current = current.min(last);
    match key {
        egui::Key::Home => 0,
        egui::Key::End => last,
        egui::Key::PageUp => current.saturating_sub(page_rows),
        egui::Key::PageDown => current.saturating_add(page_rows).min(last),
        egui::Key::ArrowUp => current.saturating_sub(1),
        egui::Key::ArrowDown => current.saturating_add(1).min(last),
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attach_request_owns_identity_and_rejects_invalid_input() {
        let mut picker = ProcessPicker::default();
        assert!(picker.request().is_err());
        picker.processes.push(ProcessInfo {
            pid: 42,
            parent_pid: 0,
            name: "target".into(),
            image_path: None,
            architecture: None,
        });
        picker.selected_process = Some(0);
        let request = picker.request().unwrap();
        assert_eq!(request.pid, 42);
        assert_eq!(request.name, "target");
        assert_eq!(request.base, None);
        picker.process_base_text = "0X1000".into();
        assert_eq!(picker.request().unwrap().base, Some(4096));
        picker.process_base_text = "not an address".into();
        assert!(picker.request().is_err());
        picker.processes.clear();
        assert!(picker.request().is_err());
        assert_eq!(request.pid, 42);
    }
    #[test]
    fn process_picker_keyboard_navigation_is_bounded() {
        assert_eq!(process_row_keyboard_target(4, 20, 6, egui::Key::Home), 0);
        assert_eq!(process_row_keyboard_target(4, 20, 6, egui::Key::End), 19);
        assert_eq!(process_row_keyboard_target(4, 20, 6, egui::Key::PageUp), 0);
        assert_eq!(
            process_row_keyboard_target(17, 20, 6, egui::Key::PageDown),
            19
        );
        assert_eq!(process_row_keyboard_target(0, 20, 6, egui::Key::ArrowUp), 0);
        assert_eq!(
            process_row_keyboard_target(19, 20, 6, egui::Key::ArrowDown),
            19
        );
    }

    #[test]
    fn process_picker_columns_adapt_to_long_names_and_paths() {
        let processes = vec![ProcessInfo {
            pid: 4_209,
            parent_pid: 1_024,
            name: "process-with-an-intentionally-long-name-for-width-regression.exe".to_owned(),
            image_path: Some(
                r"C:\Users\Example\AppData\Local\Programs\A-Very-Long-Directory-Name-That-Must-Never-Resize-The-Dialog\Another-Long-Directory\process-with-an-intentionally-long-name-for-width-regression.exe"
                    .to_owned(),
            ),
            architecture: None,
        }];
        let rows = [0];
        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            let columns = process_column_widths(ui, &processes, &rows, 828.0);
            let total = columns.pid
                + columns.name
                + columns.architecture
                + columns.path
                + widgets::tree_grid::COLUMN_GAP * 3.0;
            assert!(total <= 828.1, "columns used {total} of 828 pixels");
            assert!(
                columns.path > columns.name,
                "long image paths should receive more flexible space than names: {columns:?}"
            );
            let cell = widgets::table_cell(
                ui,
                &processes[0].name,
                Vec2::new(columns.name, PROCESS_ROW_HEIGHT - 4.0),
                egui::Align::Min,
            );
            assert_eq!(cell.rect.height(), PROCESS_ROW_HEIGHT - 4.0);
            assert!(
                cell.rect.width() <= columns.name + 0.1,
                "long process names must be clipped inside their column"
            );
        });
        output.drop_without_applying_deltas();
    }
}
