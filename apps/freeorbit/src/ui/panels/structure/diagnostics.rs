//! Compact status and detailed diagnostics share one presentation owner.

use eframe::egui::{self, RichText};
use freeorbit_core::{DiagnosticSeverity, FieldStatus, StructureAnalysis, StructureField};

use crate::ui::{i18n, theme};

use super::{library::TemplateLibraryScan, model::StructurePanelState};

pub(super) fn summary(
    ui: &mut egui::Ui,
    state: &StructurePanelState,
    library: &TemplateLibraryScan,
) {
    let Some(analysis) = state.analysis() else {
        return;
    };
    let colors = theme::colors(ui.ctx());
    let language = i18n::language(ui.ctx());
    let (invalid, truncated) = status_counts(&analysis.fields);
    let diagnostics = analysis.diagnostics.len()
        + library.diagnostics.len()
        + usize::from(state.template_warning.is_some());
    let (label, color) = if invalid == 0 && truncated == 0 && diagnostics == 0 {
        (
            i18n::localized(language, "No diagnostics", "无诊断问题").to_owned(),
            colors.text_secondary,
        )
    } else {
        let label = match language {
            i18n::Language::English => {
                format!("{invalid} invalid · {truncated} truncated · {diagnostics} diagnostics")
            }
            i18n::Language::SimplifiedChinese => {
                format!("{invalid} 项无效 · {truncated} 项截断 · {diagnostics} 条诊断")
            }
        };
        (
            label,
            if invalid > 0 || analysis.status == FieldStatus::Invalid {
                colors.error
            } else {
                colors.warning
            },
        )
    };
    ui.add(egui::Label::new(RichText::new(label).small().color(color)).wrap())
        .on_hover_text(i18n::localized(
            language,
            "Open More… for source details and diagnostics",
            "在“更多…”中查看来源详情和诊断",
        ));
}

pub(super) fn details(
    ui: &mut egui::Ui,
    state: &StructurePanelState,
    library: &TemplateLibraryScan,
) {
    let colors = theme::colors(ui.ctx());
    if let Some(warning) = &state.template_warning {
        ui.add(egui::Label::new(RichText::new(warning).color(colors.warning)).wrap());
    }
    if let Some(analysis) = state.analysis() {
        analysis_details(ui, analysis);
    }
    if !library.diagnostics.is_empty() {
        let language = i18n::language(ui.ctx());
        ui.add(
            egui::Label::new(
                RichText::new(i18n::localized(
                    language,
                    "Template library diagnostics",
                    "模板库诊断",
                ))
                .strong(),
            )
            .wrap(),
        );
        for diagnostic in &library.diagnostics {
            ui.add(
                egui::Label::new(RichText::new(diagnostic).small().color(colors.warning)).wrap(),
            );
        }
    }
}

fn analysis_details(ui: &mut egui::Ui, analysis: &StructureAnalysis) {
    if analysis.diagnostics.is_empty() {
        return;
    }
    let colors = theme::colors(ui.ctx());
    ui.label(RichText::new(i18n::text(ui.ctx(), "Diagnostics")).strong());
    for diagnostic in analysis.diagnostics.iter().take(64) {
        let text = format!(
            "{} · 0x{:X} · {}",
            diagnostic.path, diagnostic.offset, diagnostic.message
        );
        let color = match diagnostic.severity {
            DiagnosticSeverity::Error => colors.error,
            DiagnosticSeverity::Warning => colors.warning,
        };
        ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
    }
    if analysis.diagnostics.len() > 64 {
        ui.add(egui::Label::new(i18n::text(ui.ctx(), "Additional diagnostics are hidden")).wrap());
    }
}

fn status_counts(fields: &[StructureField]) -> (usize, usize) {
    fields.iter().fold((0, 0), |(invalid, truncated), field| {
        let children = status_counts(&field.children);
        (
            invalid + children.0 + usize::from(field.status == FieldStatus::Invalid),
            truncated + children.1 + usize::from(field.status == FieldStatus::Truncated),
        )
    })
}
