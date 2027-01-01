use super::{hex_preview, model::*};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText, Vec2};
#[derive(Default)]
pub(crate) struct WriteReview {
    pub(crate) process_write_plan: Option<ProcessWritePlan>,
    pub(crate) device_write_plan: Option<DeviceWritePlan>,
}
impl WriteReview {
    pub(crate) fn process(
        &mut self,
        context: &egui::Context,
        language: Language,
        valid_owner: bool,
        busy: bool,
    ) -> bool {
        let Some(plan) = self.process_write_plan.as_ref() else {
            return false;
        };
        let required_confirmation = format!("WRITE {}", plan.pid);
        let mut open = true;
        let mut commit = false;
        let mut discard = false;
        let colors = theme::colors(context);
        widgets::fixed_footer_dialog_window(context, localized(
            language,
            "Controlled process write",
            "受控进程写回",
        ), &mut open, Vec2::new(700.0, 540.0))
            .id(egui::Id::new("controlled_process_write_v2"))
            .show(context, |ui| {
                let plan = self
                    .process_write_plan
                    .as_mut()
                    .expect("write plan exists while its modal is rendered");
                let total_bytes: usize = plan.ranges.iter().map(|range| range.replacement.len()).sum();
                widgets::dialog_body_scroll(ui, "controlled_process_write_body", 56.0, |ui| {
                    widgets::dialog_header(
                        ui,
                        localized(language, "Review process write", "审查进程写入"),
                        localized(
                            language,
                            "Verify every target address and replacement byte before continuing.",
                            "继续之前，请核对每个目标地址和替换字节。",
                        ),
                    );
                    widgets::danger_banner(
                        ui,
                        localized(
                            language,
                            "Changes cannot be undone reliably",
                            "更改无法可靠撤销",
                        ),
                        localized(
                            language,
                            "The target is re-read immediately before writing; changed bytes abort the operation.",
                            "目标会在写入前立即重新读取；字节发生变化时操作将中止。",
                        ),
                    );
                    ui.add_space(8.0);
                    widgets::card(ui, |ui| {
                        if language == Language::SimplifiedChinese {
                            ui.label(format!(
                                "PID {}  ·  {} 个脏范围  ·  {} 字节  ·  版本 {}",
                                plan.pid,
                                plan.ranges.len(),
                                total_bytes,
                                plan.revision
                            ));
                        } else {
                            ui.label(format!(
                                "PID {}  ·  {} dirty range(s)  ·  {} bytes  ·  revision {}",
                                plan.pid,
                                plan.ranges.len(),
                                total_bytes,
                                plan.revision
                            ));
                        }
                    });
                    ui.add_space(8.0);
                    for (index, range) in plan.ranges.iter().enumerate() {
                        widgets::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(if language == Language::SimplifiedChinese {
                                    format!("范围 {}", index + 1)
                                } else {
                                    format!("RANGE {}", index + 1)
                                }).strong());
                                ui.monospace(format!("0x{:016X}", range.address));
                                ui.label(if language == Language::SimplifiedChinese {
                                    format!("{} 字节", range.replacement.len())
                                } else {
                                    format!("{} B", range.replacement.len())
                                });
                                ui.label(&range.module);
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), "LIVE")).color(colors.text_secondary));
                                ui.monospace(hex_preview(&range.expected, 48));
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), "NEW ")).color(colors.accent));
                                ui.monospace(hex_preview(&range.replacement, 48));
                            });
                        });
                        ui.add_space(6.0);
                    }
                    if !valid_owner {
                        ui.label(
                            RichText::new(crate::ui::i18n::text(ui.ctx(), "The originating session or revision changed. Close this review and create a new plan."))
                                .strong()
                                .color(colors.warning),
                        );
                    }
                    widgets::checkbox(
                        ui,
                        &mut plan.acknowledged,
                        "I understand that LIVE process state may change and Undo is best effort only.",
                    );
                    ui.horizontal(|ui| {
                        ui.label(if language == Language::SimplifiedChinese {
                            format!("请输入 {required_confirmation}")
                        } else {
                            format!("Type {required_confirmation}")
                        });
                        ui.add(
                            widgets::text_input(&mut plan.confirmation)
                                .desired_width(190.0)
                                .hint_text(&required_confirmation),
                        );
                    });
                });
                widgets::action_bar(ui, |ui| {
                    if ui
                        .add_enabled(
                            valid_owner
                                && plan.acknowledged
                                && plan.confirmation == required_confirmation
                                && !busy,
                            widgets::destructive_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Write and verify")),
                        )
                        .clicked()
                    {
                        commit = true;
                    }
                    if ui
                        .add(widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel")))
                        .clicked()
                    {
                        discard = true;
                    }
                });
            });
        if !open || discard {
            self.process_write_plan = None;
            false
        } else {
            commit
        }
    }

    pub(crate) fn device(
        &mut self,
        context: &egui::Context,
        language: Language,
        valid_owner: bool,
        busy: bool,
        administrator: bool,
    ) -> bool {
        if self.device_write_plan.is_none() {
            return false;
        }
        let mut open = true;
        let mut commit = false;
        let mut discard = false;
        let colors = theme::colors(context);
        widgets::fixed_footer_dialog_window(context, localized(
            language,
            "Controlled disk / volume write",
            "受控磁盘 / 卷写回",
        ), &mut open, Vec2::new(720.0, 560.0))
            .id(egui::Id::new("controlled_device_write_v2"))
            .show(context, |ui| {
                let plan = self
                    .device_write_plan
                    .as_mut()
                    .expect("device write plan exists while its modal is rendered");
                let total: usize = plan.ranges.iter().map(|range| range.replacement.len()).sum();
                widgets::dialog_body_scroll(ui, "controlled_device_write_body", 56.0, |ui| {
                    widgets::dialog_header(
                        ui,
                        localized(language, "Review disk write", "审查磁盘写入"),
                        localized(
                            language,
                            "Verify the exact device, physical ranges and sector alignment.",
                            "核对确切设备、物理范围与扇区对齐。",
                        ),
                    );
                    widgets::danger_banner(
                        ui,
                        localized(
                            language,
                            "Destructive storage operation",
                            "破坏性存储操作",
                        ),
                        localized(
                            language,
                            "Writing the wrong disk or offset can destroy filesystems and make data unrecoverable.",
                            "写入错误的磁盘或偏移可能破坏文件系统并导致数据无法恢复。",
                        ),
                    );
                    ui.add_space(8.0);
                    widgets::card(ui, |ui| {
                        ui.monospace(&plan.path);
                        if language == Language::SimplifiedChinese {
                            ui.label(format!(
                                "{} 个已对齐范围  ·  {} 字节  ·  扇区 {} 字节",
                                plan.ranges.len(), total, plan.sector_size
                            ));
                        } else {
                            ui.label(format!(
                                "{} aligned range(s)  ·  {} bytes  ·  sector {} B",
                                plan.ranges.len(), total, plan.sector_size
                            ));
                        }
                    });
                    ui.add_space(8.0);
                    for (index, range) in plan.ranges.iter().enumerate() {
                        widgets::card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(if language == Language::SimplifiedChinese {
                                    format!("范围 {}", index + 1)
                                } else {
                                    format!("RANGE {}", index + 1)
                                }).strong());
                                ui.monospace(if language == Language::SimplifiedChinese {
                                    format!("偏移 0x{:016X}", range.offset)
                                } else {
                                    format!("offset 0x{:016X}", range.offset)
                                });
                                ui.label(if language == Language::SimplifiedChinese {
                                    format!(
                                        "LBA {}  ·  {} 字节",
                                        range.offset / u64::from(plan.sector_size.max(1)),
                                        range.replacement.len()
                                    )
                                } else {
                                    format!(
                                        "LBA {}  ·  {} B",
                                        range.offset / u64::from(plan.sector_size.max(1)),
                                        range.replacement.len()
                                    )
                                });
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), "DISK")).color(colors.text_secondary));
                                ui.monospace(hex_preview(&range.expected, 48));
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), "NEW ")).color(colors.accent));
                                ui.monospace(hex_preview(&range.replacement, 48));
                            });
                        });
                        ui.add_space(6.0);
                    }
                    widgets::checkbox(
                        ui,
                        &mut plan.lock_volume,
                        "Attempt FSCTL_LOCK_VOLUME for each range (recommended for volume paths)",
                    );
                    if widgets::checkbox(
                        ui,
                        &mut plan.dismount_volume,
                        "Dismount the volume after locking (can disrupt running applications)",
                    )
                    .changed()
                        && plan.dismount_volume
                    {
                        plan.lock_volume = true;
                    }
                    widgets::checkbox(
                        ui,
                        &mut plan.acknowledged,
                        "I verified the exact device, physical offsets/LBAs and replacement bytes above.",
                    );
                    ui.horizontal(|ui| {
                        ui.label(crate::ui::i18n::text(ui.ctx(), "Type WRITE DISK"));
                        ui.add(
                            widgets::text_input(&mut plan.confirmation)
                                .desired_width(190.0)
                                .hint_text("WRITE DISK"),
                        );
                    });
                    if !valid_owner {
                        ui.label(
                            RichText::new(crate::ui::i18n::text(ui.ctx(), "The originating device session changed; this plan is stale."))
                                .strong()
                                .color(colors.warning),
                        );
                    }
                });
                widgets::action_bar(ui, |ui| {
                    if ui
                        .add_enabled(
                            valid_owner
                                && administrator
                                && plan.acknowledged
                                && plan.confirmation == "WRITE DISK"
                                && !busy,
                            widgets::destructive_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Write sectors and verify")),
                        )
                        .clicked()
                    {
                        commit = true;
                    }
                    if ui
                        .add(widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel")))
                        .clicked()
                    {
                        discard = true;
                    }
                });
            });
        if !open || discard {
            self.device_write_plan = None;
            false
        } else {
            commit
        }
    }
}
