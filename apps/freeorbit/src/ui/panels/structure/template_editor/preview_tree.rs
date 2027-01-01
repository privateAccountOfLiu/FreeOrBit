//! Read-only draft tree. Paging reuses the installed controller, never its edits.
use super::*;
use crate::ui::panels::structure::{paging, tree::push_visible};
#[cfg(test)]
mod tests;

pub(super) fn show(
    ui: &mut egui::Ui,
    language: i18n::Language,
    state: &mut StructurePanelState,
    version: Option<PreviewDocumentVersion>,
    action: &mut Option<Action>,
) {
    ui.add(egui::Label::new(egui::RichText::new(i18n::localized(language,
        "Read-only · Unloaded items are not validated.",
        "只读 · 未加载项尚未校验。"
    )).small()).wrap()).on_hover_text(i18n::localized(language,
        "Expand arrays to load pages; click a field to locate its bytes. Right-click to copy its full path/value.",
        "展开数组以按需加载，点击字段可定位字节；右键可复制完整路径和值。"));
    if let Some(page_action) = paging::controls(ui, state) {
        *action = Some(page_action);
    }
    ui.add(
        widgets::text_input(&mut state.filter)
            .hint_text(i18n::localized(
                language,
                "Filter loaded fields…",
                "筛选已加载字段…",
            ))
            .desired_width(ui.available_width()),
    );
    let height = (ui.clip_rect().bottom() - ui.cursor().top()).clamp(80.0, 320.0);
    widgets::bounded_panel_scroll(ui, "draft_preview_fields", height, |ui| {
        // These are tree rows, not form rows: keep a compact line rhythm while
        // retaining a 20-point disclosure hit target and normal wrapped text.
        ui.spacing_mut().interact_size.y = 20.0;
        ui.spacing_mut().item_spacing.y = 2.0;
        let analysis = state.analysis.as_ref().expect("draft analysis");
        let mut rows = Vec::new();
        push_visible(
            &analysis.fields,
            0,
            &state.collapsed,
            None,
            &state.filter.trim().to_lowercase(),
            &mut rows,
            (
                &analysis.paged_arrays,
                &analysis.layout_arrays,
                &analysis.record_arrays,
            ),
        );
        let mut toggles = Vec::new();
        let mut selection = None;
        for row in rows {
            let field = row.field;
            ui.push_id(&field.path, |ui| {
                let navigable = version
                    .and_then(|v| v.available_range(field.offset, field.size))
                    .is_some();
                let value = field.display_text().chars().take(120).collect::<String>();
                let extent = if field.status == FieldStatus::Deferred {
                    i18n::localized(language, "extent pending", "长度待确定").to_owned()
                } else {
                    format!("{} B", field.size)
                };
                let color = match field.status {
                    FieldStatus::Invalid => theme::colors(ui.ctx()).error,
                    FieldStatus::Truncated => theme::colors(ui.ctx()).warning,
                    FieldStatus::Complete | FieldStatus::Deferred => theme::colors(ui.ctx()).accent,
                };
                let response = ui
                    .horizontal_wrapped(|ui| {
                        ui.add_space((row.depth as f32 * 12.0).min(ui.available_width() * 0.25));
                        if row.expandable {
                            let (_, toggle) = ui
                                .allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                            if toggle.hovered() || toggle.has_focus() {
                                ui.painter().rect_filled(
                                    toggle.rect,
                                    3.0,
                                    theme::colors(ui.ctx()).hover,
                                );
                            }
                            widgets::tree_grid::paint_disclosure(
                                ui.painter(),
                                toggle.rect.center(),
                                row.open,
                                theme::colors(ui.ctx()).text_secondary,
                            );
                            toggle.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    format!(
                                        "{} {}",
                                        i18n::localized(language, "Expand/collapse", "展开/折叠"),
                                        field.name
                                    ),
                                )
                            });
                            if toggle.clicked() {
                                toggles.push(field.path.clone());
                            }
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{} · {}{} @ 0x{:X} · {extent}",
                                    field.name,
                                    value,
                                    if field.display_text().chars().count() > 120 {
                                        "…"
                                    } else {
                                        ""
                                    },
                                    field.offset
                                ))
                                .monospace()
                                .small()
                                .color(color),
                            )
                            .wrap()
                            .sense(if navigable {
                                egui::Sense::click()
                            } else {
                                egui::Sense::hover()
                            }),
                        )
                        .on_hover_text(if field.display_value.is_some() {
                            format!(
                                "{}\n{}: {}",
                                field.path,
                                i18n::localized(language, "Raw value", "原始值"),
                                field.value
                            )
                        } else {
                            field.path.clone()
                        })
                    })
                    .inner;
                if response.clicked() {
                    selection = Some(field.path.clone());
                    queue_preview_navigation(action, version, field.offset, field.size);
                }
                response.context_menu(|ui| {
                    if let Some(display) = &field.display_value
                        && ui
                            .button(i18n::localized(
                                language,
                                "Copy display value",
                                "复制显示值",
                            ))
                            .clicked()
                    {
                        ui.ctx().copy_text(display.clone());
                        ui.close();
                    }
                    if ui
                        .button(i18n::localized(language, "Copy path", "复制路径"))
                        .clicked()
                    {
                        ui.ctx().copy_text(field.path.clone());
                        ui.close();
                    }
                    if ui
                        .button(i18n::localized(language, "Copy value", "复制值"))
                        .clicked()
                    {
                        ui.ctx().copy_text(field.value.clone());
                        ui.close();
                    }
                });
                ui.add_space(2.0);
            });
        }
        render_preview_diagnostics(ui, language, analysis, version, action);
        for path in toggles {
            state.select_array(&path);
            if !state.collapsed.remove(&path) {
                state.collapsed.insert(path);
            }
        }
        if let Some(path) = selection {
            state.select_array(&path);
            state.selected_path = Some(path);
        }
    });
}
