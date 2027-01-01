use eframe::egui::{self, RichText};
use freeorbit_core::BytesDisplay;

use crate::ui::{controls as widgets, theme};

use super::model::{Action, FieldInfo, StructurePanelState};

pub(super) fn scalar_edit_window(
    context: &egui::Context,
    state: &mut StructurePanelState,
    action: &mut Option<Action>,
) {
    let Some(edit) = &mut state.scalar_edit else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    widgets::fixed_footer_dialog_window(
        context,
        crate::ui::i18n::text(context, "Edit Structure Field"),
        &mut open,
        egui::vec2(420.0, 320.0),
    )
    .id(egui::Id::new("structure_scalar_edit_dialog_v2"))
    .show(context, |ui| {
        let response =
            widgets::dialog_body_scroll(ui, "structure_scalar_edit_body", 56.0, |ui| {
                let encoded_text = matches!(
                    edit.field.display,
                    Some(BytesDisplay::Utf8 | BytesDisplay::Utf16le)
                );
                if edit.field.bit_slice.is_none() && !encoded_text {
                    widgets::dialog_header(
                        ui,
                        crate::ui::i18n::text(context, "Edit field value"),
                        crate::ui::i18n::text(context, "Enter a replacement value for this field. The document is updated only after you confirm."),
                    );
                }
                let response = widgets::card_frame(ui)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&edit.field.path).monospace().strong(),
                            )
                            .wrap(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} · offset 0x{:X} · {} bytes",
                                edit.field.r#type, edit.field.offset, edit.field.size
                            ))
                            .small()
                            .color(theme::colors(context).text_secondary),
                        );
                        if edit.field.bit_slice.is_some() {
                            ui.add(
                                egui::Label::new(
                                    crate::ui::i18n::text(
                                        context,
                                        "Only this bit slice changes; neighboring bits are preserved.",
                                    ),
                                )
                                .wrap(),
                            );
                        }
                        if encoded_text {
                            ui.add(
                                egui::Label::new(crate::ui::i18n::text(
                                    context,
                                    "Encoded text must use exactly the field's byte length; escapes are supported.",
                                ))
                                .wrap(),
                            );
                        }
                        ui.add_space(8.0);
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Replacement value"));
                        ui.add(
                            widgets::text_input(&mut edit.value)
                                .desired_width(f32::INFINITY)
                                .hint_text(crate::ui::i18n::text(context, edit_hint(&edit.field))),
                        )
                    })
                    .inner;
                if let Some(error) = &edit.error {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(error).color(theme::colors(context).error),
                        )
                        .wrap(),
                    );
                }
                response
            });
        widgets::action_bar(ui, |ui| {
            let save = ui
                .add(widgets::primary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Write Field")))
                .clicked()
                || response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if save {
                *action = Some(if let Some(range) = edit.field.bit_slice {
                    Action::WriteBitSlice {
                        path: edit.field.path.clone(),
                        offset: edit.field.offset,
                        range,
                        value: edit.value.clone(),
                    }
                } else if let Some(dtype) = edit.field.dtype {
                    Action::WriteScalar {
                        path: edit.field.path.clone(),
                        offset: edit.field.offset,
                        dtype,
                        value: edit.value.clone(),
                    }
                } else {
                    Action::WriteBytes {
                        path: edit.field.path.clone(),
                        offset: edit.field.offset,
                        size: edit.field.size,
                        display: edit
                            .field
                            .display
                            .expect("bytes edit requires display mode"),
                        value: edit.value.clone(),
                    }
                });
            }
            if ui
                .add(widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel")))
                .clicked()
            {
                cancel = true;
            }
        });
    });
    if cancel || !open {
        state.scalar_edit = None;
    }
}

pub(super) fn edit_hint(field: &FieldInfo) -> &'static str {
    if field.bit_slice.is_some() {
        return "Decimal or 0x-prefixed unsigned integer";
    }
    match field.display {
        Some(BytesDisplay::Hex) => "Hex bytes, e.g. DE AD BE EF",
        Some(BytesDisplay::Ascii) => "ASCII text with the exact field length",
        Some(BytesDisplay::Utf8) => "UTF-8 text; exact byte length; use \\n and \\u{HEX} escapes",
        Some(BytesDisplay::Utf16le) => {
            "UTF-16LE text; exact byte length; use \\n and \\u{HEX} escapes"
        }
        None => "Decimal or 0x-prefixed integer; decimal float",
    }
}
