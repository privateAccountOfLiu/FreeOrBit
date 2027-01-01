use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, FontId, RichText};
use freeorbit_core::SessionId;
#[derive(Default)]
pub(crate) struct SearchResultsPanel {
    column_widths: Vec<f32>,
}
pub(crate) struct SearchResultsView<'a> {
    pub(crate) session: SessionId,
    pub(crate) results: &'a [u64],
    pub(crate) active_result: Option<usize>,
    pub(crate) address_base: Option<u64>,
    pub(crate) language: Language,
}
impl SearchResultsPanel {
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        view: SearchResultsView<'_>,
    ) -> Option<(usize, u64)> {
        let colors = theme::colors(ui.ctx());
        let language = view.language;

        if view.results.is_empty() {
            ui.label(
                RichText::new(localized(
                    view.language,
                    "No matches in this document",
                    "当前文档中没有匹配项",
                ))
                .small()
                .color(colors.text_secondary),
            );
            return None;
        }
        ui.label(
            RichText::new(match language {
                Language::English => format!("{} matches in this document", view.results.len()),
                Language::SimplifiedChinese => {
                    format!("当前文档中有 {} 个匹配项", view.results.len())
                }
            })
            .small()
            .color(colors.text_secondary),
        );
        ui.add_space(6.0);
        let specs = if language == Language::SimplifiedChinese {
            [
                widgets::tree_grid::ColumnSpec {
                    title: "序号",
                    default_width: 52.0,
                    min_width: 40.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "地址",
                    default_width: 180.0,
                    min_width: 100.0,
                    flex: true,
                },
            ]
        } else {
            [
                widgets::tree_grid::ColumnSpec {
                    title: "#",
                    default_width: 52.0,
                    min_width: 40.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "Address",
                    default_width: 180.0,
                    min_width: 100.0,
                    flex: true,
                },
            ]
        };
        let table = widgets::tree_grid::TableLayout::show_header(
            ui,
            &specs,
            &mut self.column_widths,
            [egui::Align::Max, egui::Align::Min],
        );
        let addresses = table.address_column(ui, 1, 16);
        let results = view.results;
        let active_result = view.active_result;
        let address_base = view.address_base;

        let mut jump = None;
        egui::ScrollArea::vertical()
            .id_salt(("search_results_table", view.session))
            .auto_shrink([false, false])
            .show_rows(
                ui,
                widgets::tree_grid::ROW_HEIGHT,
                results.len(),
                |ui, row_range| {
                    for index in row_range {
                        let offset = results[index];
                        let response = widgets::tree_grid::begin_row(
                            ui,
                            table.width.max(ui.available_width()),
                            widgets::tree_grid::ROW_HEIGHT,
                            active_result == Some(index),
                            index % 2 == 1,
                            colors,
                        );
                        let row = response.rect;
                        let activated = response.clicked()
                            || (response.has_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                        if activated {
                            jump = Some((index, offset));
                        }
                        let address =
                            address_base.map_or(offset, |base| base.saturating_add(offset));
                        let hint = localized(
                            language,
                            "Click or press Enter to navigate",
                            "单击或按 Enter 跳转",
                        );
                        response.on_hover_text(format!("0x{address:016X}\n{hint}"));
                        table.paint(
                            ui.painter(),
                            row,
                            0,
                            &(index + 1).to_string(),
                            FontId::monospace(11.0),
                            colors.text_secondary,
                        );
                        table.paint(
                            ui.painter(),
                            row,
                            1,
                            &addresses.format(address),
                            FontId::monospace(11.0),
                            colors.text,
                        );
                    }
                },
            );
        jump
    }
}
