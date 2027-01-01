//! A bounded catalog of observed type definitions; never executes source.
use crate::ui::{
    controls::wrapped_disclosure,
    i18n::{Language, localized},
};
use eframe::egui::{self, RichText};
use freeorbit_core::ScalarTypeDefinition;
use std::collections::BTreeMap;

pub(super) fn show(
    ui: &mut egui::Ui,
    types: &BTreeMap<String, ScalarTypeDefinition>,
    language: Language,
) {
    if types.is_empty() {
        return;
    }
    wrapped_disclosure(
        ui,
        "script_named_types",
        format!(
            "{} ({})",
            localized(language, "Named types", "命名类型"),
            types.len()
        ),
        types.len() <= 3,
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("script_type_rows")
                .max_height(140.0)
                .min_scrolled_height(140.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (name, definition) in types.iter().take(freeorbit_core::MAX_NAMED_TYPES) {
                        match definition {
                            ScalarTypeDefinition::Alias { target }
                            | ScalarTypeDefinition::Presented { target, .. } => {
                                row(ui, &format!("{name} → {target}"))
                            }
                            ScalarTypeDefinition::Enum { storage, members }
                            | ScalarTypeDefinition::Flags { storage, members } => {
                                let kind =
                                    if matches!(definition, ScalarTypeDefinition::Flags { .. }) {
                                        "flags"
                                    } else {
                                        "enum"
                                    };
                                wrapped_disclosure(
                                    ui,
                                    ("script_enum", name),
                                    format!("{name} : {kind} {storage} ({})", members.len()),
                                    members.len() <= 8,
                                    |ui| {
                                        for (member, value) in
                                            members.iter().take(freeorbit_core::MAX_TYPE_MEMBERS)
                                        {
                                            row(ui, &format!("${name}.{member} = {value}"));
                                        }
                                    },
                                );
                            }
                            ScalarTypeDefinition::Record { fields }
                            | ScalarTypeDefinition::Union { fields } => {
                                let kind =
                                    if matches!(definition, ScalarTypeDefinition::Union { .. }) {
                                        "union"
                                    } else {
                                        "record"
                                    };
                                wrapped_disclosure(
                                    ui,
                                    ("script_record_type", name),
                                    format!("{name} : {kind} ({})", fields.len()),
                                    fields.len() <= 8,
                                    |ui| {
                                        for field in
                                            fields.iter().take(freeorbit_core::MAX_TYPE_MEMBERS)
                                        {
                                            row(
                                                ui,
                                                &format!("{} : {}", field.name, field.type_name),
                                            );
                                        }
                                    },
                                );
                            }
                            ScalarTypeDefinition::Array { element, count } => {
                                row(ui, &format!("{name} : {element}[{count}]"));
                            }
                            ScalarTypeDefinition::Bitfield { storage, slices } => {
                                wrapped_disclosure(
                                    ui,
                                    ("script_bitfield_type", name),
                                    format!(
                                        "{name} : {} {} ({})",
                                        localized(language, "bitfield", "位域"),
                                        storage.name(),
                                        slices.len()
                                    ),
                                    slices.len() <= 8,
                                    |ui| {
                                        for slice in slices.iter().take(64) {
                                            row(
                                                ui,
                                                &format!(
                                                    "{} [{}:{}]",
                                                    slice.name,
                                                    u16::from(slice.lsb) + u16::from(slice.width)
                                                        - 1,
                                                    slice.lsb
                                                ),
                                            );
                                        }
                                    },
                                );
                            }
                        }
                    }
                });
        },
    );
}
fn row(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
}
