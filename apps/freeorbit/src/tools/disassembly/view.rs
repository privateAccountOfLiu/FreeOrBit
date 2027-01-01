use super::*;
use crate::ui::{
    controls as widgets,
    i18n::{language, localized, text},
};
impl DisassemblyTool {
    /// Renders the panel content into a dock tab (or any `Ui`).
    pub(crate) fn show_inside(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let content_height = ui.available_height().max(224.0);
        widgets::panel_scroll(ui, "disassembly_panel", |ui| {
            ui.set_height(content_height);
            self.show_contents(ui)
        })
    }

    pub(super) fn show_contents(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;

        let lang = language(ui.ctx());
        let colors = crate::ui::theme::colors(ui.ctx());
        ui.spacing_mut().item_spacing.y = 3.;
        ui.horizontal_wrapped(|ui| {
            let name = architecture_name(self.architecture);
            if widgets::combo(
                ui,
                "disassembly_architecture",
                text(ui.ctx(), "Disassembly architecture"),
                &mut self.architecture,
                name,
                architecture_choices(),
                108.,
            ) {
                action = Some(Action::Refresh);
            }
            if widgets::icon_button(ui, widgets::Icon::Refresh, "", text(ui.ctx(), "Refresh"))
                .clicked()
            {
                action = Some(Action::Refresh);
            }
            if ui
                .add_enabled(
                    !self.instructions.is_empty() && !self.export_task.running(),
                    widgets::compact_button(text(ui.ctx(), "Export…")),
                )
                .clicked()
            {
                action = Some(Action::Export);
            }
            if self.task.running() || self.export_task.running() {
                ui.spinner();
            }
        });
        let mut range = format!(
            "{}  0x{:X}–0x{:X}",
            text(ui.ctx(), "File"),
            self.file_range.0,
            self.file_range.1
        );
        if let Some(address) = self.virtual_address {
            range.push_str(&format!("  ·  VA  0x{address:X}"));
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(&range)
                    .small()
                    .color(colors.text_secondary),
            )
            .truncate(),
        )
        .on_hover_text(format!(
            "{}\n{}",
            range,
            text(
                ui.ctx(),
                "Automatically follows the active cursor, selection and document revision."
            )
        ));
        if self.instructions.is_empty() {
            ui.label(
                egui::RichText::new(text(
                    ui.ctx(),
                    "No decoded instructions in the active range.",
                ))
                .small()
                .color(ui.visuals().weak_text_color()),
            );
            return action;
        }
        let compact = ui.available_width() < 620.0;
        let specs = if compact {
            vec![
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Address"),
                    default_width: 96.0,
                    min_width: 92.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Mnem."),
                    default_width: 60.0,
                    min_width: 54.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Operands"),
                    default_width: 220.0,
                    min_width: 52.0,
                    flex: true,
                },
            ]
        } else {
            vec![
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Address"),
                    default_width: 152.0,
                    min_width: 104.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "File"),
                    default_width: 92.0,
                    min_width: 64.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Bytes"),
                    default_width: 180.0,
                    min_width: 92.0,
                    flex: true,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Mnemonic"),
                    default_width: 92.0,
                    min_width: 66.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: text(ui.ctx(), "Operands"),
                    default_width: 220.0,
                    min_width: 100.0,
                    flex: true,
                },
            ]
        };
        widgets::tree_grid::ensure_widths(&specs, &mut self.column_widths);
        let widths = widgets::tree_grid::resolve_widths(
            &specs,
            &self.column_widths,
            (ui.available_width() - ui.spacing().scroll.allocated_width()).max(1.0),
        );
        widgets::tree_grid::header(ui, &specs, &mut self.column_widths, &widths, None);
        let table_width = widths.iter().sum::<f32>()
            + widgets::tree_grid::COLUMN_GAP * widths.len().saturating_sub(1) as f32;
        let offsets = widgets::tree_grid::column_offsets(&widths);
        let address_column = widgets::tree_grid::AddressColumn::measured(ui, widths[0], 1);
        let file_column = widgets::tree_grid::AddressColumn::measured(ui, widths[1], 1);
        let mnemonic_column = if compact { 1 } else { 3 };
        ui.spacing_mut().item_spacing.y = 1.;
        egui::ScrollArea::vertical()
            .id_salt("disassembly_table")
            .auto_shrink([false, false])
            .show_rows(
                ui,
                widgets::tree_grid::ROW_HEIGHT,
                self.instructions.len(),
                |ui, row_range| {
                    for index in row_range {
                        let instruction = &self.instructions[index];
                        let file_offset = self.file_offset(instruction.address);
                        let response = widgets::tree_grid::begin_row(
                            ui,
                            table_width.max(ui.available_width()),
                            widgets::tree_grid::ROW_HEIGHT,
                            false,
                            index % 2 == 1,
                            colors,
                        );
                        let row = response.rect;
                        let activated = response.clicked()
                            || (response.has_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                        if activated && let Some(offset) = file_offset {
                            action = Some(Action::Navigate(offset));
                        }
                        response.on_hover_ui(|ui| {
                            ui.monospace(format!(
                                "0x{:X}  {} {}",
                                instruction.address, instruction.mnemonic, instruction.operands
                            ));
                            let offset = file_offset
                                .map(|value| format!("0x{value:X}"))
                                .unwrap_or_else(|| "—".into());
                            ui.label(format!(
                                "{}  {offset}  ·  {}  {}",
                                text(ui.ctx(), "File"),
                                text(ui.ctx(), "Bytes"),
                                spaced_hex(&instruction.bytes)
                            ));
                            ui.weak(localized(
                                lang,
                                "Click or press Enter to navigate",
                                "单击或按 Enter 跳转到对应偏移量",
                            ));
                        });
                        let values = if compact {
                            vec![
                                address_column.format(instruction.address),
                                instruction.mnemonic.clone(),
                                instruction.operands.clone(),
                            ]
                        } else {
                            vec![
                                address_column.format(instruction.address),
                                file_offset
                                    .map(|offset| file_column.format(offset))
                                    .unwrap_or_else(|| "—".to_owned()),
                                spaced_hex(&instruction.bytes),
                                instruction.mnemonic.clone(),
                                instruction.operands.clone(),
                            ]
                        };
                        for (column, value) in values.iter().enumerate() {
                            widgets::tree_grid::paint_cell(
                                ui.painter(),
                                row,
                                row.left() + offsets[column],
                                widths[column],
                                value,
                                egui::FontId::monospace(11.0),
                                if column == mnemonic_column {
                                    colors.accent
                                } else if column == 0 || (!compact && column == 1) {
                                    colors.text_secondary
                                } else {
                                    colors.text
                                },
                            );
                        }
                    }
                },
            );
        action
    }
}
