use super::*;
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    property_table::inspector_table_row,
    theme,
};
use eframe::egui::{self, RichText};

impl HashTool {
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        owner: JobOwner,
    ) -> Option<HashAction> {
        let mut action = None;
        widgets::card(ui, |ui| {
            widgets::section_header(ui, localized(language, "Checksum & hash", "校验和与哈希"));
            ui.label(
                RichText::new(localized(
                    language,
                    "Calculate the selection, or the whole document when nothing is selected.",
                    "计算当前选区；没有选区时计算整个文档。",
                ))
                .small()
                .color(theme::colors(ui.ctx()).text_secondary),
            );
            ui.add_space(6.0);
            let digest_text = self.algorithm.name();
            widgets::form_label(ui, localized(language, "Algorithm", "算法"));
            ui.vertical(|ui| {
                widgets::combo(
                    ui,
                    "digest_algorithm",
                    localized(language, "Digest algorithm", "摘要算法"),
                    &mut self.algorithm,
                    digest_text,
                    &[
                        (DigestAlgorithm::Crc32, "CRC32"),
                        (DigestAlgorithm::Adler32, "Adler32"),
                        (DigestAlgorithm::Md5, "MD5"),
                        (DigestAlgorithm::Sha1, "SHA1"),
                        (DigestAlgorithm::Sha256, "SHA256"),
                        (DigestAlgorithm::Sha512, "SHA512"),
                    ],
                    ui.available_width(),
                );
                ui.horizontal(|ui| {
                    let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.).max(1.);
                    let size = egui::vec2(width, 32.);
                    if self.task.running() {
                        if ui
                            .add_sized(
                                size,
                                widgets::secondary_action_button(
                                    ui,
                                    localized(language, "Cancel", "取消"),
                                )
                                .min_size(egui::Vec2::ZERO),
                            )
                            .clicked()
                        {
                            action = Some(HashAction::Cancel);
                        }
                    } else if ui
                        .add_sized(
                            size,
                            widgets::primary_action_button(
                                ui,
                                localized(language, "Calculate", "计算"),
                            )
                            .min_size(egui::Vec2::ZERO),
                        )
                        .clicked()
                    {
                        action = Some(HashAction::Calculate);
                    }
                    let copy =
                        widgets::secondary_action_button(ui, localized(language, "Copy", "复制"))
                            .min_size(size);
                    if ui
                        .add_enabled(self.report.is_some(), copy)
                        .on_hover_text(localized(
                            language,
                            "Copy digest to clipboard",
                            "将摘要复制到剪贴板",
                        ))
                        .clicked()
                        && let Some((_, _, result)) = &self.report
                    {
                        ui.ctx().copy_text(result.hex.clone());
                    }
                });
            });
            if self.task.running()
                && let Some((done, total)) = self.task.progress
            {
                ui.add(
                    egui::ProgressBar::new(if total == 0 {
                        1.0
                    } else {
                        done as f32 / total as f32
                    })
                    .show_percentage(),
                );
            } else if self.task.running() {
                ui.spinner();
            }
            if let Some((report_owner, range, result)) = &self.report {
                if *report_owner != owner {
                    ui.label(localized(
                        language,
                        "Result belongs to another or changed document",
                        "结果属于另一文档或文档已更改",
                    ));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("0x{:X}–0x{:X}", range.start, range.end))
                            .monospace()
                            .small(),
                    )
                    .wrap(),
                );
                let result_specs = if language == Language::SimplifiedChinese {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "字段",
                            default_width: 112.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "值",
                            default_width: 220.0,
                            min_width: 120.0,
                            flex: true,
                        },
                    ]
                } else {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "Field",
                            default_width: 112.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Value",
                            default_width: 220.0,
                            min_width: 120.0,
                            flex: true,
                        },
                    ]
                };
                ui.spacing_mut().item_spacing.y = 1.;
                let result_widths = crate::ui::property_table::property_header(
                    ui,
                    &result_specs,
                    &mut self.column_widths,
                );
                inspector_table_row(
                    ui,
                    &result_widths,
                    0,
                    localized(language, "Algorithm", "算法"),
                    result.algorithm,
                    false,
                );
                inspector_table_row(
                    ui,
                    &result_widths,
                    1,
                    localized(language, "Digest", "摘要"),
                    &result.hex,
                    false,
                )
                .on_hover_text(format!(
                    "{}\n{}",
                    result.hex,
                    localized(language, "Right-click to copy digest", "右键复制摘要")
                ));
            }
        });
        action
    }
}
