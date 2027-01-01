use super::{OrfStatus, OrfTool};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
    windows::orf::{orf_offset_chart, orf_scalar_type_name},
};
use eframe::egui::{self, FontId, RichText, Sense, Vec2};
use freeorbit_core::{OrfScalarType, SessionId, format_bytes};

pub(crate) struct OrfView<'a> {
    pub(crate) session_id: SessionId,
    pub(crate) name: &'a str,
    pub(crate) cursor: u64,
    pub(crate) result_is_current: bool,
    pub(crate) language: Language,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct OrfActions {
    pub(crate) scan: bool,
    pub(crate) cancel: bool,
    pub(crate) close: bool,
    pub(crate) navigate: Option<u64>,
}

impl OrfTool {
    pub(crate) fn show(&mut self, context: &egui::Context, view: &OrfView<'_>) -> OrfActions {
        let language = view.language;
        let mut actions = OrfActions::default();
        if !self.visible {
            return actions;
        }
        if self.status == OrfStatus::Scanning {
            context.request_repaint();
        }
        let mut open = self.visible;
        let title = localized(
            language,
            "ORF / Sliding-window parser",
            "ORF / 滑动窗口解析器",
        );
        widgets::dialog_window(context, title, &mut open, Vec2::new(1040.0, 768.0))
            .title_bar(false)
            .hscroll(false)
            .vscroll(false)
            .show(context, |ui| {
                actions.close = widgets::tool_heading(ui, widgets::Icon::Orf, title);
                widgets::panel_scroll(ui, ("orf_window_content", view.session_id), |ui| {
                    self.scan_settings(ui, view, &mut actions);
                    ui.add_space(4.);
                    self.result_panes(ui, view, &mut actions);
                });
            });
        actions.close |= !open;
        self.visible = !actions.close;
        actions
    }

    fn scan_settings(&mut self, ui: &mut egui::Ui, view: &OrfView<'_>, actions: &mut OrfActions) {
        let language = view.language;
        if self.result_owner.is_some() && !view.result_is_current {
            widgets::danger_banner(
                ui,
                localized(language, "Results are out of date", "结果已过期"),
                localized(
                    language,
                    "The bound document changed. Scan again before navigating results.",
                    "绑定文档已变化，请重新扫描后再跳转结果。",
                ),
            );
        }
        if self.status == OrfStatus::Scanning
            && let Some((completed, total)) = self.progress
        {
            let fraction = if total == 0 {
                0.0
            } else {
                completed as f32 / total as f32
            };
            ui.add(
                egui::ProgressBar::new(fraction)
                    .show_percentage()
                    .text(format!(
                        "{} / {}",
                        format_bytes(completed),
                        format_bytes(total)
                    )),
            );
        }

        widgets::card(ui, |ui| {
            let id = ui.make_persistent_id("orf_filter_disclosure");
            let mut filters = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            ui.horizontal_wrapped(|ui| {
                let type_name = orf_scalar_type_name(self.scalar_type);

                widgets::form_label(ui, localized(language, "Data type", "数据类型"));
                widgets::combo(
                    ui,
                    "orf_scalar_type",
                    localized(language, "ORF scalar type", "ORF 标量类型"),
                    &mut self.scalar_type,
                    type_name,
                    &[
                        (OrfScalarType::I8, "i8"),
                        (OrfScalarType::U8, "u8"),
                        (OrfScalarType::I16Le, "i16le"),
                        (OrfScalarType::U16Le, "u16le"),
                        (OrfScalarType::I32Le, "i32le"),
                        (OrfScalarType::U32Le, "u32le"),
                        (OrfScalarType::I64Le, "i64le"),
                        (OrfScalarType::U64Le, "u64le"),
                        (OrfScalarType::F32Le, "f32le"),
                        (OrfScalarType::F64Le, "f64le"),
                    ],
                    100.0,
                );
                widgets::checkbox(
                    ui,
                    &mut self.selection_only,
                    localized(language, "Selection only", "仅扫描选区"),
                );

                let active_filters = usize::from(!self.minimum.trim().is_empty())
                    + usize::from(!self.maximum.trim().is_empty())
                    + usize::from(!self.exclusions.trim().is_empty())
                    + usize::from(!self.value_search.trim().is_empty())
                    + usize::from(self.whole_word)
                    + usize::from(self.scalar_type.is_float() && self.decimal_filter);

                let filter_title = format!(
                    "{} · {} {}",
                    localized(language, "Filters", "筛选条件"),
                    active_filters,
                    localized(language, "active", "项已启用")
                );

                let disclosure =
                    ui.selectable_label(filters.is_open(), format!("     {filter_title}"));
                widgets::tree_grid::paint_disclosure(
                    ui.painter(),
                    disclosure.rect.left_center() + egui::vec2(10., 0.),
                    filters.is_open(),
                    theme::colors(ui.ctx()).text_secondary,
                );
                if disclosure.clicked() {
                    filters.toggle(ui);
                }
                let scanning = self.status == OrfStatus::Scanning;
                let mut action = |ui: &mut egui::Ui| {
                    if scanning {
                        actions.cancel = ui
                            .add(widgets::secondary_action_button(
                                ui,
                                localized(language, "Cancel", "取消"),
                            ))
                            .clicked();
                        ui.spinner();
                    } else {
                        actions.scan = ui
                            .add(widgets::primary_action_button(
                                ui,
                                localized(language, "Start Scan", "开始扫描"),
                            ))
                            .clicked();
                    }
                };
                if ui.available_width() > 150. {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        &mut action,
                    );
                } else {
                    action(ui);
                }
            });
            filters.show_body_unindented(ui, |ui| {
                ui.add_space(4.);
                if ui.available_width() >= 700.0 {
                    ui.columns(2, |columns| {
                        self.value_range_parameters_ui(language, &mut columns[0]);
                        self.matching_parameters_ui(language, &mut columns[1]);
                    });
                } else {
                    self.value_range_parameters_ui(language, ui);
                    ui.add_space(10.0);
                    self.matching_parameters_ui(language, ui);
                }
            });
            let scope = if self.selection_only {
                localized(language, "Selection", "选区")
            } else {
                localized(language, "Whole document", "整个文档")
            };
            let summary = format!(
                "{} · {} · {}",
                view.name,
                scope,
                localized(
                    language,
                    "Streaming reads · Up to 50,000 results",
                    "分块流式读取 · 最多 50,000 条结果"
                )
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&summary)
                        .small()
                        .color(theme::colors(ui.ctx()).text_secondary),
                )
                .truncate(),
            )
            .on_hover_text(summary);
        });
    }

    fn result_panes(&mut self, ui: &mut egui::Ui, view: &OrfView<'_>, actions: &mut OrfActions) {
        let language = view.language;
        let stacked = ui.available_width() < 720.;
        let work_size = egui::vec2(ui.available_width(), if stacked { 1040.0 } else { 620.0 });
        let (work_rect, _) = ui.allocate_exact_size(work_size, Sense::hover());
        let row_gap = 12.0_f32.min(work_rect.height());
        let footer_height = 42.0_f32.min((work_rect.height() - row_gap).max(0.0));
        let pane_height = (work_rect.height() - row_gap - footer_height).max(0.0);
        let pane_rect =
            egui::Rect::from_min_size(work_rect.min, Vec2::new(work_rect.width(), pane_height));
        let footer_rect = egui::Rect::from_min_max(
            egui::pos2(work_rect.left(), pane_rect.bottom() + row_gap),
            work_rect.max,
        );
        let pane_gap = 12.0_f32.min(pane_rect.width());
        let (results_rect, chart_rect) = if stacked {
            let split = pane_rect.top() + (pane_rect.height() - pane_gap) * 0.58;
            (
                egui::Rect::from_min_max(pane_rect.min, egui::pos2(pane_rect.right(), split)),
                egui::Rect::from_min_max(
                    egui::pos2(pane_rect.left(), split + pane_gap),
                    pane_rect.max,
                ),
            )
        } else {
            let split = pane_rect.left() + (pane_rect.width() - pane_gap) * 0.54;
            (
                egui::Rect::from_min_max(pane_rect.min, egui::pos2(split, pane_rect.bottom())),
                egui::Rect::from_min_max(
                    egui::pos2(split + pane_gap, pane_rect.top()),
                    pane_rect.max,
                ),
            )
        };
        widgets::fixed_card(ui, results_rect, "orf_results_card", |ui| {
            widgets::section_header(ui, localized(language, "SCAN RESULTS", "扫描结果"));
            actions.navigate = self.results_ui(ui, view);
        });
        widgets::fixed_card(ui, chart_rect, "orf_chart_card", |ui| {
            widgets::section_header(ui, localized(language, "OFFSET DISTRIBUTION", "偏移分布"))
                .on_hover_text(localized(
                    language,
                    "Frequency by document offset",
                    "按文档偏移统计出现频率",
                ));
            orf_offset_chart(ui, &self.bins, language);
        });
        widgets::fixed_card(ui, footer_rect, "orf_status_card", |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(orf_status_text(
                    language,
                    self.status,
                    self.results.len(),
                    self.truncated,
                    self.cancelled,
                ));
            });
        });
    }

    fn value_range_parameters_ui(&mut self, language: Language, ui: &mut egui::Ui) {
        widgets::section_header(ui, localized(language, "VALUE RANGE", "数值范围"));
        ui.columns(2, |columns| {
            widgets::form_label(&mut columns[0], localized(language, "Minimum", "最小值"));
            let width = columns[0].available_width();
            columns[0].add(
                widgets::text_input(&mut self.minimum)
                    .desired_width(width)
                    .hint_text(localized(language, "Optional lower bound…", "可选下限…")),
            );
            widgets::form_label(&mut columns[1], localized(language, "Maximum", "最大值"));
            let width = columns[1].available_width();
            columns[1].add(
                widgets::text_input(&mut self.maximum)
                    .desired_width(width)
                    .hint_text(localized(language, "Optional upper bound…", "可选上限…")),
            );
        });
        ui.add_space(6.0);
        widgets::form_label(ui, localized(language, "Exclude ranges", "排除范围"));
        ui.add(
            widgets::text_input(&mut self.exclusions)
                .desired_width(ui.available_width())
                .hint_text(localized(
                    language,
                    "For example: 0..10, 100..200…",
                    "例如：0..10, 100..200…",
                )),
        );
    }

    fn matching_parameters_ui(&mut self, language: Language, ui: &mut egui::Ui) {
        widgets::section_header(ui, localized(language, "MATCHING", "匹配规则"));
        widgets::form_label(ui, localized(language, "Value contains", "数值包含"));
        ui.add(
            widgets::text_input(&mut self.value_search)
                .desired_width(ui.available_width())
                .hint_text(localized(
                    language,
                    "Optional text or number…",
                    "可选文本或数字…",
                )),
        );
        ui.add_space(6.0);
        widgets::checkbox(
            ui,
            &mut self.whole_word,
            localized(language, "Match whole word", "全词匹配"),
        );

        let is_float = self.scalar_type.is_float();
        ui.add_enabled_ui(is_float, |ui| {
            widgets::checkbox(
                ui,
                &mut self.decimal_filter,
                localized(language, "Filter decimal places", "筛选小数位数"),
            );
        });
        if is_float && self.decimal_filter {
            ui.horizontal_wrapped(|ui| {
                widgets::form_label(ui, localized(language, "Decimal places", "小数位数"));
                ui.add(egui::DragValue::new(&mut self.decimal_minimum).range(0..=20));
                ui.label(localized(language, "to", "至"));
                ui.add(egui::DragValue::new(&mut self.decimal_maximum).range(0..=20));
            });
        } else if !is_float {
            ui.label(
                RichText::new(localized(
                    language,
                    "Decimal-place filtering is available for f32le and f64le.",
                    "小数位筛选仅适用于 f32le 与 f64le。",
                ))
                .small()
                .color(theme::colors(ui.ctx()).text_secondary),
            );
        }
    }

    fn results_ui(&mut self, ui: &mut egui::Ui, view: &OrfView<'_>) -> Option<u64> {
        let language = view.language;
        if self.results.is_empty() {
            ui.label(
                RichText::new(localized(
                    language,
                    "No ORF results match the current parameters.",
                    "没有符合当前参数的 ORF 结果。",
                ))
                .small()
                .color(theme::colors(ui.ctx()).text_secondary),
            );
            return None;
        }
        let mut navigate = None;
        let specs = [
            widgets::tree_grid::ColumnSpec {
                title: localized(language, "Phase", "相位"),
                default_width: 52.0,
                min_width: 40.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: localized(language, "Offset", "偏移量"),
                default_width: 118.0,
                min_width: 82.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: localized(language, "Raw bytes", "原始字节"),
                default_width: 170.0,
                min_width: 92.0,
                flex: true,
            },
            widgets::tree_grid::ColumnSpec {
                title: localized(language, "Parsed value", "解析值"),
                default_width: 180.0,
                min_width: 92.0,
                flex: true,
            },
        ];
        ui.spacing_mut().item_spacing.y = 1.;
        let table = widgets::tree_grid::TableLayout::show_header(
            ui,
            &specs,
            &mut self.column_widths,
            [
                egui::Align::Max,
                egui::Align::Min,
                egui::Align::Min,
                egui::Align::Max,
            ],
        );

        let colors = theme::colors(ui.ctx());
        let offsets = table.address_column(ui, 1, 1);
        let cursor = view.cursor;
        egui::ScrollArea::vertical()
            .id_salt("orf_results")
            .auto_shrink([false, false])
            .show_rows(
                ui,
                widgets::tree_grid::ROW_HEIGHT,
                self.results.len(),
                |ui, row_range| {
                    for index in row_range {
                        let item = &self.results[index];
                        let selected = view.result_is_current
                            && item.offset <= cursor
                            && cursor < item.offset.saturating_add(item.bytes.len() as u64);
                        let response = widgets::tree_grid::begin_row(
                            ui,
                            table.width.max(ui.available_width()),
                            widgets::tree_grid::ROW_HEIGHT,
                            selected,
                            index % 2 == 1,
                            colors,
                        );
                        let row = response.rect;
                        let activated = response.clicked()
                            || (response.has_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                        if activated && view.result_is_current {
                            navigate = Some(item.offset);
                        }
                        if response.secondary_clicked() {
                            ui.ctx().copy_text(item.display.clone());
                        }
                        response.on_hover_ui(|ui| {
                            ui.monospace(format!("0x{:X}  ·  {}", item.offset, item.hex));
                            ui.label(egui::RichText::new(&item.display).monospace().strong());
                            ui.weak(localized(
                                language,
                                "Click or press Enter to navigate · Right-click to copy value",
                                "单击或按 Enter 跳转 · 右键复制解析值",
                            ));
                        });
                        let values = [
                            item.phase.to_string(),
                            offsets.format(item.offset),
                            item.hex.clone(),
                            item.display.clone(),
                        ];
                        for (column, value) in values.iter().enumerate() {
                            table.paint(
                                ui.painter(),
                                row,
                                column,
                                value,
                                FontId::monospace(11.0),
                                if column < 2 {
                                    colors.text_secondary
                                } else {
                                    colors.text
                                },
                            );
                        }
                    }
                },
            );
        navigate
    }
}

fn orf_status_text(
    language: Language,
    status: OrfStatus,
    count: usize,
    truncated: bool,
    cancelled: bool,
) -> String {
    match status {
        OrfStatus::Idle => localized(language, "Ready to scan", "准备扫描").to_owned(),
        OrfStatus::Scanning => localized(language, "Scanning…", "正在扫描…").to_owned(),
        OrfStatus::Complete => {
            let mut text = format!("{}: {count}", localized(language, "Matches", "匹配结果"));
            if truncated {
                text.push_str(localized(
                    language,
                    " · Result limit reached",
                    " · 已达到结果上限",
                ));
            }
            if cancelled {
                text.push_str(localized(language, " · Cancelled", " · 已取消"));
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{JobManager, JobOwner, OrfMatch, OrfValue};

    #[test]
    fn compact_window_scroll_reaches_distribution_and_keeps_title_visible() {
        let ctx = egui::Context::default();
        let mut tool = OrfTool::default();
        let jobs = JobManager::new(1, 1);
        let view = OrfView {
            session_id: SessionId::new(),
            name: "sample.bin",
            cursor: 0,
            result_is_current: false,
            language: Language::English,
        };
        tool.open(view.session_id, &jobs);
        let mut draw = |events| {
            let frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(760., 600.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let actions = tool.show(ui.ctx(), &view);
                    assert_eq!(actions, OrfActions::default());
                },
            );
            let visible = frame
                .shapes
                .iter()
                .filter_map(|item| {
                    if let egui::epaint::Shape::Text(t) = &item.shape
                        && item.clip_rect.contains(t.pos + t.galley.size() * 0.5)
                    {
                        Some(t.galley.text().to_owned())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            frame.drop_without_applying_deltas();
            visible
        };
        for _ in 0..4 {
            draw(vec![]);
        }
        let before = draw(vec![egui::Event::PointerMoved(egui::pos2(340., 310.))]);
        assert!(before.iter().any(|v| v == "SCAN RESULTS"), "{before:?}");
        assert!(!before.iter().any(|v| v == "OFFSET DISTRIBUTION"));
        draw(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., -640.),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }]);
        for _ in 0..48 {
            draw(vec![]);
        }
        let after = draw(vec![]);
        assert!(
            after.iter().any(|v| v == "OFFSET DISTRIBUTION"),
            "{after:?}"
        );
        assert!(after.iter().any(|v| v.starts_with("ORF /")));
    }

    #[test]
    fn long_numeric_results_do_not_expand_a_narrow_table() {
        for language in [Language::English, Language::SimplifiedChinese] {
            let jobs = JobManager::new(1, 1);
            let owner = JobOwner {
                session_id: SessionId::new(),
                revision: 0,
                source_generation: 0,
            };
            let mut tool = OrfTool::default();
            tool.preview_results(
                OrfScalarType::F64Le,
                vec![OrfMatch {
                    phase: 0,
                    offset: 0,
                    bytes: vec![0; 8],
                    hex: "AB".repeat(8),
                    value: OrfValue::Float(1e300),
                    display: "1234567890".repeat(32),
                }],
                owner,
                &jobs,
            );
            let view = OrfView {
                session_id: owner.session_id,
                name: "long-name",
                cursor: 0,
                result_is_current: false,
                language,
            };
            let context = egui::Context::default();
            let output = context.run_ui(Default::default(), |ui| {
                let panel = ui.scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(260.0, 300.0),
                    )),
                    |ui| {
                        assert_eq!(tool.results_ui(ui, &view), None);
                    },
                );
                assert!(
                    panel.response.rect.width() <= 260.1,
                    "{:?}",
                    panel.response.rect
                );
            });
            output.drop_without_applying_deltas();
        }
    }
}
