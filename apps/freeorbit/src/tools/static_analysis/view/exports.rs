use eframe::egui;

use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};

use super::tables::{static_analysis_table, static_export_specs};
use super::{StaticAnalysisState, StaticAnalysisView};
impl StaticAnalysisState {
    pub(super) fn exports_ui(
        &mut self,
        ui: &mut egui::Ui,
        view: &StaticAnalysisView<'_>,
    ) -> Option<u64> {
        let language = view.language;
        let state = &mut *self;
        let Some(pe) = state.cache.report().and_then(|report| report.pe.as_ref()) else {
            widgets::info_banner(
                ui,
                localized(language, "No PE exports", "没有 PE 导出表"),
                localized(
                    language,
                    "This report has no parsed PE export table.",
                    "当前报告中没有可解析的 PE 导出表。",
                ),
            );
            return None;
        };
        let offsets = pe
            .exports
            .iter()
            .map(|symbol| symbol.name_file_offset.or(symbol.file_offset))
            .collect::<Vec<_>>();
        let rows = pe
            .exports
            .iter()
            .map(|symbol| {
                vec![
                    symbol.name.clone().unwrap_or_else(|| "—".to_owned()),
                    symbol.ordinal.to_string(),
                    format!("0x{:08X}", symbol.address_rva),
                    symbol
                        .file_offset
                        .map(|offset| format!("0x{offset:X}"))
                        .unwrap_or_else(|| "—".to_owned()),
                    symbol.forwarder.clone().unwrap_or_else(|| "—".to_owned()),
                ]
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            widgets::info_banner(
                ui,
                localized(language, "Empty export table", "导出表为空"),
                localized(
                    language,
                    "No exported symbols were found.",
                    "没有发现导出符号。",
                ),
            );
            return None;
        }
        let specs = if language == Language::SimplifiedChinese {
            static_export_specs(["名称", "序号", "RVA", "文件偏移", "转发目标"])
        } else {
            static_export_specs(["Name", "Ordinal", "RVA", "File offset", "Forwarder"])
        };
        static_analysis_table(
            ui,
            &specs,
            &mut state.export_column_widths,
            &rows,
            ui.available_height().max(320.0),
        )
        .and_then(|index| offsets.get(index).copied().flatten())
    }
}
