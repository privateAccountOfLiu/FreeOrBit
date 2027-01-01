//! Shared bounded value presentation for final results and selected debug frames.
use eframe::egui::{self, RichText};
use freeorbit_core::ScriptValue;
use std::collections::BTreeMap;

pub(super) fn count(
    values: &BTreeMap<String, ScriptValue>,
    legacy: &BTreeMap<String, u64>,
) -> usize {
    values.len()
        + legacy
            .keys()
            .filter(|name| !values.contains_key(*name))
            .count()
}
pub(super) fn show(
    ui: &mut egui::Ui,
    values: &BTreeMap<String, ScriptValue>,
    legacy: &BTreeMap<String, u64>,
    salt: &'static str,
    height: f32,
) {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(height)
        .min_scrolled_height(if count(values, legacy) == 0 {
            0.0
        } else {
            height.min(100.0)
        })
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (name, value) in values {
                row(ui, name, value);
            }
            for (name, value) in legacy {
                if !values.contains_key(name) {
                    row(ui, name, &ScriptValue::from(*value));
                }
            }
        });
}
fn row(ui: &mut egui::Ui, name: &str, value: &ScriptValue) {
    if matches!(
        value,
        ScriptValue::Array { .. } | ScriptValue::Record { .. }
    ) {
        ui.push_id(name, |ui| super::composite_view::show(ui, name, value));
        return;
    }
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{name} : {} = {}",
                value.type_name(),
                value.preview(120)
            ))
            .monospace(),
        )
        .wrap(),
    );
}
