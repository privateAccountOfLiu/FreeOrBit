use super::CompareTool;
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    windows::compare::{CompareColumns, ComparePanel, compare_dot_plot, compare_hex_panel},
};
use eframe::egui::{self, Sense, Vec2};
use freeorbit_core::ByteView;

#[derive(Default)]
pub(crate) struct CompareActions {
    pub(crate) export: bool,
    pub(crate) cancel: bool,
    pub(crate) cancel_export: bool,
}

impl CompareTool {
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, language: Language) -> CompareActions {
        let mut actions = CompareActions::default();
        let content_height = ui.available_height().max(540.0);
        widgets::panel_scroll(ui, "compare_panel", |ui| {
            ui.set_height(content_height);
            self.contents(ui, language, &mut actions);
        });
        actions
    }

    fn contents(&mut self, ui: &mut egui::Ui, language: Language, actions: &mut CompareActions) {
        if self.export_job.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(localized(
                    language,
                    "Exporting matching bytes…",
                    "正在导出匹配字节…",
                ));
                if ui
                    .add(widgets::button(localized(
                        language,
                        "Cancel export",
                        "取消导出",
                    )))
                    .clicked()
                {
                    actions.cancel_export = true;
                }
            });
            if let Some((done, total)) = self.export_progress {
                ui.add(
                    egui::ProgressBar::new(if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    })
                    .show_percentage(),
                );
            }
        }
        if self.active.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(self.message.as_deref().unwrap_or("Comparing…"));
                if ui
                    .add(widgets::button(localized(language, "Cancel", "取消")))
                    .clicked()
                {
                    actions.cancel = true;
                }
            });
            if let Some((done, total)) = self.progress {
                ui.add(
                    egui::ProgressBar::new(if total == 0 {
                        0.0
                    } else {
                        done as f32 / total as f32
                    })
                    .show_percentage(),
                );
            }
        } else if let Some(message) = &self.message {
            ui.label(message);
        }

        let Some(data) = self.data.clone() else {
            if self.active.is_none() {
                ui.label(localized(
                    language,
                    "Run Tools → Compare files to populate this view.",
                    "通过 工具 → 比较文件 生成比较结果。",
                ));
            }
            return;
        };
        if data.truncated {
            widgets::info_banner(
                ui,
                localized(language, "Partial comparison", "比较结果不完整"),
                localized(
                    language,
                    "The range limit was reached. Only the recorded ranges are shown and exported.",
                    "已达到差异区间上限，仅显示和导出已记录的区间。",
                ),
            );
        }
        let compact = ui.available_width() < 740.;

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.export_job.is_none(),
                    widgets::primary_action_button(
                        ui,
                        crate::ui::i18n::text(ui.ctx(), "Export matching bytes…"),
                    ),
                )
                .clicked()
            {
                actions.export = true;
            }
            if widgets::icon_button(
                ui,
                widgets::Icon::Previous,
                if compact {
                    ""
                } else {
                    localized(language, "Previous difference", "上一处差异")
                },
                localized(language, "Jump to previous difference", "跳转到上一处差异"),
            )
            .clicked()
            {
                self.navigate_difference(true);
            }
            if widgets::icon_button(
                ui,
                widgets::Icon::Next,
                if compact {
                    ""
                } else {
                    localized(language, "Next difference", "下一处差异")
                },
                localized(language, "Jump to next difference", "跳转到下一处差异"),
            )
            .clicked()
            {
                self.navigate_difference(false);
            }
            let _ = widgets::checkbox(
                ui,
                &mut self.show_equal,
                localized(language, "Highlight matching bytes", "高亮匹配字节"),
            );
        });
        ui.add_space(4.);

        let work_size = ui.available_size().max(Vec2::ZERO);
        let (work_rect, _) = ui.allocate_exact_size(work_size, Sense::hover());
        let gap = 12.0_f32.min(work_rect.height());
        let usable_height = (work_rect.height() - gap).max(0.0);
        let hex_card_height = usable_height * 0.62;
        let hex_rect =
            egui::Rect::from_min_size(work_rect.min, Vec2::new(work_rect.width(), hex_card_height));
        let matrix_rect = egui::Rect::from_min_max(
            egui::pos2(work_rect.left(), hex_rect.bottom() + gap),
            work_rect.max,
        );
        let max_len = data.left.len().max(data.right.len());
        widgets::fixed_card(ui, hex_rect, "compare_hex_card", |ui| {
            let width = ui.available_width();
            let columns = CompareColumns::fit(ui, ((width - 30.) / 2.).floor(), max_len);
            let stride = columns.bytes as u64;
            let horizontal = columns.panel_width * 2. + 30. > width;
            let height = ui.available_height()
                - if horizontal {
                    ui.spacing().scroll.allocated_width()
                } else {
                    0.
                };
            let header_height = ui.text_style_height(&egui::TextStyle::Body) + 26.;
            let visible_rows = ((height - header_height) / 19.).floor().max(1.) as u64;
            let total_rows = max_len.div_ceil(stride).max(1);
            let max_first = total_rows.saturating_sub(visible_rows);
            let first_row = (self.first_offset / stride).min(max_first);
            egui::ScrollArea::horizontal()
                .id_salt("compare_hex_horizontal")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    ui.horizontal_top(|ui| {
                        for (left_side, side, name, document) in [
                            (
                                true,
                                localized(language, "File A", "文件 A"),
                                &data.left_name,
                                &data.left,
                            ),
                            (
                                false,
                                localized(language, "File B", "文件 B"),
                                &data.right_name,
                                &data.right,
                            ),
                        ] {
                            compare_hex_panel(
                                ui,
                                ComparePanel {
                                    side,
                                    name,
                                    document: Some(document),
                                    ranges: &data.ranges,
                                    left_side,
                                    first_row,
                                    visible_rows,
                                    columns,
                                    highlight_equal: self.show_equal,
                                },
                            );
                        }
                        ui.vertical(|ui| {
                            ui.add_space(header_height);
                            if let Some(row) = widgets::scrollbar(
                                ui,
                                widgets::ScrollbarModel {
                                    current: first_row,
                                    max_first,
                                    visible_rows,
                                    total_rows,
                                    bytes_per_row: stride,
                                },
                                visible_rows as f32 * 19.,
                                localized(language, "Compare rows", "比较行"),
                            ) {
                                self.first_offset = row * stride;
                            }
                        });
                    });
                });
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0. && ui.rect_contains_pointer(hex_rect.intersect(ui.clip_rect())) {
                let lines = (scroll.abs() / 18.).ceil() as u64;
                let target = if scroll < 0. {
                    first_row.saturating_add(lines).min(max_first)
                } else {
                    first_row.saturating_sub(lines)
                };
                // At either end let the surrounding panel continue to the matrix.
                if target != first_row {
                    self.first_offset = target * stride;
                    ui.input_mut(|input| input.smooth_scroll_delta.y = 0.);
                }
            }
        });
        widgets::fixed_card(ui, matrix_rect, "compare_matrix_card", |ui| {
            ui.horizontal(|ui| {
                widgets::section_header(
                    ui,
                    crate::ui::i18n::text(ui.ctx(), "Byte comparison matrix"),
                );
                let caption = format!("X  {}   ·   Y  {}", data.left_name, data.right_name);
                ui.add(egui::Label::new(egui::RichText::new(&caption).small().weak()).truncate())
                    .on_hover_text(caption);
            });
            let matrix_size = ui.available_size().max(Vec2::ZERO);
            if let Some((x, y)) = compare_dot_plot(ui, &data.dot_points, data.dot_size, matrix_size)
            {
                let left = super::sampling::sample_offset(x, data.dot_size.0, data.left.len());
                let right = super::sampling::sample_offset(y, data.dot_size.1, data.right.len());
                let matched = data
                    .dot_points
                    .binary_search_by_key(&(y, x), |&(a, b)| (b, a))
                    .is_ok();
                let label = if matched {
                    localized(language, "Equal", "相同")
                } else {
                    localized(language, "Different", "不同")
                };
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    ui.id().with("matrix_cell"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    ui.monospace(format!("X  0x{left:X}   Y  0x{right:X}   {label}"));
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;

    #[test]
    fn both_files_show_the_same_difference_after_a_resize() {
        let mut left = vec![0; 2048];
        left[271] = 0xAB;
        let left = Document::new(Arc::new(MemorySource::new(left)));
        let right = Document::new(Arc::new(MemorySource::new(vec![0; 2048])));
        let mut tool = CompareTool::default();
        tool.preview(
            "original.bin",
            "modified.bin",
            left.snapshot(),
            right.snapshot(),
        )
        .unwrap();
        tool.navigate_difference(false);
        assert_eq!(tool.first_offset, 271);
        let context = egui::Context::default();
        for width in [1200., 620., 360., 940.] {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 640.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    tool.ui(ui, Language::English);
                },
            );
            let labels = output
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::epaint::Shape::Text(t) = &s.shape
                        && s.clip_rect.contains(t.pos)
                    {
                        Some((t.galley.text(), t.pos))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            let find = |name| {
                labels
                    .iter()
                    .find(|(text, _)| *text == name)
                    .unwrap_or_else(|| panic!("missing {name} at {width}"))
                    .1
            };
            assert_eq!(
                find("File A · original.bin").y,
                find("File B · modified.bin").y
            );
            assert!(find("AB").x < width / 2.);
            assert_eq!(tool.first_offset, 271);
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn compare_address_width_covers_the_larger_source() {
        egui::__run_test_ui(|ui| {
            for width in [80., 145., 280., 510., 740.] {
                let layout = CompareColumns::fit(ui, width, u64::MAX);
                assert_eq!(layout.address_digits, 16);
                let cells =
                    18 + layout.bytes * 3 + if layout.ascii { layout.bytes.max(5) } else { 0 };
                assert!(cells as f32 * layout.advance <= layout.panel_width);
            }
        });
    }

    #[test]
    fn long_source_names_fit_in_small_compare_panels() {
        let data = Document::new(Arc::new(MemorySource::new(vec![1; 512])));
        for language in [Language::English, Language::SimplifiedChinese] {
            let mut tool = CompareTool::default();
            tool.preview(
                &"long-unbroken-filename".repeat(30),
                "right",
                data.snapshot(),
                data.snapshot(),
            )
            .unwrap();
            let context = egui::Context::default();
            let output = context.run_ui(Default::default(), |ui| {
                let response = ui.scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(360.0, 120.0),
                    )),
                    |ui| {
                        tool.ui(ui, language);
                    },
                );
                assert!(
                    response.response.rect.width() <= 360.1,
                    "{:?}",
                    response.response.rect
                );
            });
            output.drop_without_applying_deltas();
        }
    }
}
