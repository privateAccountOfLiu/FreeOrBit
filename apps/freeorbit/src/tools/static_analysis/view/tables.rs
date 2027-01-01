use eframe::egui::{self, FontId};

use crate::ui::{controls as widgets, i18n::Language, property_table::inspector_table_row, theme};

pub(super) fn static_analysis_property_table(
    ui: &mut egui::Ui,
    language: Language,
    rows: &[(String, String)],
    stored_widths: &mut Vec<f32>,
) {
    let specs = if language == Language::SimplifiedChinese {
        [
            widgets::tree_grid::ColumnSpec {
                title: "属性",
                default_width: 180.0,
                min_width: 110.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: "值",
                default_width: 520.0,
                min_width: 180.0,
                flex: true,
            },
        ]
    } else {
        [
            widgets::tree_grid::ColumnSpec {
                title: "Field",
                default_width: 180.0,
                min_width: 110.0,
                flex: false,
            },
            widgets::tree_grid::ColumnSpec {
                title: "Value",
                default_width: 520.0,
                min_width: 180.0,
                flex: true,
            },
        ]
    };
    let widths = crate::ui::property_table::property_header(ui, &specs, stored_widths);
    for (index, (name, value)) in rows.iter().enumerate() {
        inspector_table_row(ui, &widths, index, name, value, false);
    }
}

pub(super) fn static_analysis_table(
    ui: &mut egui::Ui,
    specs: &[widgets::tree_grid::ColumnSpec],
    stored_widths: &mut Vec<f32>,
    rows: &[Vec<String>],
    maximum_height: f32,
) -> Option<usize> {
    widgets::tree_grid::ensure_widths(specs, stored_widths);
    let widths = widgets::tree_grid::resolve_widths(
        specs,
        stored_widths,
        widgets::tree_grid::body_width(ui),
    );
    widgets::tree_grid::header(ui, specs, stored_widths, &widths, None);
    let table_width = widths.iter().sum::<f32>()
        + widgets::tree_grid::COLUMN_GAP * widths.len().saturating_sub(1) as f32;
    let offsets = widgets::tree_grid::column_offsets(&widths);
    let colors = theme::colors(ui.ctx());
    let mut activated = None;
    egui::ScrollArea::vertical()
        .id_salt((
            "static_analysis_table",
            specs.first().map(|spec| spec.title),
        ))
        .max_height(maximum_height)
        .auto_shrink([false, false])
        .show_rows(
            ui,
            widgets::tree_grid::ROW_HEIGHT,
            rows.len(),
            |ui, row_range| {
                for row_index in row_range {
                    let response = widgets::tree_grid::begin_row(
                        ui,
                        table_width.max(ui.available_width()),
                        widgets::tree_grid::ROW_HEIGHT,
                        false,
                        row_index % 2 == 1,
                        colors,
                    );
                    let keyboard_activate = response.has_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if response.clicked() || keyboard_activate {
                        activated = Some(row_index);
                    }
                    for (column, width) in widths.iter().enumerate() {
                        widgets::tree_grid::paint_cell(
                            ui.painter(),
                            response.rect,
                            response.rect.left() + offsets[column],
                            *width,
                            rows[row_index]
                                .get(column)
                                .map(String::as_str)
                                .unwrap_or(""),
                            FontId::monospace(11.0),
                            if column == 0 {
                                colors.text
                            } else {
                                colors.text_secondary
                            },
                        );
                    }
                }
            },
        );
    activated
}

pub(super) fn static_section_specs(
    titles: [&'static str; 7],
) -> [widgets::tree_grid::ColumnSpec; 7] {
    [
        static_column(titles[0], 120.0, 80.0, true),
        static_column(titles[1], 112.0, 88.0, false),
        static_column(titles[2], 112.0, 88.0, false),
        static_column(titles[3], 112.0, 88.0, false),
        static_column(titles[4], 112.0, 88.0, false),
        static_column(titles[5], 72.0, 56.0, false),
        static_column(titles[6], 80.0, 64.0, false),
    ]
}

pub(super) fn static_directory_specs(
    titles: [&'static str; 5],
) -> [widgets::tree_grid::ColumnSpec; 5] {
    [
        static_column(titles[0], 64.0, 48.0, false),
        static_column(titles[1], 180.0, 110.0, true),
        static_column(titles[2], 128.0, 96.0, false),
        static_column(titles[3], 120.0, 88.0, false),
        static_column(titles[4], 104.0, 80.0, false),
    ]
}

pub(super) fn static_import_specs(
    titles: [&'static str; 5],
) -> [widgets::tree_grid::ColumnSpec; 5] {
    [
        static_column(titles[0], 180.0, 110.0, false),
        static_column(titles[1], 280.0, 150.0, true),
        static_column(titles[2], 72.0, 56.0, false),
        static_column(titles[3], 72.0, 56.0, false),
        static_column(titles[4], 120.0, 90.0, false),
    ]
}

pub(super) fn static_export_specs(
    titles: [&'static str; 5],
) -> [widgets::tree_grid::ColumnSpec; 5] {
    [
        static_column(titles[0], 260.0, 140.0, true),
        static_column(titles[1], 72.0, 56.0, false),
        static_column(titles[2], 120.0, 90.0, false),
        static_column(titles[3], 120.0, 90.0, false),
        static_column(titles[4], 220.0, 120.0, true),
    ]
}

const fn static_column(
    title: &'static str,
    default_width: f32,
    min_width: f32,
    flex: bool,
) -> widgets::tree_grid::ColumnSpec {
    widgets::tree_grid::ColumnSpec {
        title,
        default_width,
        min_width,
        flex,
    }
}
