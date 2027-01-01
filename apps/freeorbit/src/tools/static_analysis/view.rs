use std::path::Path;

use eframe::egui::{self, RichText};
use freeorbit_core::SessionId;

use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};

use super::{StaticAnalysisPage, StaticAnalysisState, StaticAnalysisStatus};

/// Read-only shell data; the renderer cannot edit or select an application tab.
pub(crate) struct StaticAnalysisView<'a> {
    pub(crate) session_id: SessionId,
    pub(crate) name: &'a str,
    pub(crate) path: Option<&'a Path>,
    pub(crate) revision: u64,
    pub(crate) source_generation: u64,
    pub(crate) address_base: Option<u64>,
    pub(crate) cursor: u64,
    pub(crate) language: Language,
    pub(crate) source_label: &'a str,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct StaticAnalysisActions {
    pub(crate) run: bool,
    pub(crate) cancel: bool,
    pub(crate) jump_to: Option<u64>,
}

impl StaticAnalysisState {
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        view: &StaticAnalysisView<'_>,
    ) -> StaticAnalysisActions {
        let active_tab = view.session_id;
        let language = view.language;
        let document_revision = view.revision;
        let document_name = view.name;
        let mut run = false;
        let mut cancel = false;
        let mut jump_to = None;

        widgets::panel_scroll(ui, ("static_analysis", active_tab), |ui| {
            let colors = theme::colors(ui.ctx());
            ui.spacing_mut().item_spacing.y = 5.;
            let scanning = self.cache.status() == StaticAnalysisStatus::Scanning;
            let reported = self.cache.report().is_some();
            let (status, color) = if scanning {
                (
                    localized(language, "Analyzing…", "正在分析…"),
                    colors.accent,
                )
            } else if self
                .cache
                .is_current(document_revision, view.source_generation)
                && reported
            {
                (localized(language, "Complete", "已完成"), colors.success)
            } else if reported {
                (localized(language, "Out of date", "已过期"), colors.warning)
            } else {
                (
                    localized(language, "Read-only", "只读分析"),
                    colors.text_secondary,
                )
            };
            let title = |ui: &mut egui::Ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(status).size(12.).color(color));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let icon = ui
                                .allocate_exact_size(egui::vec2(18., 24.), egui::Sense::hover())
                                .0;
                            widgets::paint_icon(
                                ui.painter(),
                                icon,
                                widgets::Icon::Document,
                                colors.accent,
                            );
                            ui.add(
                                egui::Label::new(RichText::new(document_name).strong()).truncate(),
                            )
                            .on_hover_text(document_name);
                        });
                    });
                });
            };
            let mut command = |ui: &mut egui::Ui| {
                if scanning {
                    cancel = ui
                        .add(widgets::secondary_action_button(
                            ui,
                            localized(language, "Cancel", "取消"),
                        ))
                        .clicked();
                } else {
                    let caption = if reported {
                        localized(language, "Analyze again", "重新分析")
                    } else {
                        localized(language, "Analyze", "开始分析")
                    };
                    run = ui
                        .add(widgets::primary_action_button(ui, caption))
                        .clicked();
                }
            };
            if ui.available_width() < 345. {
                title(ui);
                ui.with_layout(
                    egui::Layout::top_down_justified(egui::Align::Center),
                    &mut command,
                );
            } else {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        command(ui);
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 34.),
                            egui::Layout::top_down(egui::Align::Min),
                            title,
                        );
                    });
                });
            }
            let state = &mut *self;
            if state.cache.report().is_none() {
                let scanning = state.cache.status() == StaticAnalysisStatus::Scanning;
                widgets::info_banner(
                    ui,
                    if scanning {
                        localized(language, "Analysis in progress", "正在生成分析报告")
                    } else {
                        localized(language, "No report yet", "尚无分析报告")
                    },
                    if scanning {
                        localized(
                            language,
                            "Results will appear here when analysis finishes. You can cancel without changing the document.",
                            "分析完成后将在此显示结果。可以随时取消，原始文档不会被修改。",
                        )
                    } else {
                        localized(
                            language,
                            "Choose Analyze to inspect the current file or memory snapshot without executing it.",
                            "点击“开始分析”即可在不执行样本的情况下检查当前文件或内存快照。",
                        )
                    },
                );
                return;
            }

            let stale = !state
                .cache
                .is_current(document_revision, view.source_generation);
            if stale {
                widgets::danger_banner(
                    ui,
                    localized(language, "Report is out of date", "报告已过期"),
                    localized(
                        language,
                        "The document changed after analysis. Analyze again to refresh every section.",
                        "分析完成后文档发生了变化，请重新分析以刷新全部结果。",
                    ),
                );
                ui.add_space(10.0);
            }

            let pages = [
                (StaticAnalysisPage::Overview, "Overview", "概览"),
                (StaticAnalysisPage::PeStructure, "Format", "格式结构"),
                (StaticAnalysisPage::Imports, "Imports", "导入表"),
                (StaticAnalysisPage::Exports, "Exports", "导出表"),
                (StaticAnalysisPage::Strings, "Strings", "字符串"),
            ]
            .map(|(page, english, chinese)| (page, localized(language, english, chinese)));
            widgets::segmented(ui, &mut state.page, &pages);
            ui.add_space(1.0);

            match state.page {
                StaticAnalysisPage::Overview => self.overview_ui(ui, view),
                StaticAnalysisPage::PeStructure => self.format_ui(ui, view),
                StaticAnalysisPage::Imports => jump_to = self.imports_ui(ui, view),
                StaticAnalysisPage::Exports => jump_to = self.exports_ui(ui, view),
                StaticAnalysisPage::Strings => jump_to = self.strings_ui(ui, view),
            }
        });

        StaticAnalysisActions {
            run,
            cancel,
            jump_to,
        }
    }
}

mod exports;
mod format;
mod imports;
mod overview;
mod strings;
mod tables;
#[cfg(test)]
mod tests;
