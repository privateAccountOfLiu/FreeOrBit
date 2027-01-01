use super::*;
use crate::ui::{controls as widgets, i18n::localized, property_table::inspector_table_row, theme};
use eframe::egui::{self, RichText};

impl Inspector {
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        view: &InspectorView<'_>,
    ) -> Option<InspectorAction> {
        let mut action = None;
        widgets::panel_scroll(ui, ("inspector", view.owner.session_id), |ui| {
            let context = ui.ctx().clone();
            let colors = theme::colors(&context);
            widgets::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.horizontal(|ui| {
                    widgets::section_header(
                        ui,
                        localized(view.language, "Value at cursor", "光标处数值"),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let order = match view.byte_order {
                            ByteOrder::Little => "LE",
                            ByteOrder::Big => "BE",
                        };
                        ui.label(
                            RichText::new(order)
                                .monospace()
                                .size(12.)
                                .color(colors.accent),
                        );
                    });
                });
                if let Some(bytes) = self.data_inspector(ui, view) {
                    action = Some(InspectorAction::Search(bytes));
                }
            });
            widgets::card(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                widgets::section_header(ui, localized(view.language, "Document", "文档"));
                let property_specs = if view.language == Language::SimplifiedChinese {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "属性",
                            default_width: 112.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "值",
                            default_width: 180.0,
                            min_width: 110.0,
                            flex: true,
                        },
                    ]
                } else {
                    [
                        widgets::tree_grid::ColumnSpec {
                            title: "Property",
                            default_width: 112.0,
                            min_width: 72.0,
                            flex: false,
                        },
                        widgets::tree_grid::ColumnSpec {
                            title: "Value",
                            default_width: 180.0,
                            min_width: 110.0,
                            flex: true,
                        },
                    ]
                };
                let property_widths = crate::ui::property_table::property_header(
                    ui,
                    &property_specs,
                    &mut self.column_widths,
                );
                let mut property_index = 0usize;
                let mut property_row = |ui: &mut egui::Ui, name: &str, value: &str| {
                    inspector_table_row(ui, &property_widths, property_index, name, value, false)
                        .on_hover_text(localized(
                            view.language,
                            "Right-click to copy value",
                            "右键复制数值",
                        ));
                    property_index += 1;
                };
                property_row(
                    ui,
                    localized(view.language, "Kind", "类型"),
                    if view.document.path().is_some() {
                        localized(view.language, "File", "文件")
                    } else {
                        localized(view.language, "Memory", "内存")
                    },
                );
                property_row(ui, localized(view.language, "Addressing", "寻址"), "64-bit");
                property_row(
                    ui,
                    localized(view.language, "Byte order", "字节序"),
                    match view.byte_order {
                        ByteOrder::Little => localized(view.language, "Little endian", "小端"),
                        ByteOrder::Big => localized(view.language, "Big endian", "大端"),
                    },
                );
                property_row(
                    ui,
                    localized(view.language, "Row width", "行宽"),
                    &format!(
                        "{} {}",
                        view.bytes_per_row,
                        localized(view.language, "bytes", "字节")
                    ),
                );
                if let Some(pid) = view.process_pid {
                    ui.add_space(8.0);
                    ui.separator();
                    widgets::section_header(
                        ui,
                        localized(view.language, "Live session", "实时会话"),
                    );
                    ui.add_space(4.0);
                    property_row(ui, "PID", &pid.to_string());
                    property_row(
                        ui,
                        localized(view.language, "Write mode", "写入模式"),
                        localized(
                            view.language,
                            "Controlled / off by default",
                            "受控 / 默认关闭",
                        ),
                    );
                    let can_review = view.can_review_process;
                    if ui
                        .add_enabled(
                            can_review,
                            widgets::button(localized(
                                view.language,
                                "Review write-back…",
                                "查看写回…",
                            )),
                        )
                        .on_disabled_hover_text(localized(
                            view.language,
                            "Edit one or more LIVE bytes first",
                            "请先编辑一个或多个实时字节",
                        ))
                        .clicked()
                    {
                        action = Some(InspectorAction::ReviewProcess);
                    }
                    ui.label(
                        RichText::new(localized(
                            view.language,
                            "Audit: %LOCALAPPDATA%\\FreeOrBit\\logs",
                            "审计日志：%LOCALAPPDATA%\\FreeOrBit\\logs",
                        ))
                        .small()
                        .color(colors.text_secondary),
                    );
                }
                if let Some((path, sector)) = view.device {
                    ui.add_space(8.0);
                    ui.separator();
                    widgets::section_header(ui, localized(view.language, "Raw device", "原始设备"));
                    ui.add_space(4.0);
                    property_row(ui, localized(view.language, "Device", "设备"), path);
                    property_row(
                        ui,
                        localized(view.language, "Sector", "扇区"),
                        &format!("{} {}", sector, localized(view.language, "bytes", "字节")),
                    );
                    property_row(
                        ui,
                        localized(view.language, "Write mode", "写入模式"),
                        localized(
                            view.language,
                            "Controlled / Administrator",
                            "受控 / 需要管理员",
                        ),
                    );
                    let can_review = view.can_review_device;
                    if ui
                        .add_enabled(
                            can_review,
                            widgets::button(localized(
                                view.language,
                                "Review disk write…",
                                "查看磁盘写回…",
                            )),
                        )
                        .on_disabled_hover_text(localized(
                            view.language,
                            "Requires Administrator and edited device overlay bytes",
                            "需要管理员权限，并且设备覆盖层中存在已编辑字节",
                        ))
                        .clicked()
                    {
                        action = Some(InspectorAction::ReviewDevice);
                    }
                }
            });
        });
        action
    }

    fn data_inspector(&mut self, ui: &mut egui::Ui, view: &InspectorView<'_>) -> Option<Vec<u8>> {
        let cursor = view.cursor;
        let mut requested = None;
        let bytes = view.document.read(cursor, 8).unwrap_or_default();
        if bytes.is_empty() {
            ui.label(
                RichText::new(localized(
                    view.language,
                    "No byte at cursor",
                    "光标处没有字节",
                ))
                .color(theme::colors(ui.ctx()).text_secondary),
            );
        } else {
            let little = view.byte_order == ByteOrder::Little;
            let inspector_specs = if view.language == Language::SimplifiedChinese {
                [
                    widgets::tree_grid::ColumnSpec {
                        title: "类型",
                        default_width: 76.0,
                        min_width: 54.0,
                        flex: false,
                    },
                    widgets::tree_grid::ColumnSpec {
                        title: "值",
                        default_width: 180.0,
                        min_width: 110.0,
                        flex: true,
                    },
                ]
            } else {
                [
                    widgets::tree_grid::ColumnSpec {
                        title: "Type",
                        default_width: 76.0,
                        min_width: 54.0,
                        flex: false,
                    },
                    widgets::tree_grid::ColumnSpec {
                        title: "Value",
                        default_width: 180.0,
                        min_width: 110.0,
                        flex: true,
                    },
                ]
            };
            let widths = crate::ui::property_table::property_header(
                ui,
                &inspector_specs,
                &mut self.column_widths,
            );
            let mut search_request = None;
            let row_index = std::cell::Cell::new(0usize);
            // Clicking a row searches for that value's raw bytes; right-clicking copies the value.
            let mut row = |ui: &mut egui::Ui, label: &str, text: String, raw: &[u8]| {
                let index = row_index.get();
                let response = inspector_table_row(ui, &widths, index, label, &text, true)
                    .on_hover_text(localized(
                        view.language,
                        "Click to search for this value · Right-click to copy",
                        "点击搜索此值 · 右键复制",
                    ));
                row_index.set(index + 1);
                if response.clicked() {
                    search_request = Some(raw.to_vec());
                }
            };
            row(ui, "u8", format!("{}", bytes[0]), &bytes[..1]);
            row(ui, "i8", format!("{}", bytes[0] as i8), &bytes[..1]);
            inspector_table_row(
                ui,
                &widths,
                row_index.get(),
                localized(view.language, "Binary", "二进制"),
                &format!("{:08b}", bytes[0]),
                false,
            )
            .on_hover_text(localized(
                view.language,
                "Right-click to copy value",
                "右键复制数值",
            ));
            row_index.set(row_index.get() + 1);
            if let Some(character) = utf8_char_at(&bytes) {
                row(
                    ui,
                    "UTF-8",
                    format!("{} (U+{:04X})", character, character as u32),
                    &bytes[..character.len_utf8()],
                );
            }
            if bytes.len() >= 2 {
                let raw: [u8; 2] = [bytes[0], bytes[1]];
                let value = if little {
                    u16::from_le_bytes(raw)
                } else {
                    u16::from_be_bytes(raw)
                };
                row(ui, "u16", format!("{value}"), &raw);
                row(ui, "i16", format!("{}", value as i16), &raw);
                let float = half::f16::from_bits(value).to_f32();
                row(ui, "f16", format!("{float:e}"), &raw);
            }
            if bytes.len() >= 4 {
                let raw: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
                let integer = if little {
                    u32::from_le_bytes(raw)
                } else {
                    u32::from_be_bytes(raw)
                };
                let float = if little {
                    f32::from_le_bytes(raw)
                } else {
                    f32::from_be_bytes(raw)
                };
                row(ui, "u32", format!("{integer}"), &raw);
                row(ui, "i32", format!("{}", integer as i32), &raw);
                row(ui, "f32", format!("{float:e}"), &raw);
                if let Some(text) = unix_timestamp_text(u64::from(integer)) {
                    row(ui, "time32", text, &raw);
                }
            }
            if bytes.len() >= 8 {
                let raw: [u8; 8] = bytes[..8].try_into().expect("eight bytes checked");
                let integer = if little {
                    u64::from_le_bytes(raw)
                } else {
                    u64::from_be_bytes(raw)
                };
                let float = if little {
                    f64::from_le_bytes(raw)
                } else {
                    f64::from_be_bytes(raw)
                };
                row(ui, "u64", format!("{integer}"), &raw);
                row(ui, "i64", format!("{}", integer as i64), &raw);
                row(ui, "f64", format!("{float:e}"), &raw);
                if let Some(text) = unix_timestamp_text(integer) {
                    row(ui, "time64", text, &raw);
                }
            }
            requested = search_request;
        }
        if let Some(summary) = self.selection_summary(view) {
            match summary {
                Ok((length, count, entropy, unique)) => {
                    ui.add_space(6.0);
                    widgets::section_header(ui, crate::ui::i18n::text(ui.ctx(), "Selection"));
                    let selection_specs = if view.language == Language::SimplifiedChinese {
                        [
                            widgets::tree_grid::ColumnSpec {
                                title: "指标",
                                default_width: 76.0,
                                min_width: 54.0,
                                flex: false,
                            },
                            widgets::tree_grid::ColumnSpec {
                                title: "值",
                                default_width: 180.0,
                                min_width: 110.0,
                                flex: true,
                            },
                        ]
                    } else {
                        [
                            widgets::tree_grid::ColumnSpec {
                                title: "Metric",
                                default_width: 76.0,
                                min_width: 54.0,
                                flex: false,
                            },
                            widgets::tree_grid::ColumnSpec {
                                title: "Value",
                                default_width: 180.0,
                                min_width: 110.0,
                                flex: true,
                            },
                        ]
                    };
                    let widths = crate::ui::property_table::property_header(
                        ui,
                        &selection_specs,
                        &mut self.column_widths,
                    );
                    let mut row_index = 0usize;
                    inspector_table_row(
                        ui,
                        &widths,
                        row_index,
                        localized(view.language, "Length", "长度"),
                        &format!("{length} {}", localized(view.language, "bytes", "字节")),
                        false,
                    );
                    row_index += 1;
                    inspector_table_row(
                        ui,
                        &widths,
                        row_index,
                        localized(view.language, "Entropy", "熵"),
                        &format!("{entropy:.2} bits/byte"),
                        false,
                    );
                    row_index += 1;
                    inspector_table_row(
                        ui,
                        &widths,
                        row_index,
                        localized(view.language, "Unique", "唯一值"),
                        &format!("{unique} of {count}"),
                        false,
                    );
                    if length > count as u64 {
                        ui.label(localized(
                            view.language,
                            "Statistics sample the first 4 MiB",
                            "统计取样前 4 MiB",
                        ));
                    }
                }
                Err(error) => {
                    ui.label(error);
                }
            }
        }
        requested
    }
}
