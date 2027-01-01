use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText};
use freeorbit_core::{ByteTool, Document, Fill};
#[cfg(test)]
mod tests;
pub(crate) struct ByteOperations {
    operand: String,
    manual_range: bool,
    range_start: String,
    range_end: String,
    error: Option<String>,
}
impl Default for ByteOperations {
    fn default() -> Self {
        Self {
            operand: "FF".into(),
            manual_range: false,
            range_start: "0x0".into(),
            range_end: "0x10".into(),
            error: None,
        }
    }
}
impl ByteOperations {
    pub(crate) fn enable_manual_preview(&mut self, enabled: bool) {
        self.manual_range = enabled;
    }
    pub(crate) fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }
    fn parse_operand(&mut self) -> Option<u8> {
        let input = self.operand.trim();
        let input = input
            .strip_prefix("0x")
            .or_else(|| input.strip_prefix("0X"))
            .unwrap_or(input);
        match u8::from_str_radix(input, 16) {
            Ok(value) => Some(value),
            Err(_) => {
                self.error = Some("Byte operand must be a hex value from 00 to FF".into());
                None
            }
        }
    }
    pub(crate) fn apply(
        &self,
        document: &mut Document,
        selection: Option<(u64, u64)>,
        tool: ByteTool,
    ) -> Result<(), String> {
        let (start, end) = if self.manual_range {
            parse_byte_tool_range(&self.range_start, &self.range_end, document.len())?
        } else {
            selection.ok_or("select a byte range or enable Manual range")?
        };
        document
            .apply_byte_tool(start..end, tool)
            .map_err(|error| error.to_string())
    }
    pub(crate) fn fill_selection(
        document: &mut Document,
        selection: Option<(u64, u64)>,
        value: u8,
    ) -> Result<(), String> {
        let (start, end) = selection.ok_or("Select a byte range before filling")?;
        document
            .apply_byte_tool(start..end, ByteTool::Fill(Fill::Constant(value)))
            .map_err(|error| error.to_string())
    }
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        selection: Option<(u64, u64)>,
    ) -> Option<ByteTool> {
        let mut action = None;
        widgets::card(ui, |ui| {
            widgets::section_header(ui, localized(language, "Byte operations", "字节操作"));
            ui.label(
                RichText::new(localized(
                    language,
                    "Apply a fill or bitwise operation to the current selection.",
                    "对当前选区执行填充或位运算。",
                ))
                .small()
                .color(theme::colors(ui.ctx()).text_secondary),
            );
            ui.add_space(6.0);
            if widgets::checkbox(
                ui,
                &mut self.manual_range,
                localized(
                    language,
                    "Manual range [start, end)",
                    "手动范围 [起点, 终点)",
                ),
            )
            .changed()
                && self.manual_range
                && let Some((start, end)) = selection
            {
                self.range_start = format!("0x{start:X}");
                self.range_end = format!("0x{end:X}");
            }
            if self.manual_range {
                egui::Grid::new("checksum_range_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        widgets::form_label(ui, localized(language, "Start", "起点"));
                        ui.add(
                            widgets::text_input(&mut self.range_start)
                                .desired_width(96.0)
                                .font(egui::TextStyle::Monospace),
                        );
                        ui.end_row();
                        widgets::form_label(ui, localized(language, "End", "终点"));
                        ui.add(
                            widgets::text_input(&mut self.range_end)
                                .desired_width(96.0)
                                .font(egui::TextStyle::Monospace),
                        );
                        ui.end_row();
                    });
            }
            ui.horizontal(|ui| {
                widgets::form_label(ui, localized(language, "Operand", "操作数"));
                ui.add(
                    widgets::text_input(&mut self.operand)
                        .desired_width(96.0)
                        .font(egui::TextStyle::Monospace),
                );
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(widgets::compact_button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Fill",
                    )))
                    .clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::Fill(Fill::Constant(value)));
                }
                if ui
                    .add(widgets::compact_button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Inc",
                    )))
                    .clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::Fill(Fill::Increment(value)));
                }
                if ui
                    .add(widgets::compact_button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Dec",
                    )))
                    .clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::Fill(Fill::Decrement(value)));
                }
                if ui.add(widgets::compact_button("XOR")).clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::Xor(value));
                }
                if ui.add(widgets::compact_button("AND")).clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::And(value));
                }
                if ui.add(widgets::compact_button("OR")).clicked()
                    && let Some(value) = self.parse_operand()
                {
                    action = Some(ByteTool::Or(value));
                }
                if ui.add(widgets::compact_button("NOT")).clicked() {
                    action = Some(ByteTool::Not);
                }
                if ui.add(widgets::compact_button("ROL 1")).clicked() {
                    action = Some(ByteTool::RotateLeft(1));
                }
                if ui
                    .add(widgets::compact_button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Swap 16",
                    )))
                    .clicked()
                {
                    action = Some(ByteTool::SwapEndianWords(2));
                }
                if ui
                    .add(widgets::compact_button(crate::ui::i18n::text(
                        ui.ctx(),
                        "Swap 32",
                    )))
                    .clicked()
                {
                    action = Some(ByteTool::SwapEndianWords(4));
                }
            });
        });
        action
    }
}
fn parse_offset(text: &str) -> Option<u64> {
    let text = text.trim();
    text.strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .map_or_else(
            || text.parse().ok(),
            |hex| u64::from_str_radix(hex, 16).ok(),
        )
}

fn parse_byte_tool_range(start: &str, end: &str, document_len: u64) -> Result<(u64, u64), String> {
    let start = parse_offset(start).ok_or_else(|| "invalid start offset".to_owned())?;
    let end = parse_offset(end).ok_or_else(|| "invalid end offset".to_owned())?;
    if start >= end {
        return Err("start must be less than end".to_owned());
    }
    if end > document_len {
        return Err(format!(
            "end 0x{end:X} exceeds document length 0x{document_len:X}"
        ));
    }
    Ok((start, end))
}
