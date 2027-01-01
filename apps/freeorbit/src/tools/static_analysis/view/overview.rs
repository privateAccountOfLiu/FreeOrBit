use eframe::egui;
use freeorbit_core::format_bytes;

use crate::ui::{
    controls as widgets,
    i18n::{localized, translate},
};

use super::tables::static_analysis_property_table;
use super::{StaticAnalysisState, StaticAnalysisView};
impl StaticAnalysisState {
    pub(super) fn overview_ui(&mut self, ui: &mut egui::Ui, view: &StaticAnalysisView<'_>) {
        let language = view.language;
        let path = view
            .path
            .map(|path| {
                let display = path.display().to_string();
                display.strip_prefix(r"\\?\").unwrap_or(&display).to_owned()
            })
            .unwrap_or_else(|| {
                localized(language, "Memory / unsaved data", "内存 / 未保存数据").to_owned()
            });
        let state = &mut *self;
        let Some(report) = state.cache.report() else {
            return;
        };
        let mut rows = vec![
            (localized(language, "Source", "来源").to_owned(), path),
            (
                localized(language, "Format", "格式").to_owned(),
                translate(language, report.format.name()).to_owned(),
            ),
            (
                localized(language, "Architecture", "架构").to_owned(),
                translate(language, &report.architecture).to_owned(),
            ),
            (
                localized(language, "Bitness", "位数").to_owned(),
                report
                    .bitness
                    .map(|bits| format!("{bits}{}", localized(language, "-bit", " 位")))
                    .unwrap_or_else(|| localized(language, "Unknown", "未知").to_owned()),
            ),
            (
                localized(language, "Byte order", "字节序").to_owned(),
                translate(language, report.byte_order).to_owned(),
            ),
            (
                localized(language, "File size", "文件大小").to_owned(),
                format!("{} ({})", format_bytes(report.file_size), report.file_size),
            ),
            ("MD5".to_owned(), report.md5.clone()),
            ("SHA1".to_owned(), report.sha1.clone()),
            ("SHA256".to_owned(), report.sha256.clone()),
        ];
        if let Some(pe) = &report.pe {
            rows.extend([
                (
                    localized(language, "PE kind", "PE 类型").to_owned(),
                    localized(
                        language,
                        if pe.is_dll {
                            "Dynamic library"
                        } else {
                            "Executable"
                        },
                        if pe.is_dll {
                            "动态库"
                        } else {
                            "可执行文件"
                        },
                    )
                    .to_owned(),
                ),
                (
                    localized(language, "Subsystem", "子系统").to_owned(),
                    pe.subsystem_name.to_owned(),
                ),
                (
                    localized(language, "Linker", "链接器").to_owned(),
                    pe.linker_version.clone(),
                ),
                (
                    localized(language, "Compile timestamp", "编译时间戳").to_owned(),
                    format!("0x{:08X} ({})", pe.timestamp, pe.timestamp),
                ),
                (
                    "Imphash".to_owned(),
                    pe.import_hash.clone().unwrap_or_else(|| "—".to_owned()),
                ),
                (
                    "PDB".to_owned(),
                    pe.pdb_path.clone().unwrap_or_else(|| "—".to_owned()),
                ),
                (
                    localized(language, "Certificate table", "证书目录").to_owned(),
                    pe.authenticode_size
                        .map(|size| format!("{} B", size))
                        .unwrap_or_else(|| localized(language, "Not present", "不存在").to_owned()),
                ),
                (
                    crate::ui::i18n::translate(language, "Overlay").to_owned(),
                    pe.overlay_offset.map_or_else(
                        || localized(language, "Not present", "不存在").to_owned(),
                        |offset| format!("0x{offset:X} · {}", format_bytes(pe.overlay_size)),
                    ),
                ),
            ]);
        }
        static_analysis_property_table(ui, language, &rows, &mut state.overview_column_widths);

        if let Some(pe) = &report.pe {
            ui.add_space(12.0);
            widgets::section_header(ui, localized(language, "Static observations", "静态观察"));
            ui.add_space(6.0);
            let high_entropy = pe
                .sections
                .iter()
                .filter(|section| section.entropy >= 7.2)
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>();
            let executable_writable = pe
                .sections
                .iter()
                .filter(|section| {
                    section.permissions.contains('W') && section.permissions.contains('X')
                })
                .map(|section| section.name.as_str())
                .collect::<Vec<_>>();
            if high_entropy.is_empty() && executable_writable.is_empty() && pe.overlay_size == 0 {
                widgets::info_banner(
                    ui,
                    localized(
                        language,
                        "No notable structural indicators",
                        "未发现明显结构异常",
                    ),
                    localized(
                        language,
                        "This is a structural observation only, not a malware verdict.",
                        "这只是结构层面的观察，不代表恶意性判定。",
                    ),
                );
            } else {
                if !high_entropy.is_empty() {
                    widgets::danger_banner(
                        ui,
                        localized(language, "High-entropy sections", "高熵节区"),
                        &format!(
                            "{}: {}",
                            localized(language, "Review", "建议检查"),
                            high_entropy.join(", ")
                        ),
                    );
                    ui.add_space(6.0);
                }
                if !executable_writable.is_empty() {
                    widgets::danger_banner(
                        ui,
                        localized(language, "Writable executable sections", "可写且可执行节区"),
                        &executable_writable.join(", "),
                    );
                    ui.add_space(6.0);
                }
                if pe.overlay_size > 0 {
                    widgets::info_banner(
                        ui,
                        localized(language, "Overlay data present", "存在 Overlay 数据"),
                        &format!(
                            "0x{:X} · {}",
                            pe.overlay_offset.unwrap_or_default(),
                            format_bytes(pe.overlay_size)
                        ),
                    );
                }
            }
        }
    }
}
