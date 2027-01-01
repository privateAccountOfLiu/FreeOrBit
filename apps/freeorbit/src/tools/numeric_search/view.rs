use super::*;
use crate::ui::{controls as widgets, theme};
use eframe::egui::{self, RichText, Sense, Vec2};

impl NumericSearchTool {
    pub(crate) fn show(&mut self, context: &egui::Context) -> Option<NumericSearchAction> {
        let mut action = None;
        if !self.show {
            return action;
        }
        if self.status == NumericSearchStatus::Scanning {
            context.request_repaint();
        }

        let mut visible = self.show;
        widgets::dialog_window(
            context,
            crate::ui::i18n::text(context, "Numeric search"),
            &mut visible,
            egui::vec2(820.0, 560.0),
        )
        .id(egui::Id::new("numeric_search_window"))
        .title_bar(false)
        .hscroll(false)
        .vscroll(false)
        .show(context, |ui| {
            ui.spacing_mut().item_spacing.y = 5.;
            if widgets::tool_heading(
                ui,
                widgets::Icon::Numeric,
                crate::ui::i18n::text(context, "Numeric search"),
            ) {
                action = Some(NumericSearchAction::Close);
                return;
            }
            let short = ui.available_height() < 275.;
            let mut parameters = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8., 4.);
                ui.columns(3, |cols| {
                    let width = cols[0].available_width();
                    parameter_label(&mut cols[0], "Type");
                    self.type_control(&mut cols[0], "numeric_search_type", width);
                    parameter_label(&mut cols[1], "Byte order");
                    self.byte_order_control(&mut cols[1], "numeric_search_order", width);
                    parameter_label(&mut cols[2], "Scope");
                    self.scope_control(&mut cols[2], "numeric_search_scope", width);
                });
                ui.columns(3, |cols| {
                    let top = cols[0].cursor().top();
                    parameter_label(&mut cols[0], "Minimum");
                    parameter_label(&mut cols[1], "Maximum");
                    let indent = cols[0].cursor().top() - top;
                    bound_control(&mut cols[0], &mut self.minimum);
                    bound_control(&mut cols[1], &mut self.maximum);
                    cols[2].add_space(indent);
                    action = self.action_control(&mut cols[2]);
                });
            };
            if short {
                parameters(ui);
            } else {
                widgets::card(ui, parameters);
            }
            let status = status_text(
                crate::ui::i18n::language(ui.ctx()),
                self.status,
                self.results.len(),
                self.truncated,
                self.cancelled,
            );
            let footer = |ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(&status).truncate())
                        .on_hover_text(&status);
                    if let Some((done, total)) = self.task.progress.filter(|&(_, total)| total != 0)
                    {
                        ui.add(
                            egui::ProgressBar::new(done as f32 / total as f32)
                                .desired_width(ui.available_width().min(240.))
                                .show_percentage(),
                        );
                    }
                });
            };
            let work_size = ui.available_size().max(Vec2::ZERO);
            let (work_rect, _) = ui.allocate_exact_size(work_size, Sense::hover());
            let gap = 4.0_f32.min(work_rect.height());
            let footer_height =
                (if short { 22.0_f32 } else { 40.0_f32 }).min((work_rect.height() - gap).max(0.0));
            let results_rect = egui::Rect::from_min_size(
                work_rect.min,
                Vec2::new(
                    work_rect.width(),
                    (work_rect.height() - gap - footer_height).max(0.0),
                ),
            );
            let footer_rect = egui::Rect::from_min_max(
                egui::pos2(work_rect.left(), results_rect.bottom() + gap),
                work_rect.max,
            );

            let mut results = |ui: &mut egui::Ui| {
                if let Some((offset, width)) =
                    results_ui(ui, &self.results, &mut self.result_column_widths)
                {
                    action = Some(NumericSearchAction::Navigate { offset, width });
                }
            };
            if short {
                ui.scope_builder(egui::UiBuilder::new().max_rect(results_rect), |ui| {
                    ui.shrink_clip_rect(results_rect);
                    results(ui);
                });
                ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), footer);
            } else {
                widgets::fixed_card(ui, results_rect, "numeric_search_results_card", results);
                widgets::fixed_card(ui, footer_rect, "numeric_search_status_card", footer);
            }
        });

        if !visible {
            action = Some(NumericSearchAction::Close);
        }
        action
    }

    fn type_control(&mut self, ui: &mut egui::Ui, id: &'static str, width: f32) {
        let selected = type_label(self.numeric_type);
        widgets::combo(
            ui,
            id,
            crate::ui::i18n::text(ui.ctx(), "Numeric type"),
            &mut self.numeric_type,
            selected,
            &NumericType::ALL.map(|kind| (kind, type_label(kind))),
            width,
        );
    }

    fn byte_order_control(&mut self, ui: &mut egui::Ui, id: &'static str, width: f32) {
        ui.add_enabled_ui(self.numeric_type.width() > 1, |ui| {
            let selected = order_label(self.byte_order);
            widgets::combo(
                ui,
                id,
                crate::ui::i18n::text(ui.ctx(), "Byte order"),
                &mut self.byte_order,
                selected,
                &[(ByteOrder::Little, "LE"), (ByteOrder::Big, "BE")],
                width,
            );
        });
    }

    fn scope_control(&mut self, ui: &mut egui::Ui, id: &'static str, width: f32) {
        let selected = crate::ui::i18n::text(ui.ctx(), scope_label(self.scope));
        widgets::combo(
            ui,
            id,
            crate::ui::i18n::text(ui.ctx(), "Search scope"),
            &mut self.scope,
            selected,
            &[
                (
                    NumericSearchScope::Whole,
                    crate::ui::i18n::text(ui.ctx(), "Whole document"),
                ),
                (
                    NumericSearchScope::Selection,
                    crate::ui::i18n::text(ui.ctx(), "Selection"),
                ),
                (
                    NumericSearchScope::CursorToEnd,
                    crate::ui::i18n::text(ui.ctx(), "Cursor to end"),
                ),
            ],
            width,
        );
    }

    fn action_control(&self, ui: &mut egui::Ui) -> Option<NumericSearchAction> {
        let scanning = self.status == NumericSearchStatus::Scanning;
        let button = if scanning {
            widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel"))
        } else {
            widgets::primary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Search"))
        };
        ui.add_sized([ui.available_width(), 32.], button.min_size(Vec2::ZERO))
            .clicked()
            .then(|| {
                if scanning {
                    NumericSearchAction::Cancel
                } else {
                    self.build_request()
                }
            })
    }
}

fn parameter_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(crate::ui::i18n::text(ui.ctx(), label))
            .size(12.)
            .color(ui.visuals().weak_text_color()),
    );
}

fn bound_control(ui: &mut egui::Ui, value: &mut String) {
    ui.add(
        widgets::text_input(value)
            .desired_width(ui.available_width())
            .hint_text(crate::ui::i18n::text(ui.ctx(), "Optional")),
    );
}

fn results_ui(
    ui: &mut egui::Ui,
    results: &[NumericMatch],
    column_widths: &mut Vec<f32>,
) -> Option<(u64, u64)> {
    let mut navigate = None;
    ui.spacing_mut().item_spacing.y = 2.;
    let specs = [
        widgets::tree_grid::ColumnSpec {
            title: crate::ui::i18n::text(ui.ctx(), "Offset"),
            default_width: 260.0,
            min_width: 150.0,
            flex: false,
        },
        widgets::tree_grid::ColumnSpec {
            title: crate::ui::i18n::text(ui.ctx(), "Raw bytes"),
            default_width: 210.0,
            min_width: 100.0,
            flex: true,
        },
        widgets::tree_grid::ColumnSpec {
            title: crate::ui::i18n::text(ui.ctx(), "Value"),
            default_width: 190.0,
            min_width: 90.0,
            flex: true,
        },
    ];
    let table = widgets::tree_grid::TableLayout::show_header(
        ui,
        &specs,
        column_widths,
        [egui::Align::Min, egui::Align::Min, egui::Align::Max],
    );
    if results.is_empty() {
        if ui.available_height() < 85. {
            ui.add(
                egui::Label::new(crate::ui::i18n::text(ui.ctx(), "No numeric results")).truncate(),
            );
            return None;
        }
        ui.add_space(12.0);
        widgets::info_banner(
            ui,
            crate::ui::i18n::text(ui.ctx(), "No numeric results"),
            crate::ui::i18n::text(
                ui.ctx(),
                "Enter a minimum, a maximum, or both, then run the search.",
            ),
        );
        return None;
    }

    let offsets = table.address_column(ui, 0, 16);
    let colors = theme::colors(ui.ctx());
    egui::ScrollArea::vertical()
        .id_salt("numeric_search_results")
        .min_scrolled_height(widgets::tree_grid::ROW_HEIGHT)
        .auto_shrink([false, false])
        .show_rows(
            ui,
            widgets::tree_grid::ROW_HEIGHT,
            results.len(),
            |ui, range| {
                for index in range {
                    let item = &results[index];
                    let address = format!("0x{:016X}  ({})", item.offset, item.offset);
                    let raw = format_raw_bytes(&item.bytes);
                    let response = widgets::tree_grid::begin_row(
                        ui,
                        table.width.max(ui.available_width()),
                        widgets::tree_grid::ROW_HEIGHT,
                        false,
                        index % 2 == 1,
                        colors,
                    )
                    .on_hover_text(format!(
                        "{address}\n{}  {raw}\n{}  {}\n{}",
                        crate::ui::i18n::text(ui.ctx(), "Raw bytes"),
                        crate::ui::i18n::text(ui.ctx(), "Value"),
                        item.display,
                        crate::ui::i18n::text(
                            ui.ctx(),
                            "Enter or click to navigate · Right-click to copy value"
                        )
                    ));
                    let row = response.rect;
                    let address = if table.widths[0] < 210. {
                        offsets.format(item.offset)
                    } else {
                        address
                    };
                    table.paint(
                        ui.painter(),
                        row,
                        0,
                        &address,
                        egui::FontId::monospace(11.0),
                        colors.text_secondary,
                    );
                    table.paint(
                        ui.painter(),
                        row,
                        1,
                        &raw,
                        egui::FontId::monospace(11.0),
                        if response.hovered() || response.has_focus() {
                            colors.accent
                        } else {
                            colors.text
                        },
                    );
                    table.paint(
                        ui.painter(),
                        row,
                        2,
                        &item.display,
                        egui::FontId::monospace(11.0),
                        colors.text,
                    );
                    if response.secondary_clicked() {
                        ui.ctx().copy_text(item.display.clone());
                    }
                    if response.clicked()
                        || response.has_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        navigate = Some((item.offset, item.bytes.len() as u64));
                    }
                }
            },
        );
    navigate
}

fn type_label(kind: NumericType) -> &'static str {
    kind.name()
}

fn order_label(order: ByteOrder) -> &'static str {
    match order {
        ByteOrder::Little => "LE",
        ByteOrder::Big => "BE",
    }
}

fn scope_label(scope: NumericSearchScope) -> &'static str {
    match scope {
        NumericSearchScope::Whole => "Whole document",
        NumericSearchScope::Selection => "Selection",
        NumericSearchScope::CursorToEnd => "Cursor to end",
    }
}

fn format_raw_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn status_text(
    language: crate::ui::i18n::Language,
    status: NumericSearchStatus,
    count: usize,
    truncated: bool,
    cancelled: bool,
) -> String {
    if language == crate::ui::i18n::Language::SimplifiedChinese {
        return match status {
            NumericSearchStatus::Idle => "准备就绪".to_owned(),
            NumericSearchStatus::Scanning => "正在扫描…".to_owned(),
            NumericSearchStatus::Complete => format!(
                "匹配结果：{count}{}{}",
                if truncated {
                    " | 已达 10,000 条上限"
                } else {
                    ""
                },
                if cancelled { " | 已取消" } else { "" }
            ),
        };
    }
    match status {
        NumericSearchStatus::Idle => "Ready".to_owned(),
        NumericSearchStatus::Scanning => "Scanning…".to_owned(),
        NumericSearchStatus::Complete => format!(
            "Matches: {count}{}{}",
            if truncated {
                " | truncated at 10,000"
            } else {
                ""
            },
            if cancelled { " | cancelled" } else { "" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_cover_all_types_orders_and_scopes() {
        assert_eq!(
            NumericType::ALL.map(type_label),
            [
                "i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "f32", "f64",
            ]
        );
        assert_eq!(order_label(ByteOrder::Little), "LE");
        assert_eq!(order_label(ByteOrder::Big), "BE");
        assert_eq!(scope_label(NumericSearchScope::Whole), "Whole document");
        assert_eq!(scope_label(NumericSearchScope::Selection), "Selection");
        assert_eq!(
            scope_label(NumericSearchScope::CursorToEnd),
            "Cursor to end"
        );
    }

    #[test]
    fn raw_bytes_are_spaced_uppercase_hex() {
        assert_eq!(format_raw_bytes(&[0, 0xA5, 0xFF]), "00 A5 FF");
    }

    #[test]
    fn binding_uses_stable_session_identity() {
        let mut window = NumericSearchTool::default();
        let first = SessionId::new();
        let second = SessionId::new();
        let jobs = JobManager::new(1, 2);
        window.open(second, &jobs);
        window.session_removed(first, &jobs);
        assert_eq!(window.bound_session(), Some(second));
        window.session_removed(second, &jobs);
        assert_eq!(window.bound_session(), None);
    }

    #[test]
    fn ui_preview_exercises_a_large_bounded_result_set() {
        let mut window = NumericSearchTool::default();
        window.enable_ui_preview(SessionId::new());
        assert_eq!(window.results.len(), 256);
        assert_eq!(window.status, NumericSearchStatus::Complete);
        assert_eq!(window.results[255].offset, 255 * 17);
    }
}
