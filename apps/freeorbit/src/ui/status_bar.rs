use super::{
    i18n::{Language, Text as UiText, localized, tr},
    theme,
};
use crate::{document_tab::DocumentTab, persistence::ByteOrderPreference};
use eframe::egui::{self, RichText, Stroke};
use freeorbit_core::format_bytes;

pub(crate) struct StatusOptions {
    pub(crate) language: Language,
    pub(crate) byte_order: ByteOrderPreference,
    pub(crate) administrator: bool,
    pub(crate) debug_privilege_enabled: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct StatusBarAction {
    pub(crate) toggle_insert: bool,
    pub(crate) focus_goto: bool,
    pub(crate) toggle_byte_order: bool,
    pub(crate) open_convert: bool,
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    tab: &DocumentTab,
    options: StatusOptions,
) -> StatusBarAction {
    let StatusOptions {
        language,
        byte_order,
        administrator,
        debug_privilege_enabled,
    } = options;
    let mut action = StatusBarAction::default();
    let context = ui.ctx().clone();
    let context = &context;
    let colors = theme::colors(context);
    egui::Panel::bottom("status")
        .frame(
            egui::Frame::new()
                .fill(colors.layer)
                .stroke(Stroke::new(1.0_f32, colors.border))
                .inner_margin(egui::Margin::symmetric(10, 2)),
        )
        .show(ui, |ui| {
            let width = ui.available_width();
            let narrow = width < 610.0;
            let compact = width < 920.0;
            let cursor = tab.view.cursor;
            let address = tab.display_address(cursor);
            let len = tab.selection_len();
            let size = format_bytes(tab.document.len());
            let insert = tab.view.insert_mode;
            let endian = match byte_order {
                ByteOrderPreference::Little => "LE",
                ByteOrderPreference::Big => "BE",
            };
            let role = if administrator {
                UiText::Administrator
            } else {
                UiText::StandardUser
            };
            let user = if !compact {
                tr(language, role)
            } else if administrator {
                localized(language, "ADMIN", "管理员")
            } else {
                localized(language, "USER", "用户")
            };
            let privilege = if debug_privilege_enabled {
                " + SeDebug"
            } else {
                ""
            };
            let source = if let Some(process) = &tab.process_source {
                Some(format!(
                    "PID {} · {}",
                    process.pid(),
                    tr(language, UiText::ReadOnly)
                ))
            } else {
                tab.raw_device_source.as_ref().map(|device| {
                    let sector = u64::from(device.geometry().bytes_per_sector.max(1));
                    let block = device.base_offset().saturating_add(cursor) / sector;
                    format!("LBA {block} · {}", tr(language, UiText::ReadOnly))
                })
            };
            let details = format!(
                "UTF-8 · {endian} · 64-bit · {}{privilege}",
                tr(language, role)
            );
            let label = |s: String| RichText::new(s).monospace().size(12.);
            ui.spacing_mut().item_spacing.x = if narrow { 3. } else { 6. };
            ui.spacing_mut().interact_size.y = 24.;
            ui.spacing_mut().button_padding = egui::vec2(5., 2.);
            ui.horizontal(|ui| {
                let prefix = if tab.process_source.is_some() {
                    "VA  "
                } else if compact {
                    ""
                } else {
                    localized(language, "Offset  ", "偏移  ")
                };
                let addr = ui
                    .add(
                        egui::Button::new(
                            label(format!("{prefix}0x{address:016X}")).color(colors.accent),
                        )
                        .frame(false),
                    )
                    .on_hover_text(localized(
                        language,
                        "Go to address (Ctrl+G) · Right-click to copy",
                        "点击跳转到地址 (Ctrl+G) · 右键复制地址",
                    ));
                action.focus_goto = addr.clicked();
                if addr.secondary_clicked() {
                    context.copy_text(format!("0x{address:016X}"));
                }
                ui.separator();
                let selection = if narrow && len > 99999 {
                    format_bytes(len)
                } else {
                    len.to_string()
                };
                let sel = ui
                    .add(
                        egui::Button::new(label(format!(
                            "{} {selection}",
                            localized(language, "SEL", "选区")
                        )))
                        .frame(false),
                    )
                    .on_hover_text(format!(
                        "{} · {len} (0x{len:X})\n{}",
                        tr(language, UiText::Selection),
                        localized(
                            language,
                            "Click to convert · Right-click to copy range",
                            "点击转换选区 · 右键复制选区范围"
                        )
                    ));
                action.open_convert = sel.clicked() && len > 0;
                if sel.secondary_clicked()
                    && let Some((start, end)) = tab.selection()
                {
                    context.copy_text(format!("0x{start:X}..0x{end:X}"));
                }
                if !narrow || (source.is_none() && ui.available_width() > 227.) {
                    ui.separator();
                    let status = if compact {
                        size.clone()
                    } else {
                        format!("{}  {size}", tr(language, UiText::Length))
                    };
                    ui.label(label(status)).on_hover_text(format!(
                        "{} · {} B",
                        tr(language, UiText::Length),
                        tab.document.len()
                    ));
                }
                ui.separator();
                let mode = if insert {
                    localized(language, "INS", "插入")
                } else {
                    localized(language, "OVR", "覆盖")
                };
                action.toggle_insert = ui
                    .add_enabled(
                        tab.can_resize(),
                        egui::Button::selectable(insert, RichText::new(mode).size(12.)),
                    )
                    .on_hover_text(tr(
                        language,
                        if insert {
                            UiText::Insert
                        } else {
                            UiText::Overwrite
                        },
                    ))
                    .on_disabled_hover_text(localized(
                        language,
                        "Fixed-length source · Overwrite only",
                        "固定长度数据源，只能覆盖",
                    ))
                    .clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !narrow || source.is_none() {
                        ui.label(RichText::new(user).size(12.).color(if administrator {
                            colors.warning
                        } else {
                            colors.text_secondary
                        }))
                        .on_hover_text(&details);
                        if debug_privilege_enabled && !narrow {
                            ui.label(RichText::new("SeDebug").size(12.).color(colors.warning));
                        }
                        ui.separator();
                    }
                    if !narrow && ui.available_width() > 256. {
                        ui.label(label("UTF-8 · 64-bit".into()).color(colors.text_secondary))
                            .on_hover_text(&details);
                        ui.separator();
                    }
                    action.toggle_byte_order = ui
                        .add(egui::Button::new(label(endian.to_owned())).frame(false))
                        .on_hover_text(format!(
                            "{}\n{details}",
                            localized(language, "Toggle byte order", "点击切换字节序")
                        ))
                        .clicked();
                    if let Some(source) = source {
                        ui.separator();
                        let short = if ui.available_width() < 188. {
                            tr(language, UiText::ReadOnly)
                        } else {
                            source.as_str()
                        };
                        ui.add(
                            egui::Label::new(RichText::new(short).size(12.).color(colors.warning))
                                .truncate(),
                        )
                        .on_hover_text(format!("{source}\n{size} · {details}"));
                    }
                });
            });
        });
    action
}
