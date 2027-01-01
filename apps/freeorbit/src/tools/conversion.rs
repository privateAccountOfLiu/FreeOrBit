use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText, Vec2};
use freeorbit_core::ByteView;
mod codec;
use codec::{CONVERSION_TYPES, ConversionType, conversion_name, convert};

const MAX_PREVIEW_BYTES: u64 = 1024 * 1024;

pub(crate) struct ConversionTool {
    visible: bool,
    kind: ConversionType,
    data: Vec<u8>,
    range: (u64, u64),
    output: String,
}

impl Default for ConversionTool {
    fn default() -> Self {
        Self {
            visible: false,
            kind: ConversionType::Utf8,
            data: Vec::new(),
            range: (0, 0),
            output: String::new(),
        }
    }
}

impl ConversionTool {
    pub(crate) fn open(
        &mut self,
        source: &impl ByteView,
        selection: Option<(u64, u64)>,
    ) -> Result<Option<String>, String> {
        let (start, end) = selection.ok_or("Nothing to convert")?;
        if start > end || end > source.len() {
            return Err("Conversion range is outside the document".into());
        }
        let requested = end - start;
        let count = requested.min(MAX_PREVIEW_BYTES);
        let data = source
            .read(start, count as usize)
            .map_err(|error| error.to_string())?;
        if data.len() != count as usize {
            return Err("Conversion source changed".into());
        }
        self.install(start, data);
        Ok((requested > count)
            .then(|| format!("Conversion preview limited to the first {MAX_PREVIEW_BYTES} bytes")))
    }

    fn install(&mut self, start: u64, data: Vec<u8>) {
        self.range = (start, start + data.len() as u64);
        self.output = convert(&data, self.kind);
        self.data = data;
        self.visible = true;
    }

    pub(crate) fn enable_ui_preview(&mut self) {
        self.install(
            0x140,
            "FreeOrBit conversion preview\n中文转换结果"
                .as_bytes()
                .to_vec(),
        );
    }

    pub(crate) fn ui(&mut self, context: &egui::Context, language: Language) {
        if !self.visible {
            return;
        }
        let mut open = self.visible;
        let old_kind = self.kind;
        widgets::fixed_footer_dialog_window(
            context,
            localized(language, "Convert Selection", "转换选区"),
            &mut open,
            Vec2::new(560.0, 420.0),
        )
        .show(context, |ui| {
            widgets::dialog_body_scroll(ui, "conversion_dialog_body", 0.0, |ui| {
            widgets::dialog_header(
                ui,
                localized(language, "Interpret selected bytes", "解析选中的字节"),
                localized(
                    language,
                    "Choose a data type to preview the selection without changing the document.",
                    "选择数据类型以预览选区；此操作不会修改文档。",
                ),
            );
            widgets::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::form_label(ui, localized(language, "Data type", "数据类型"));
                    let selected_name = conversion_name(self.kind);
                    widgets::combo(
                        ui,
                        "conversion_type",
                        localized(language, "Conversion data type", "转换数据类型"),
                        &mut self.kind,
                        selected_name,
                        CONVERSION_TYPES,
                        230.0,
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{} 0x{:X}–0x{:X} · {} {}",
                        localized(language, "Range", "范围"),
                        self.range.0,
                        self.range.1,
                        self.data.len(),
                        localized(language, "bytes", "字节")
                    ))
                    .small()
                    .color(theme::colors(ui.ctx()).text_secondary),
                );
            });
            ui.add_space(12.0);
            widgets::card(ui, |ui| {
                if old_kind != self.kind {
                    self.output = convert(&self.data, self.kind);
                }
                ui.horizontal(|ui| {
                    widgets::section_header(ui, localized(language, "RESULT", "转换结果"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(widgets::compact_button(localized(language, "Copy", "复制")))
                            .on_hover_text(localized(
                                language,
                                "Copy converted output to clipboard",
                                "将转换结果复制到剪贴板",
                            ))
                            .clicked()
                        {
                            ui.ctx().copy_text(self.output.clone());
                        }
                    });
                });
                ui.add_space(6.0);
                let output = &mut self.output;
                ui.add(
                    widgets::text_area(output)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(ui.available_width())
                        .desired_rows(6)
                        .interactive(false),
                );
            });
            });
        });
        self.visible = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    #[test]
    fn bounded_conversion_keeps_source_and_last_valid_preview() {
        let source = Document::new(Arc::new(MemorySource::new(vec![
            b'A';
            MAX_PREVIEW_BYTES as usize
                + 9
        ])));
        let mut tool = ConversionTool::default();
        assert!(
            tool.open(&source, Some((0, source.len())))
                .unwrap()
                .is_some()
        );
        assert_eq!(tool.data.len(), MAX_PREVIEW_BYTES as usize);
        assert_eq!(tool.output.len(), MAX_PREVIEW_BYTES as usize);
        assert!(
            tool.open(&source, Some((source.len(), source.len() + 1)))
                .is_err()
        );
        assert_eq!(tool.range, (0, MAX_PREVIEW_BYTES));
        assert_eq!(source.revision(), 0);
    }
}
