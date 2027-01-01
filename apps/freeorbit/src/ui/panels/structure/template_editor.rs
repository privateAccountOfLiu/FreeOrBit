use eframe::egui::{self, RichText, Vec2};
#[cfg(test)]
use freeorbit_core::{CompiledTemplate, parse_document_with_template};
use freeorbit_core::{Document, FieldStatus, StructureAnalysis, load_template_json};

use crate::ui::{controls as widgets, i18n, theme};

use super::model::{Action, PreviewDocumentVersion, StructurePanelState};
mod preview_tree;

pub(super) fn preview_state(
    preview: crate::tools::template_workspace::TemplatePreview,
    document: &Document,
) -> StructurePanelState {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_PREVIEW: AtomicU64 = AtomicU64::new(1);
    let binding = freeorbit_core::AnalysisDocumentBinding::capture(document);
    let mut state = StructurePanelState {
        page_destination: crate::tools::structure_pages::PageDestination::Draft(
            NEXT_PREVIEW.fetch_add(1, Ordering::Relaxed),
        ),
        template: Some(std::sync::Arc::new(preview.template)),
        cached_binding: Some(binding),
        cached_revision: Some(document.revision()),
        ..Default::default()
    };
    state.reset_array_pages(&preview.analysis);
    if let Some(path) = super::paging::array_paths(&preview.analysis).next() {
        if !preview
            .analysis
            .layout_arrays
            .get(path)
            .is_some_and(|array| array.deferred)
        {
            state.collapsed.remove(path);
        }
        state.pages.selected = Some(path.clone());
    }
    state.analysis = Some(preview.analysis);
    state
}

#[cfg(test)]
pub(super) fn preview_template(
    document: &Document,
    template: &CompiledTemplate,
) -> StructureAnalysis {
    parse_document_with_template(
        document,
        template,
        crate::tools::template_workspace::PREVIEW_LIMITS,
    )
}

pub(super) fn show(
    context: &egui::Context,
    state: &mut StructurePanelState,
    document: &Document,
    action: &mut Option<Action>,
) {
    let Some(editor) = &mut state.template_editor else {
        return;
    };
    let language = i18n::language(context);
    if editor.invalidate_stale_preview(document) {
        editor.message = Some(
            i18n::localized(
                language,
                "The document or draft changed. Run Preview again for current results.",
                "文档或草稿已变化，请重新预览以获取当前结果。",
            )
            .to_owned(),
        );
    }
    let mut open = true;
    let mut close = false;
    let mut validate = false;
    let mut preview = false;
    let mut debug = false;
    let mut apply = false;
    let mut save = false;
    widgets::fixed_footer_dialog_window(
        context,
        i18n::localized(language, "Template JSON editor", "模板 JSON 编辑器"),
        &mut open,
        Vec2::new(740.0, 620.0),
    )
    .id(egui::Id::new("structure_template_json_editor"))
    .show(context, |ui| {
        widgets::dialog_body_scroll(ui, "structure_template_json_body", 72.0, |ui| {
            if editor.preview.is_none() { widgets::dialog_header(
                ui,
                i18n::localized(language, "Build a safe template", "构建安全模板"),
                i18n::localized(
                    language,
                    "Edit schema v1 JSON, validate or preview it against this document, then apply or save it.",
                    "编辑第 1 版结构 JSON，可先校验或预览当前文档的解析结果，再应用或保存。",
                ),
            ); }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(widgets::button(i18n::localized(language, "Validate", "校验")))
                    .clicked()
                {
                    validate = true;
                }
                if ui
                    .add(widgets::button(i18n::localized(language, "Preview", "预览")))
                    .on_hover_text(i18n::localized(language,
                        "Initial preview: 256 fields / 256 KiB read. Array pages load separately; the active template is unchanged.",
                        "初始预览：256 个字段 / 读取 256 KiB。数组页独立加载，不会替换当前模板。"))
                    .clicked()
                {
                    preview = true;
                }
                if ui.add(widgets::button(i18n::localized(language,"Debug…","调试…"))).clicked() {
                    debug = true;
                }
            });
            if let Some(error) = &editor.error {
                ui.add(
                    egui::Label::new(
                        RichText::new(error).color(theme::colors(context).error),
                    )
                    .wrap(),
                );
            }
            if let Some(message) = &editor.message {
                ui.add(egui::Label::new(message).wrap());
            }
            if editor.preview_pending {
                ui.add(egui::Label::new(i18n::localized(language,"Parsing draft in the background…","正在后台解析草稿…")).wrap());
            }
            if let Some(preview) = &editor.preview {
                render_preview_summary(ui, language, preview.analysis().expect("draft analysis"));
            }
            if let Some(preview) = &mut editor.preview {
                let version = editor.preview_version;
                ui.push_id(preview.page_destination, |ui| {
                    preview_tree::show(ui, language, preview, version, action);
                });
            }
            let mut changed = false;
            let has_preview = editor.preview.is_some();
            egui::CollapsingHeader::new(i18n::localized(language, "JSON source", "JSON 源码"))
                .id_salt(("template_source", has_preview))
                .default_open(!has_preview)
                .show(ui, |ui| {
                    changed = ui.add(
                        widgets::text_area(&mut editor.source)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(ui.available_width())
                            .desired_rows(if has_preview { 12 } else { 18 }),
                    ).changed();
                });
            if changed {
                editor.preview_pending = false;
                editor.error = None;
                editor.message = None;
                editor.preview = None;
                editor.preview_source = None;
                editor.preview_version = None;
                ui.ctx().request_repaint();
            }
        });
        widgets::action_bar(ui, |ui| {
            if ui
                .add(widgets::primary_action_button(
                    ui,
                    i18n::localized(language, "Apply", "应用"),
                ))
                .clicked()
            {
                apply = true;
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    i18n::localized(language, "Save as…", "另存为…"),
                ))
                .clicked()
            {
                save = true;
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    i18n::localized(language, "Cancel", "取消"),
                ))
                .clicked()
            {
                close = true;
            }
        });
    });
    if !open || close {
        state.template_editor = None;
        return;
    }
    if preview || debug {
        *action = Some(if debug {
            Action::DebugTemplate(editor.source.clone())
        } else {
            Action::PreviewTemplate(editor.source.clone())
        });
        return;
    }
    if !(validate || apply || save) {
        return;
    }
    let source = editor.source.clone();
    let template = match load_template_json(&source) {
        Ok(template) => template,
        Err(error) => {
            editor.error = Some(error.to_string());
            editor.message = None;
            editor.preview = None;
            editor.preview_version = None;
            return;
        }
    };
    editor.error = None;
    editor.message = Some(format!(
        "{}: {} ({} {})",
        i18n::localized(language, "Valid template", "模板有效"),
        template.document().name,
        template.document().fields.len(),
        i18n::localized(language, "top-level fields", "个顶层字段"),
    ));
    if apply {
        state.install_template(template, document, None);
    } else if save {
        *action = Some(Action::SaveTemplateText(source));
    }
}

fn render_preview_summary(
    ui: &mut egui::Ui,
    language: i18n::Language,
    analysis: &StructureAnalysis,
) {
    ui.separator();
    let status = match analysis.status {
        FieldStatus::Complete => i18n::localized(language, "Complete", "完整"),
        FieldStatus::Deferred => {
            i18n::localized(language, "Waiting for array index", "等待数组索引")
        }
        FieldStatus::Truncated => i18n::localized(language, "Truncated", "截断"),
        FieldStatus::Invalid => i18n::localized(language, "Invalid", "无效"),
    };
    let color = match analysis.status {
        FieldStatus::Complete => theme::colors(ui.ctx()).success,
        FieldStatus::Deferred => theme::colors(ui.ctx()).accent,
        FieldStatus::Truncated => theme::colors(ui.ctx()).warning,
        FieldStatus::Invalid => theme::colors(ui.ctx()).error,
    };
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{}: {status} · {} {}",
                i18n::localized(language, "Preview", "预览"),
                analysis.diagnostics.len(),
                i18n::localized(language, "diagnostics", "条诊断"),
            ))
            .strong()
            .color(color),
        )
        .wrap(),
    );
}

fn render_preview_diagnostics(
    ui: &mut egui::Ui,
    _language: i18n::Language,
    analysis: &StructureAnalysis,
    version: Option<PreviewDocumentVersion>,
    action: &mut Option<Action>,
) {
    for diagnostic in &analysis.diagnostics {
        let navigable = version
            .and_then(|version| version.available_range(diagnostic.offset, 1))
            .is_some();
        let response = ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "{}{} @ 0x{:X}: {}",
                    if navigable { "↗ " } else { "" },
                    diagnostic.path,
                    diagnostic.offset,
                    diagnostic.message,
                ))
                .color(theme::colors(ui.ctx()).warning),
            )
            .wrap()
            .sense(if navigable {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            }),
        );
        if response.clicked() {
            queue_preview_navigation(action, version, diagnostic.offset, 1);
        }
    }
}

fn queue_preview_navigation(
    action: &mut Option<Action>,
    version: Option<PreviewDocumentVersion>,
    offset: u64,
    size: u64,
) {
    if let Some(version) = version
        && let Some((offset, size)) = version.available_range(offset, size)
    {
        *action = Some(Action::NavigatePreviewRange {
            offset,
            size,
            version,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use freeorbit_core::MemorySource;

    use super::*;

    #[test]
    fn preview_with_long_paths_and_values_wraps_in_a_narrow_editor() {
        let long_id = "x".repeat(120);
        let json = format!(
            r#"{{"schema_version":1,"id":"preview.long","name":"Long","fields":[{{"id":"{long_id}","name":"Long","at":0,"kind":{{"type":"bytes","length":256,"display":"hex"}}}}]}}"#
        );
        let template = load_template_json(&json).unwrap();
        let document = Document::new(Arc::new(MemorySource::new(vec![0xAB; 256])));
        let preview = preview_template(&document, &template);
        let mut state = preview_state(
            crate::tools::template_workspace::TemplatePreview {
                template,
                analysis: preview.clone(),
            },
            &document,
        );
        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            ui.set_width(240.0);
            render_preview_summary(ui, i18n::Language::English, &preview);
            let mut action = None;
            preview_tree::show(ui, i18n::Language::English, &mut state, None, &mut action);
            assert!(ui.min_rect().width() <= 240.5);
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn preview_navigation_requires_a_current_version_and_nonempty_range() {
        let document = Document::new(Arc::new(MemorySource::new(vec![0; 4])));
        let version = PreviewDocumentVersion::capture(&document);
        let mut action = None;
        queue_preview_navigation(&mut action, None, 1, 2);
        assert!(action.is_none());
        queue_preview_navigation(&mut action, Some(version), 1, 0);
        assert!(action.is_none());
        queue_preview_navigation(&mut action, Some(version), 1, 2);
        assert_eq!(
            action,
            Some(Action::NavigatePreviewRange {
                offset: 1,
                size: 2,
                version,
            })
        );
        queue_preview_navigation(&mut action, Some(version), 3, 10);
        assert_eq!(
            action,
            Some(Action::NavigatePreviewRange {
                offset: 3,
                size: 1,
                version,
            })
        );
        action = None;
        queue_preview_navigation(&mut action, Some(version), 4, 1);
        assert!(action.is_none());
    }
}
