//! Bounded observation view shared by preview, debugger and completed scripts.
use super::{ScriptAction, ScriptTool};
use crate::ui::i18n::{Language, localized};
use eframe::egui::{self, RichText};
use freeorbit_core::{ScriptResultRange, StructureField};

impl ScriptTool {
    pub(super) fn show_structure(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
    ) -> Option<ScriptAction> {
        if self.structure.is_empty() {
            return None;
        }
        let mut action = None;
        ui.add_space(8.0);
        let header = egui::CollapsingHeader::new(localized(
            language,
            "Generated structure (read-only)",
            "生成的结构（只读）",
        ))
        .id_salt("script_generated_structure")
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("script_structure_rows")
                // Do not shrink the nested viewport just because it starts
                // below the outer scroll area's currently visible bottom.
                .min_scrolled_height(180.0)
                .max_height(180.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut rows = Vec::new();
                    flatten(&self.structure, 0, &mut rows);
                    for (field, depth) in rows {
                        ui.push_id(&field.path, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(depth.min(8) as f32 * 8.0);
                                if let Some(owner) = self.published_owner
                                    && ui
                                        .add_enabled(
                                            field.size > 0,
                                            egui::Button::new(localized(language, "Go", "跳转"))
                                                .small(),
                                        )
                                        .clicked()
                                {
                                    action = Some(ScriptAction::Navigate {
                                        owner,
                                        range: ScriptResultRange {
                                            offset: field.offset,
                                            size: field.size,
                                        },
                                    });
                                }
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{} · {} · 0x{:X} + {}",
                                                field.name, field.r#type, field.offset, field.size
                                            ))
                                            .monospace(),
                                        )
                                        .wrap(),
                                    );
                                    if !field.value.is_empty() {
                                        let escaped = serde_json::to_string(&field.value)
                                            .expect("serializable observed value");
                                        let preview: String = escaped.chars().take(120).collect();
                                        let suffix = if escaped.chars().count() > 120 {
                                            "…"
                                        } else {
                                            ""
                                        };
                                        ui.add(
                                            egui::Label::new(format!("{preview}{suffix}")).wrap(),
                                        );
                                    }
                                });
                            });
                        });
                    }
                });
        });
        if self.reveal_structure {
            header.header_response.scroll_to_me(Some(egui::Align::Min));
            self.reveal_structure = false;
        }
        action
    }
}
fn flatten<'a>(
    fields: &'a [StructureField],
    depth: usize,
    rows: &mut Vec<(&'a StructureField, usize)>,
) {
    for field in fields {
        rows.push((field, depth));
        flatten(&field.children, depth + 1, rows);
    }
}
