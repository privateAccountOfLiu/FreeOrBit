use eframe::egui::{self, FontId, RichText};
use freeorbit_core::{ExtractedString, StringKind, format_bytes};

use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};

use super::super::{FilteredStrings, StaticAnalysisCache, StaticAnalysisStatus};

use super::{StaticAnalysisState, StaticAnalysisView};

impl StaticAnalysisCache {
    fn refresh_visible(&mut self, filter: &str, address_base: Option<u64>) {
        if self
            .visible
            .as_ref()
            .is_some_and(|view| view.filter == filter && view.address_base == address_base)
        {
            return;
        }
        let indices = self
            .results()
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                string_result_matches(item, address_base, filter).then_some(index)
            })
            .collect();
        self.visible = Some(FilteredStrings {
            filter: filter.to_owned(),
            address_base,
            indices,
        });
    }
}

fn row_preview(value: &str) -> std::borrow::Cow<'_, str> {
    if !value.contains(['\r', '\n', '\t']) {
        return value.into();
    }
    value
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], " ↵ ")
        .replace('\t', "    ")
        .into()
}

impl StaticAnalysisState {
    pub(super) fn strings_ui(
        &mut self,
        ui: &mut egui::Ui,
        view: &StaticAnalysisView<'_>,
    ) -> Option<u64> {
        let language = view.language;
        let source_label = view.source_label;
        let active_tab = view.session_id;
        let document_revision = view.revision;
        let address_base = view.address_base;
        let cursor = view.cursor;
        let colors = theme::colors(ui.ctx());
        let mut jump_to = None;

        let help = match language {
            Language::English => format!(
                "Extract from recognized data regions in this {source_label} source. Filter by text, address, encoding:utf16, kind:url or region:.rdata."
            ),
            Language::SimplifiedChinese => format!(
                "从{source_label}的已识别数据区域提取字符串。可按文本、地址、encoding:utf16、kind:域名 或 region:.rdata 筛选。"
            ),
        };

        {
            let state = &mut *self;
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, localized(language, "Minimum length", "最小长度"));
                ui.add(
                    egui::DragValue::new(&mut state.minimum_characters)
                        .range(2..=256)
                        .speed(1),
                )
                .on_hover_text(localized(
                    language,
                    "Minimum number of characters in a result",
                    "结果中包含的最少字符数",
                ));
                widgets::checkbox(ui, &mut state.include_utf8, "UTF-8");
                widgets::checkbox(ui, &mut state.include_utf16, "UTF-16");
            });

            if !state.cache.results().is_empty() {
                let hint = localized(
                    language,
                    "Text, address, or encoding:utf16",
                    "文本、地址或 encoding:utf16",
                );
                widgets::search_input(ui, &mut state.filter, hint, ui.available_width())
                    .on_hover_text(&help);
            }

            match state.cache.status() {
                StaticAnalysisStatus::Idle if state.cache.results().is_empty() => {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(localized(
                            language,
                            "No strings extracted yet.",
                            "尚未提取字符串。",
                        ))
                        .small()
                        .color(colors.text_secondary),
                    );
                }
                StaticAnalysisStatus::Scanning => {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(localized(
                            language,
                            "Scanning in the background…",
                            "正在后台扫描…",
                        ))
                        .small()
                        .color(colors.text_secondary),
                    );
                }
                _ => {}
            }

            if !state.cache.results().is_empty() {
                let stale = !state
                    .cache
                    .is_current(document_revision, view.source_generation);
                let filter = state.filter.trim().to_lowercase();
                state.cache.refresh_visible(&filter, address_base);
                let visible = &state.cache.visible.as_ref().expect("updated above").indices;
                let summary = match language {
                    Language::English => format!(
                        "{}{} strings · {} regions · {} scanned{}",
                        if filter.is_empty() {
                            String::new()
                        } else {
                            format!("{} of ", visible.len())
                        },
                        state.cache.results().len(),
                        state.cache.scanned_regions(),
                        format_bytes(state.cache.scanned_bytes()),
                        if state.cache.truncated() {
                            " · result limit reached"
                        } else {
                            ""
                        }
                    ),
                    Language::SimplifiedChinese => format!(
                        "{}{} 条字符串 · {} 个区域 · 已扫描 {}{}",
                        if filter.is_empty() {
                            String::new()
                        } else {
                            format!("{} / ", visible.len())
                        },
                        state.cache.results().len(),
                        state.cache.scanned_regions(),
                        format_bytes(state.cache.scanned_bytes()),
                        if state.cache.truncated() {
                            " · 已达到结果上限"
                        } else {
                            ""
                        }
                    ),
                };
                ui.label(RichText::new(summary).small().color(colors.text_secondary));
                if stale {
                    ui.label(
                        RichText::new(localized(
                            language,
                            "The document changed after this scan. Extract again to refresh the table.",
                            "扫描后文档已发生变化，请重新提取以刷新表格。",
                        ))
                        .small()
                        .color(colors.warning),
                    );
                }

                let specs = if language == Language::SimplifiedChinese {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "地址",
                            default_width: 120.0,
                            min_width: 88.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "区域",
                            default_width: 104.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "类型",
                            default_width: 84.0,
                            min_width: 62.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "编码",
                            default_width: 72.0,
                            min_width: 54.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "字符数",
                            default_width: 54.0,
                            min_width: 42.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "字符串",
                            default_width: 220.0,
                            min_width: 100.0,
                            flex: true,
                        },
                    ]
                } else {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "Address",
                            default_width: 120.0,
                            min_width: 88.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Region",
                            default_width: 104.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Kind",
                            default_width: 84.0,
                            min_width: 62.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Enc.",
                            default_width: 72.0,
                            min_width: 54.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Chars",
                            default_width: 54.0,
                            min_width: 42.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "String",
                            default_width: 220.0,
                            min_width: 100.0,
                            flex: true,
                        },
                    ]
                };
                ui.spacing_mut().item_spacing.y = 1.;
                let table = widgets::tree_grid::TableLayout::show_header(
                    ui,
                    &specs,
                    &mut state.string_column_widths,
                    [
                        egui::Align::Min,
                        egui::Align::Min,
                        egui::Align::Min,
                        egui::Align::Min,
                        egui::Align::Max,
                        egui::Align::Min,
                    ],
                );

                let addresses =
                    table.address_column(ui, 0, if address_base.is_some() { 16 } else { 8 });
                if visible.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(localized(
                            language,
                            "No extracted strings match this filter.",
                            "没有符合当前筛选条件的字符串。",
                        ))
                        .small()
                        .color(colors.text_secondary),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt(("extracted_strings", active_tab))
                        .max_height((ui.available_height() - 4.).max(120.))
                        .auto_shrink([false, false])
                        .show_rows(
                            ui,
                            widgets::tree_grid::ROW_HEIGHT,
                            visible.len(),
                            |ui, row_range| {
                                for row in row_range {
                                    let item = &state.cache.results()[visible[row]];
                                    let response = widgets::tree_grid::begin_row(
                                        ui,
                                        table.width.max(ui.available_width()),
                                        widgets::tree_grid::ROW_HEIGHT,
                                        item.offset <= cursor
                                            && cursor
                                                < item.offset.saturating_add(item.byte_length),
                                        row % 2 == 1,
                                        colors,
                                    );
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            &item.value,
                                        )
                                    });
                                    let activated = response.clicked()
                                        || (response.has_focus()
                                            && ui.input(|input| {
                                                input.key_pressed(egui::Key::Enter)
                                            }));
                                    if activated {
                                        jump_to = Some(item.offset);
                                    }
                                    let address = address_base.map_or(item.offset, |base| {
                                        base.saturating_add(item.offset)
                                    });
                                    let row_rect = response.rect;
                                    response.on_hover_ui(|ui| {
                                        let region = item.region.as_deref().unwrap_or_default();
                                        ui.monospace(format!("0x{address:X}  {region}"));
                                        ui.label(&item.value);
                                    });
                                    let painter = ui.painter();
                                    let address_text = addresses.format(address);
                                    table.paint(
                                        painter,
                                        row_rect,
                                        0,
                                        &address_text,
                                        FontId::monospace(11.0),
                                        colors.text,
                                    );
                                    table.paint(
                                        painter,
                                        row_rect,
                                        1,
                                        item.region.as_deref().unwrap_or(localized(
                                            language,
                                            "Whole view",
                                            "全范围",
                                        )),
                                        FontId::proportional(11.0),
                                        colors.text_secondary,
                                    );
                                    table.paint(
                                        painter,
                                        row_rect,
                                        2,
                                        string_kind_label(item.kind, language),
                                        FontId::proportional(11.0),
                                        colors.text_secondary,
                                    );
                                    table.paint(
                                        painter,
                                        row_rect,
                                        3,
                                        item.encoding.name(),
                                        FontId::proportional(11.0),
                                        colors.text_secondary,
                                    );
                                    table.paint(
                                        painter,
                                        row_rect,
                                        4,
                                        &item.character_count.to_string(),
                                        FontId::monospace(11.0),
                                        colors.text_secondary,
                                    );
                                    table.paint(
                                        painter,
                                        row_rect,
                                        5,
                                        &row_preview(&item.value),
                                        FontId::monospace(11.0),
                                        colors.text,
                                    );
                                }
                            },
                        );
                }
            }
        }

        jump_to
    }
}

pub(super) fn string_result_matches(
    item: &ExtractedString,
    address_base: Option<u64>,
    filter: &str,
) -> bool {
    if filter.is_empty() {
        return true;
    }
    if let Some(encoding) = filter.strip_prefix("encoding:") {
        let name = item
            .encoding
            .name()
            .to_ascii_lowercase()
            .replace(['-', ' '], "");
        return name.contains(&encoding.replace(['-', ' '], ""));
    }
    if let Some(kind) = filter.strip_prefix("kind:") {
        return string_kind_label(item.kind, Language::English)
            .to_ascii_lowercase()
            .contains(kind)
            || string_kind_label(item.kind, Language::SimplifiedChinese).contains(kind);
    }
    if let Some(region) = filter.strip_prefix("region:") {
        return item
            .region
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains(region);
    }
    let address = address_base.map_or(item.offset, |base| base.saturating_add(item.offset));
    item.value.to_lowercase().contains(filter)
        || item
            .region
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains(filter)
        || string_kind_label(item.kind, Language::English)
            .to_ascii_lowercase()
            .contains(filter)
        || string_kind_label(item.kind, Language::SimplifiedChinese).contains(filter)
        || item.encoding.name().to_ascii_lowercase().contains(filter)
        || format!("{address:x}").contains(filter)
        || item.character_count.to_string().contains(filter)
}

fn string_kind_label(kind: StringKind, language: Language) -> &'static str {
    match (kind, language) {
        (StringKind::Generic, Language::English) => "Text",
        (StringKind::Url, Language::English) => "URL",
        (StringKind::Domain, Language::English) => "Domain",
        (StringKind::Email, Language::English) => "Email",
        (StringKind::Ipv4, Language::English) => "IPv4",
        (StringKind::FilePath, Language::English) => "File path",
        (StringKind::RegistryKey, Language::English) => "Registry",
        (StringKind::CommandLine, Language::English) => "Command",
        (StringKind::Guid, Language::English) => "GUID",
        (StringKind::Hash, Language::English) => "Hash",
        (StringKind::Generic, Language::SimplifiedChinese) => "文本",
        (StringKind::Url, Language::SimplifiedChinese) => "URL",
        (StringKind::Domain, Language::SimplifiedChinese) => "域名",
        (StringKind::Email, Language::SimplifiedChinese) => "邮箱",
        (StringKind::Ipv4, Language::SimplifiedChinese) => "IPv4",
        (StringKind::FilePath, Language::SimplifiedChinese) => "文件路径",
        (StringKind::RegistryKey, Language::SimplifiedChinese) => "注册表",
        (StringKind::CommandLine, Language::SimplifiedChinese) => "命令行",
        (StringKind::Guid, Language::SimplifiedChinese) => "GUID",
        (StringKind::Hash, Language::SimplifiedChinese) => "哈希",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, MemorySource, StringExtractionOptions, analyze_static};
    use std::sync::Arc;

    #[test]
    fn resource_preview_preserves_text_and_fits_a_single_row() {
        assert_eq!(
            row_preview("打开\tCtrl+O\r\n下一行"),
            "打开    Ctrl+O ↵ 下一行"
        );
        assert!(matches!(row_preview("中文"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn filtered_indices_track_base_and_report_replacement() {
        let document = Document::new(Arc::new(MemorySource::new(
            b"first-text\0second-text\0".to_vec(),
        )));
        let mut report =
            analyze_static(&document, StringExtractionOptions::default(), None).unwrap();
        report.strings.strings[1].region = Some("PE RT_MENU #1".to_owned());
        let mut cache = StaticAnalysisCache::default();
        cache.accept_report(report.clone(), 0, 0);
        cache.refresh_visible("12340000", Some(0x12340000));
        assert_eq!(cache.visible.as_ref().unwrap().indices, [0]);
        cache.refresh_visible("12340000", None);
        assert!(cache.visible.as_ref().unwrap().indices.is_empty());
        cache.refresh_visible("region:rt_menu", None);
        assert_eq!(cache.visible.as_ref().unwrap().indices, [1]);
        report.strings.strings.clear();
        cache.accept_report(report, 1, 0);
        cache.refresh_visible("region:rt_menu", None);
        assert!(cache.visible.as_ref().unwrap().indices.is_empty());
    }
}
