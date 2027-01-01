use eframe::egui;

use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};

use super::tables::{static_analysis_table, static_import_specs};
use super::{StaticAnalysisState, StaticAnalysisView};
impl StaticAnalysisState {
    pub(super) fn imports_ui(
        &mut self,
        ui: &mut egui::Ui,
        view: &StaticAnalysisView<'_>,
    ) -> Option<u64> {
        let language = view.language;
        let state = &mut *self;
        let Some(pe) = state.cache.report().and_then(|report| report.pe.as_ref()) else {
            widgets::info_banner(
                ui,
                localized(language, "No PE imports", "没有 PE 导入表"),
                localized(
                    language,
                    "This report has no parsed PE import table.",
                    "当前报告中没有可解析的 PE 导入表。",
                ),
            );
            return None;
        };
        let mut offsets = Vec::new();
        let mut rows = Vec::new();
        for library in &pe.imports {
            if library.symbols.is_empty() {
                rows.push(vec![
                    library.name.clone(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                    "—".to_owned(),
                ]);
                offsets.push(library.file_offset);
            }
            for symbol in &library.symbols {
                rows.push(vec![
                    library.name.clone(),
                    symbol.name.clone().unwrap_or_else(|| "—".to_owned()),
                    symbol
                        .ordinal
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                    symbol
                        .hint
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                    format!("0x{:08X}", symbol.iat_rva),
                ]);
                offsets.push(symbol.file_offset.or(library.file_offset));
            }
        }
        let specs = if language == Language::SimplifiedChinese {
            static_import_specs(["DLL", "函数", "序号", "Hint", "IAT RVA"])
        } else {
            static_import_specs(["DLL", "Function", "Ordinal", "Hint", "IAT RVA"])
        };
        static_analysis_table(
            ui,
            &specs,
            &mut state.import_column_widths,
            &rows,
            ui.available_height().max(320.0),
        )
        .and_then(|index| offsets.get(index).copied().flatten())
    }
}
