use eframe::egui;

use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};

use super::tables::{
    static_analysis_property_table, static_analysis_table, static_directory_specs,
    static_section_specs,
};
use super::{StaticAnalysisState, StaticAnalysisView};
impl StaticAnalysisState {
    pub(super) fn format_ui(&mut self, ui: &mut egui::Ui, view: &StaticAnalysisView<'_>) {
        let language = view.language;
        let state = &mut *self;
        let Some(report) = state.cache.report() else {
            return;
        };
        let Some(pe) = report.pe.as_ref() else {
            widgets::info_banner(
                ui,
                localized(language, "No PE structure", "没有 PE 结构"),
                localized(
                    language,
                    "Basic format detection and strings are available, but deep structure tables currently target PE files.",
                    "当前文件仍可进行基础格式识别和字符串分析，但深度结构表目前主要面向 PE 文件。",
                ),
            );
            return;
        };

        widgets::section_header(ui, localized(language, "PE headers", "PE 头信息"));
        let header_rows = vec![
            (
                crate::ui::i18n::translate(language, "Machine").to_owned(),
                format!("{} (0x{:04X})", pe.machine_name, pe.machine),
            ),
            (
                crate::ui::i18n::translate(language, "Image base").to_owned(),
                format!("0x{:016X}", pe.image_base),
            ),
            (
                crate::ui::i18n::translate(language, "Entry point RVA").to_owned(),
                format!("0x{:08X}", pe.entry_point_rva),
            ),
            (
                crate::ui::i18n::translate(language, "Entry point file offset").to_owned(),
                pe.entry_point_file_offset
                    .map(|offset| format!("0x{offset:X}"))
                    .unwrap_or_else(|| "—".to_owned()),
            ),
            (
                crate::ui::i18n::translate(language, "Entry point section").to_owned(),
                pe.entry_point_section
                    .clone()
                    .unwrap_or_else(|| "—".to_owned()),
            ),
            (
                crate::ui::i18n::translate(language, "Size of image").to_owned(),
                format!("0x{:X}", pe.size_of_image),
            ),
            (
                crate::ui::i18n::translate(language, "Size of headers").to_owned(),
                format!("0x{:X}", pe.size_of_headers),
            ),
            (
                crate::ui::i18n::translate(language, "Section alignment").to_owned(),
                format!("0x{:X}", pe.section_alignment),
            ),
            (
                crate::ui::i18n::translate(language, "File alignment").to_owned(),
                format!("0x{:X}", pe.file_alignment),
            ),
            (
                crate::ui::i18n::translate(language, "PE checksum").to_owned(),
                format!("0x{:08X}", pe.checksum),
            ),
            (
                crate::ui::i18n::translate(language, "Characteristics").to_owned(),
                format!("0x{:04X}", pe.characteristics),
            ),
            (
                crate::ui::i18n::translate(language, "DLL characteristics").to_owned(),
                format!("0x{:04X}", pe.dll_characteristics),
            ),
        ];
        static_analysis_property_table(
            ui,
            language,
            &header_rows,
            &mut state.overview_column_widths,
        );

        ui.add_space(12.0);
        widgets::section_header(ui, localized(language, "Sections", "节区"));
        let section_specs = if language == Language::SimplifiedChinese {
            static_section_specs([
                "名称",
                "RVA",
                "虚拟大小",
                "原始偏移",
                "原始大小",
                "权限",
                "熵",
            ])
        } else {
            static_section_specs([
                "Name",
                "RVA",
                "Virtual size",
                "Raw offset",
                "Raw size",
                "Perm.",
                "Entropy",
            ])
        };
        let section_rows = pe
            .sections
            .iter()
            .map(|section| {
                vec![
                    section.name.clone(),
                    format!("0x{:08X}", section.virtual_address),
                    format!("0x{:X}", section.virtual_size),
                    format!("0x{:X}", section.raw_offset),
                    format!("0x{:X}", section.raw_size),
                    section.permissions.clone(),
                    format!("{:.3}", section.entropy),
                ]
            })
            .collect::<Vec<_>>();
        static_analysis_table(
            ui,
            &section_specs,
            &mut state.section_column_widths,
            &section_rows,
            300.0,
        );

        ui.add_space(12.0);
        widgets::section_header(ui, localized(language, "Data directories", "数据目录"));
        let directory_specs = if language == Language::SimplifiedChinese {
            static_directory_specs(["索引", "目录", "地址 / RVA", "文件偏移", "大小"])
        } else {
            static_directory_specs(["Index", "Directory", "Address / RVA", "File offset", "Size"])
        };
        let directory_rows = pe
            .data_directories
            .iter()
            .map(|directory| {
                vec![
                    directory.index.to_string(),
                    directory.name.to_owned(),
                    format!("0x{:08X}", directory.address),
                    directory
                        .file_offset
                        .map(|offset| format!("0x{offset:X}"))
                        .unwrap_or_else(|| "—".to_owned()),
                    format!("0x{:X}", directory.size),
                ]
            })
            .collect::<Vec<_>>();
        static_analysis_table(
            ui,
            &directory_specs,
            &mut state.directory_column_widths,
            &directory_rows,
            260.0,
        );
    }
}
