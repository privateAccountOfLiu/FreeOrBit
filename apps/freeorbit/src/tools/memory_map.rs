use crate::ui::i18n::{Language, localized};
use crate::ui::{controls as widgets, theme};
use eframe::egui::{self, FontId, RichText, Vec2};
use freeorbit_core::{SessionId, format_bytes};
use freeorbit_windows::{MemoryRegion, MemoryType, ModuleInfo};

fn state_name(state: freeorbit_windows::MemoryState, language: Language) -> String {
    use freeorbit_windows::MemoryState::*;
    match state {
        Commit => localized(language, "Committed", "已提交").into(),
        Reserve => localized(language, "Reserved", "已保留").into(),
        Free => localized(language, "Free", "空闲").into(),
        Unknown(code) => format!("{} 0x{code:X}", localized(language, "Unknown", "未知")),
    }
}
fn type_name(kind: MemoryType, language: Language) -> String {
    match kind {
        MemoryType::Image => localized(language, "Image", "映像").into(),
        MemoryType::Mapped => localized(language, "Mapped", "映射").into(),
        MemoryType::Private => localized(language, "Private", "私有").into(),
        MemoryType::None => "—".into(),
        MemoryType::Unknown(code) => {
            format!("{} 0x{code:X}", localized(language, "Unknown", "未知"))
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemoryMapTypeFilter {
    All,
    Image,
    Mapped,
    Private,
}

pub(crate) struct MemoryMap {
    source_key: Option<(SessionId, u64)>,
    pub(crate) show_memory_map: bool,
    pub(crate) selected_memory_region: Option<usize>,
    memory_map_filter: String,
    memory_map_readable_only: bool,
    memory_map_writable_only: bool,
    memory_map_executable_only: bool,
    memory_map_guard_only: bool,
    memory_map_type_filter: MemoryMapTypeFilter,
    pub(crate) memory_map_modules: Vec<ModuleInfo>,
}
impl Default for MemoryMap {
    fn default() -> Self {
        Self {
            source_key: None,
            show_memory_map: false,
            selected_memory_region: None,
            memory_map_filter: String::new(),
            memory_map_readable_only: false,
            memory_map_writable_only: false,
            memory_map_executable_only: false,
            memory_map_guard_only: false,
            memory_map_type_filter: MemoryMapTypeFilter::All,
            memory_map_modules: Vec::new(),
        }
    }
}
pub(crate) struct MemoryMapView<'a> {
    pub(crate) language: Language,
    pub(crate) pid: u32,
    pub(crate) base: u64,
    pub(crate) regions: &'a [MemoryRegion],
    pub(crate) snapshot_busy: bool,
    pub(crate) max_snapshot_bytes: u64,
}
#[derive(Default)]
pub(crate) struct MemoryMapActions {
    pub(crate) refresh: bool,
    pub(crate) capture: Option<MemoryRegion>,
    pub(crate) navigate: Option<u64>,
}
impl MemoryMap {
    /// Region indices and module labels belong to a specific source generation.
    pub(crate) fn bind_source(
        &mut self,
        key: (SessionId, u64),
        modules: impl FnOnce() -> Vec<ModuleInfo>,
    ) {
        if self.source_key != Some(key) {
            self.source_key = Some(key);
            self.selected_memory_region = None;
            self.memory_map_modules = modules();
        }
    }
    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        view: MemoryMapView<'_>,
    ) -> MemoryMapActions {
        let mut actions = MemoryMapActions::default();
        if !self.show_memory_map {
            return actions;
        }
        let language = view.language;
        let regions = view.regions;
        let base = view.base;
        let filter = self.memory_map_filter.trim().to_ascii_lowercase();
        let visible_regions: Vec<usize> = regions
            .iter()
            .enumerate()
            .filter(|(_, region)| {
                let module = (!filter.is_empty())
                    .then(|| module_for_region(&self.memory_map_modules, region))
                    .flatten();
                (filter.is_empty()
                    || format!(
                        "{:016x} {:016x} {:?} {:?} {} {} {} {}",
                        region.start,
                        region.end(),
                        region.state,
                        region.kind,
                        state_name(region.state, language),
                        type_name(region.kind, language),
                        module.map_or("", |module| module.name.as_str()),
                        module.map_or("", |module| module.path.as_str()),
                    )
                    .to_ascii_lowercase()
                    .contains(&filter))
                    && (!self.memory_map_readable_only || region.readable())
                    && (!self.memory_map_writable_only || region.protection.writable())
                    && (!self.memory_map_executable_only || region.protection.executable())
                    && (!self.memory_map_guard_only || region.protection.guard())
                    && match self.memory_map_type_filter {
                        MemoryMapTypeFilter::All => true,
                        MemoryMapTypeFilter::Image => region.kind == MemoryType::Image,
                        MemoryMapTypeFilter::Mapped => region.kind == MemoryType::Mapped,
                        MemoryMapTypeFilter::Private => region.kind == MemoryType::Private,
                    }
            })
            .map(|(index, _)| index)
            .collect();
        if self
            .selected_memory_region
            .is_some_and(|index| !visible_regions.contains(&index))
        {
            self.selected_memory_region = None;
        }
        let mut visible = self.show_memory_map;
        let mut close = false;
        let mut navigate = None;
        let mut refresh = false;
        let mut capture = None;
        widgets::dialog_window(
            context,
            localized(language, "Memory Map", "内存映射"),
            &mut visible,
            Vec2::new(1110.0, 620.0),
        )
        .id(egui::Id::new("memory_map_dialog"))
        .title_bar(false)
        .hscroll(false)
        .vscroll(false)
        .show(context, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8., 4.);
            close = widgets::tool_heading(
                ui,
                widgets::Icon::Structure,
                localized(language, "Memory Map", "内存映射"),
            );
            let short = ui.available_height() < 285. || ui.available_width() < 490.;
            let summary = if language == Language::SimplifiedChinese {
                format!(
                    "{} 个映射区域 · {} 个可读区域 · 源基址 0x{base:016X}",
                    regions.len(),
                    regions.iter().filter(|region| region.readable()).count(),
                )
            } else {
                format!(
                    "{} mapped regions · {} readable · source base 0x{base:016X}",
                    regions.len(),
                    regions.iter().filter(|region| region.readable()).count(),
                )
            };
            ui.horizontal(|ui| {
                let detail = if language == Language::SimplifiedChinese {
                    format!("PID {} · 实时 · 默认只读", view.pid)
                } else {
                    format!("PID {} · LIVE · READ-ONLY DEFAULT", view.pid)
                };
                let count = format!(
                    "PID {} · {} / {}",
                    view.pid,
                    visible_regions.len(),
                    regions.len()
                );
                widgets::section_header(ui, &count).on_hover_text(format!("{detail}\n{summary}"));
                if ui.available_width() > 520. {
                    ui.label(
                        RichText::new(localized(
                            language,
                            "LIVE · READ-ONLY DEFAULT",
                            "实时 · 默认只读",
                        ))
                        .small()
                        .weak(),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::icon_button(
                        ui,
                        widgets::Icon::Refresh,
                        "",
                        crate::ui::i18n::text(ui.ctx(), "Refresh"),
                    )
                    .clicked()
                    {
                        refresh = true;
                    }
                    let selected = self
                        .selected_memory_region
                        .and_then(|index| regions.get(index));
                    let can_snapshot = selected.is_some_and(|region| {
                        region.readable() && region.size <= view.max_snapshot_bytes
                    }) && !view.snapshot_busy;
                    if ui
                        .add_enabled(
                            can_snapshot,
                            widgets::button(crate::ui::i18n::text(ui.ctx(), "Snapshot region")),
                        )
                        .on_disabled_hover_text(crate::ui::i18n::text(
                            ui.ctx(),
                            "Select a readable region up to 256 MiB",
                        ))
                        .clicked()
                    {
                        capture = selected.cloned();
                    }
                });
            });

            let on_one_row = ui.available_width() >= 790.;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                let reserved = if on_one_row {
                    116. + if language == Language::English {
                        394.
                    } else {
                        305.
                    }
                } else {
                    116.
                };
                let input_width = (ui.available_width() - reserved).max(60.);
                let hint =
                    crate::ui::i18n::text(ui.ctx(), "Filter address, state, type, module or path");
                widgets::search_input(ui, &mut self.memory_map_filter, hint, input_width);
                let type_text = match self.memory_map_type_filter {
                    MemoryMapTypeFilter::All => localized(language, "All types", "所有类型"),
                    MemoryMapTypeFilter::Image => localized(language, "Image", "映像"),
                    MemoryMapTypeFilter::Mapped => localized(language, "Mapped", "映射"),
                    MemoryMapTypeFilter::Private => localized(language, "Private", "私有"),
                };
                let type_items = [
                    (
                        MemoryMapTypeFilter::All,
                        localized(language, "All types", "所有类型"),
                    ),
                    (
                        MemoryMapTypeFilter::Image,
                        localized(language, "Image", "映像"),
                    ),
                    (
                        MemoryMapTypeFilter::Mapped,
                        localized(language, "Mapped", "映射"),
                    ),
                    (
                        MemoryMapTypeFilter::Private,
                        localized(language, "Private", "私有"),
                    ),
                ];
                widgets::combo(
                    ui,
                    "memory_map_type",
                    localized(language, "Memory region type", "内存区域类型"),
                    &mut self.memory_map_type_filter,
                    type_text,
                    &type_items,
                    110.0,
                );
                widgets::checkbox(ui, &mut self.memory_map_readable_only, "Readable");
                widgets::checkbox(ui, &mut self.memory_map_writable_only, "Writable");
                widgets::checkbox(ui, &mut self.memory_map_executable_only, "Executable");
                widgets::checkbox(ui, &mut self.memory_map_guard_only, "Guard");
            });
            let mut table = |ui: &mut egui::Ui| {
                ui.spacing_mut().item_spacing = egui::vec2(widgets::tree_grid::COLUMN_GAP, 1.);
                let table_width = (ui.available_width()
                    - widgets::vertical_scroll_style().allocated_width())
                .max(760.0);
                let columns = memory_map_column_widths(ui, table_width);
                let id = ("memory_map", view.pid);
                widgets::fixed_table_header_scroll(ui, id, table_width, |ui| {
                    memory_map_header(ui, columns)
                });
                widgets::virtual_table_body(
                    ui,
                    id,
                    table_width,
                    26.,
                    visible_regions.len(),
                    |ui, range| {
                        for row in range {
                            let index = visible_regions[row];
                            let region = &regions[index];
                            let response = memory_map_row(
                                ui,
                                region,
                                module_for_region(&self.memory_map_modules, region),
                                columns,
                                table_width,
                                self.selected_memory_region == Some(index),
                                row % 2 == 1,
                            );
                            if response.clicked() {
                                self.selected_memory_region = Some(index);
                            }
                            if response.double_clicked() && region.start >= base {
                                self.selected_memory_region = Some(index);
                                navigate = Some(region.start - base);
                            }
                        }
                    },
                );
            };

            if short || ui.available_height() < 152. {
                table(ui);
            } else {
                // Keep the viewport stationary when selecting another row.
                let height = (ui.available_height() - 31.).max(1.);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), height),
                    egui::Sense::hover(),
                );
                widgets::fixed_card(ui, rect, "memory_map_table", table);
                let selection = self
                    .selected_memory_region
                    .and_then(|index| regions.get(index));
                ui.horizontal(|ui| {
                    if let Some(region) = selection {
                        let details = format!(
                            "{}   0x{:016X}–0x{:016X}   ·   {}   ·   {}   ·   0x{:X}",
                            crate::ui::i18n::text(ui.ctx(), "Selected"),
                            region.start,
                            region.end(),
                            format_bytes(region.size),
                            type_name(region.kind, language),
                            region.protection.0
                        );
                        let module = module_for_region(&self.memory_map_modules, region);
                        let path = module.map_or("", |m| m.path.as_str());
                        let label = if path.is_empty() {
                            details.clone()
                        } else {
                            format!("{details}    {path}")
                        };
                        ui.add(egui::Label::new(RichText::new(label).size(12.)).truncate())
                            .on_hover_text(format!(
                                "{details}\n{path}\n{}",
                                crate::ui::i18n::text(ui.ctx(), "Double-click to navigate")
                            ));
                    } else {
                        ui.add(egui::Label::new(RichText::new(&summary).small().weak()).truncate())
                            .on_hover_text(&summary);
                    }
                });
            }
        });
        self.show_memory_map = visible && !close;
        actions.refresh = refresh;
        actions.capture = capture;
        actions.navigate = navigate;
        actions
    }
}
use super::source_layout::padded_text_width;
#[derive(Debug, Clone, Copy, PartialEq)]
struct MemoryMapColumnWidths {
    start: f32,
    end: f32,
    size: f32,
    access: f32,
    state: f32,
    kind: f32,
    module: f32,
}

fn memory_map_column_widths(ui: &mut egui::Ui, available_width: f32) -> MemoryMapColumnWidths {
    let body = FontId::default();
    let monospace = FontId::monospace(ui.style().text_styles[&egui::TextStyle::Body].size);
    let address = padded_text_width(ui, "0x0000000000000000", &monospace).clamp(132.0, 168.0);
    let size = padded_text_width(ui, "Size", &body)
        .max(padded_text_width(ui, "256.0 MiB", &body))
        .clamp(72.0, 112.0);
    let access = padded_text_width(ui, "Access", &body)
        .max(padded_text_width(ui, "RWXG", &body))
        .clamp(56.0, 88.0);
    let state = padded_text_width(ui, "State", &body)
        .max(padded_text_width(ui, "Committed", &body))
        .clamp(72.0, 112.0);
    let kind = padded_text_width(ui, "Type", &body)
        .max(padded_text_width(ui, "Private", &body))
        .clamp(72.0, 112.0);
    let gaps = widgets::tree_grid::COLUMN_GAP * 6.0;
    let fixed = address * 2.0 + size + access + state + kind;
    let module_min = 96.0;
    if fixed + gaps + module_min > available_width {
        let scale = ((available_width - gaps - module_min) / fixed).max(0.0);
        let address = address * scale;
        return MemoryMapColumnWidths {
            start: address,
            end: address,
            size: size * scale,
            access: access * scale,
            state: state * scale,
            kind: kind * scale,
            module: module_min,
        };
    }
    MemoryMapColumnWidths {
        start: address,
        end: address,
        size,
        access,
        state,
        kind,
        module: available_width - fixed - gaps,
    }
}

fn memory_map_header(ui: &mut egui::Ui, columns: MemoryMapColumnWidths) {
    let lang = crate::ui::i18n::language(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = widgets::tree_grid::COLUMN_GAP;
        for (width, label, alignment) in [
            (
                columns.start,
                localized(lang, "Start", "起始地址"),
                egui::Align::Min,
            ),
            (
                columns.end,
                localized(lang, "End", "结束地址"),
                egui::Align::Min,
            ),
            (
                columns.size,
                localized(lang, "Size", "大小"),
                egui::Align::Max,
            ),
            (
                columns.access,
                localized(lang, "Access", "权限"),
                egui::Align::Center,
            ),
            (
                columns.state,
                localized(lang, "State", "状态"),
                egui::Align::Min,
            ),
            (
                columns.kind,
                localized(lang, "Type", "类型"),
                egui::Align::Min,
            ),
            (
                columns.module,
                localized(lang, "Module", "模块"),
                egui::Align::Min,
            ),
        ] {
            widgets::table_header_cell(ui, label, Vec2::new(width, 22.0), alignment);
        }
    });
}

fn module_for_region<'a>(
    modules: &'a [ModuleInfo],
    region: &MemoryRegion,
) -> Option<&'a ModuleInfo> {
    modules.iter().find(|module| {
        let end = module.base.saturating_add(module.size);
        module.base <= region.start && region.start < end
    })
}

fn memory_map_row(
    ui: &mut egui::Ui,
    region: &MemoryRegion,
    module: Option<&ModuleInfo>,
    columns: MemoryMapColumnWidths,
    width: f32,
    selected: bool,
    zebra: bool,
) -> egui::Response {
    let colors = theme::colors(ui.ctx());
    let width = width.max(ui.available_width());
    let response = widgets::tree_grid::begin_row(ui, width, 26.0, selected, zebra, colors);
    let rect = response.rect;
    if selected {
        ui.painter().rect_stroke(
            rect,
            0.,
            egui::Stroke::new(1., colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    let widths = [
        columns.start,
        columns.end,
        columns.size,
        columns.access,
        columns.state,
        columns.kind,
        columns.module,
    ];
    let offsets = widgets::tree_grid::column_offsets(&widths);
    for &x in offsets.iter().skip(1) {
        ui.painter().vline(
            rect.left() + x - widgets::tree_grid::COLUMN_GAP * 0.5,
            rect.y_range(),
            egui::Stroke::new(0.6, colors.border),
        );
    }
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let body = egui::TextStyle::Body.resolve(ui.style());
    let left = rect.left();
    let access = format!(
        "{}{}{}{}",
        if region.protection.readable() {
            "R"
        } else {
            "-"
        },
        if region.protection.writable() {
            "W"
        } else {
            "-"
        },
        if region.protection.executable() {
            "X"
        } else {
            "-"
        },
        if region.protection.guard() { "G" } else { "-" },
    );
    let language = crate::ui::i18n::language(ui.ctx());
    let cells: [(usize, String, FontId, egui::Color32, egui::Align); 7] = [
        (
            0,
            format!("0x{:016X}", region.start),
            mono.clone(),
            colors.text,
            egui::Align::Min,
        ),
        (
            1,
            format!("0x{:016X}", region.end()),
            mono,
            colors.text,
            egui::Align::Min,
        ),
        (
            2,
            format_bytes(region.size),
            body.clone(),
            colors.text,
            egui::Align::Max,
        ),
        (
            3,
            access,
            FontId::monospace(12.0),
            if region.protection.executable() {
                colors.warning
            } else if region.readable() {
                colors.success
            } else {
                colors.text_secondary
            },
            egui::Align::Center,
        ),
        (
            4,
            state_name(region.state, language),
            body.clone(),
            colors.text,
            egui::Align::Min,
        ),
        (
            5,
            type_name(region.kind, language),
            body.clone(),
            colors.text,
            egui::Align::Min,
        ),
        (
            6,
            module.map_or("", |module| module.name.as_str()).to_owned(),
            body,
            colors.text_secondary,
            egui::Align::Min,
        ),
    ];
    for (index, text, font, color, alignment) in cells {
        widgets::tree_grid::paint_cell_aligned(
            ui.painter(),
            rect,
            left + offsets[index],
            widths[index],
            &text,
            widgets::tree_grid::CellStyle {
                font,
                color,
                alignment,
            },
        );
    }
    let hint = localized(
        language,
        "Double-click to navigate the hex editor",
        "双击跳转至十六进制编辑器",
    );
    response.on_hover_text(format!(
        "0x{:016X} – 0x{:016X}\n{}\n{hint}",
        region.start,
        region.end(),
        module.map_or("", |m| m.path.as_str())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binding_invalidates_selection_only_when_source_changes() {
        let mut map = MemoryMap::default();
        let session = SessionId::new();
        map.bind_source((session, 0), Vec::new);
        map.selected_memory_region = Some(3);
        map.bind_source((session, 0), || {
            panic!("same source must not reload modules")
        });
        assert_eq!(map.selected_memory_region, Some(3));
        map.bind_source((session, 1), Vec::new);
        assert_eq!(map.selected_memory_region, None);
        map.selected_memory_region = Some(3);
        map.bind_source((SessionId::new(), 1), Vec::new);
        assert_eq!(map.selected_memory_region, None);
    }

    #[test]
    fn filtering_clears_hidden_region_selection() {
        use freeorbit_windows::{MemoryProtection, MemoryState};
        let mut map = MemoryMap {
            show_memory_map: true,
            selected_memory_region: Some(0),
            memory_map_filter: "no-match".into(),
            ..MemoryMap::default()
        };
        let regions = [MemoryRegion {
            start: 4096,
            size: 4096,
            allocation_base: 4096,
            state: MemoryState::Commit,
            protection: MemoryProtection(0x04),
            kind: MemoryType::Private,
        }];
        let context = egui::Context::default();
        context
            .run_ui(Default::default(), |ui| {
                let actions = map.show(
                    ui.ctx(),
                    MemoryMapView {
                        language: Language::English,
                        pid: 1,
                        base: 4096,
                        regions: &regions,
                        snapshot_busy: false,
                        max_snapshot_bytes: 8192,
                    },
                );
                assert!(actions.capture.is_none());
                assert!(actions.navigate.is_none());
            })
            .drop_without_applying_deltas();
        assert_eq!(map.selected_memory_region, None);
    }
    #[test]
    fn memory_map_columns_fill_the_available_width() {
        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            let narrow = memory_map_column_widths(ui, 760.0);
            let wide = memory_map_column_widths(ui, 1_080.0);
            for (columns, available) in [(narrow, 760.0), (wide, 1_080.0)] {
                let total = columns.start
                    + columns.end
                    + columns.size
                    + columns.access
                    + columns.state
                    + columns.kind
                    + columns.module
                    + widgets::tree_grid::COLUMN_GAP * 6.0;
                assert!(
                    (total - available).abs() < 0.1,
                    "memory map columns used {total} of {available} pixels"
                );
            }
            assert!(
                wide.module > narrow.module,
                "widening the memory map should grow the module column: {narrow:?} vs {wide:?}"
            );
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn memory_map_row_response_spans_the_full_table_width() {
        use freeorbit_windows::{MemoryProtection, MemoryState};

        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 600.0),
                )),
                |ui| {
                    let columns = memory_map_column_widths(ui, 900.0);
                    let width = columns.start
                        + columns.end
                        + columns.size
                        + columns.access
                        + columns.state
                        + columns.kind
                        + columns.module
                        + crate::ui::controls::tree_grid::COLUMN_GAP * 6.0;
                    let region = MemoryRegion {
                        start: 0x1000,
                        size: 0x2000,
                        allocation_base: 0x1000,
                        state: MemoryState::Commit,
                        protection: MemoryProtection(0x04),
                        kind: MemoryType::Private,
                    };
                    let response = memory_map_row(ui, &region, None, columns, width, true, false);
                    assert!(
                        (response.rect.width() - 900.0).abs() < 1.0,
                        "row should fill the bounded viewport: {}",
                        response.rect.width()
                    );
                    assert_eq!(response.rect.height(), 26.0);
                },
            );
        });
        output.drop_without_applying_deltas();
    }
}
