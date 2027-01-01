use super::{
    controls as widgets,
    i18n::{Language, Text as UiText, localized, tr},
    theme,
};
use eframe::egui::{self, RichText};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotificationAction {
    pub(crate) dismiss_error: bool,
    pub(crate) cancel_all_jobs: bool,
}

/// A presentation snapshot; the renderer does not depend on any tool or worker.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskActivity {
    total: usize,
    paused: usize,
    name: Option<&'static str>,
    percent: Option<u8>,
}

impl TaskActivity {
    pub(crate) fn new(total: usize, paused: usize) -> Self {
        Self {
            total,
            paused: paused.min(total),
            ..Self::default()
        }
    }

    pub(crate) fn with_job(mut self, name: &'static str, progress: Option<(u64, u64)>) -> Self {
        if self.total == 1 {
            self.name = Some(name);
            self.percent = progress.and_then(|(done, total)| {
                (total != 0).then(|| (u128::from(done.min(total)) * 100 / u128::from(total)) as u8)
            });
        }
        self
    }

    fn running(self) -> usize {
        self.total - self.paused
    }

    fn label(self, language: Language) -> String {
        let mut label = self
            .name
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{}  {}", tr(language, UiText::Tasks), self.total));
        if let Some(percent) = self.percent {
            label.push_str(&format!("  {percent}%"));
        }
        if self.paused > 0 {
            format!(
                "{label} · {} {}",
                localized(language, "Paused", "已暂停"),
                self.paused
            )
        } else {
            label
        }
    }
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    language: Language,
    error: Option<&str>,
    activity: TaskActivity,
) -> NotificationAction {
    let mut action = NotificationAction::default();
    if error.is_none() && activity.total == 0 {
        return action;
    }
    let colors = theme::colors(ui.ctx());
    let area = ui.available_rect_before_wrap();
    // The same message controls live in a compact bottom row on small
    // screens and in the floating workbench notification on large ones.
    let floating = area.width() >= 860. && area.height() >= 385.;
    let mut contents = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4., 0.);
        ui.spacing_mut().interact_size.y = 26.;
        ui.spacing_mut().button_padding = egui::vec2(6., 2.);
        if floating && activity.total > 0 {
            ui.horizontal(|ui| {
                if activity.running() > 0 {
                    ui.add(egui::Spinner::new().size(15.));
                } else {
                    ui.label(RichText::new("Ⅱ").color(colors.accent));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cancel = if activity.total == 1 {
                        localized(language, "Cancel", "取消")
                    } else {
                        tr(language, UiText::CancelAll)
                    };
                    action.cancel_all_jobs = ui.add(widgets::compact_button(cancel)).clicked();
                    let label = activity.label(language);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&label).size(13.)).truncate())
                            .on_hover_text(label);
                    });
                });
            });
            if let Some(percent) = activity.percent {
                ui.add_space(5.);
                ui.add(
                    egui::ProgressBar::new(f32::from(percent) / 100.)
                        .desired_width(ui.available_width())
                        .desired_height(4.),
                );
            }
            if error.is_none() {
                return;
            }
            ui.add_space(5.);
            ui.separator();
        }
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let small = ui.available_width() < 660.;
                if let Some(message) = error {
                    action.dismiss_error = widgets::tool_button(
                        ui,
                        widgets::Icon::Close,
                        tr(language, UiText::Dismiss),
                        false,
                    )
                    .clicked();
                    let copy = widgets::tool_button(
                        ui,
                        widgets::Icon::Copy,
                        localized(language, "Copy full message", "复制完整提示"),
                        false,
                    );
                    if copy.clicked() {
                        ui.ctx()
                            .copy_text(super::i18n::runtime_message(language, message));
                    }
                }
                if activity.total > 0 && !floating {
                    if error.is_some() {
                        ui.separator();
                    }
                    action.cancel_all_jobs = ui
                        .add(widgets::compact_button(tr(language, UiText::CancelAll)))
                        .on_hover_text(localized(
                            language,
                            "Cancel all background tasks",
                            "取消所有后台任务",
                        ))
                        .clicked();
                    let label = activity.label(language);
                    let summary = if small && error.is_some() {
                        activity.percent.map_or_else(
                            || format!("{} {}", tr(language, UiText::Tasks), activity.total),
                            |p| format!("{p}%"),
                        )
                    } else {
                        label.clone()
                    };
                    ui.label(
                        RichText::new(summary)
                            .size(12.)
                            .color(colors.text_secondary),
                    )
                    .on_hover_text(label);
                    if activity.running() == 0 {
                        ui.label(RichText::new("Ⅱ").color(colors.accent));
                    } else if let Some(percent) = activity.percent {
                        if !small || error.is_none() {
                            ui.add(
                                egui::ProgressBar::new(f32::from(percent) / 100.)
                                    .desired_width(100.)
                                    .desired_height(5.),
                            );
                        }
                    } else {
                        ui.add(egui::Spinner::new().size(14.));
                    }
                }
                if let Some(message) = error {
                    if activity.total > 0 && !floating {
                        ui.separator();
                    }
                    let width = ui.available_width().max(1.);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, 28.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(14., 24.), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, colors.warning);
                            let message = super::i18n::runtime_message(language, message);
                            let summary = message.split_whitespace().collect::<Vec<_>>().join(" ");
                            let response = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(summary).size(13.).color(colors.text),
                                    )
                                    .truncate()
                                    .show_tooltip_when_elided(false)
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(localized(
                                    language,
                                    "Click to view full message",
                                    "点击查看完整提示",
                                ));
                            let size = ui.ctx().content_rect().size();
                            egui::Popup::from_toggle_button_response(&response)
                                .align(egui::RectAlign::TOP_START)
                                .width((size.x - 60.).clamp(120., 580.))
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                .show(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
                                    ui.label(
                                        RichText::new(localized(
                                            language,
                                            "Message details",
                                            "提示详情",
                                        ))
                                        .strong(),
                                    );
                                    egui::ScrollArea::vertical()
                                        .max_height((size.y * 0.42).min(260.))
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(soft_wrap_text(message))
                                                    .wrap()
                                                    .selectable(true),
                                            );
                                        });
                                });
                        },
                    );
                }
            });
        });
    };
    if floating {
        let width = (area.width() * 0.27).clamp(300., 408.);
        let ctx = ui.ctx().clone();
        egui::Area::new(egui::Id::new("workbench_notice"))
            .order(egui::Order::Foreground)
            .movable(false)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(area.right_bottom() - egui::vec2(15., 9.))
            .default_size(egui::vec2(width, 50.))
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(colors.layer)
                    .stroke(egui::Stroke::new(1., colors.border_strong))
                    .corner_radius(4)
                    .shadow(ui.visuals().popup_shadow)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(width - 22.);
                        contents(ui);
                    });
            });
    } else {
        egui::Panel::bottom("notification_bar")
            .frame(
                egui::Frame::new()
                    .fill(colors.surface_alt)
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ui, contents);
    }
    action
}

/// Add invisible break opportunities to long diagnostic tokens without splitting normal words.
pub(crate) fn soft_wrap_text(text: String) -> String {
    const MAX_UNBROKEN_CHARS: usize = 32;
    let mut wrapped = String::with_capacity(text.len() + text.len() / MAX_UNBROKEN_CHARS);
    let mut unbroken_chars = 0;
    for character in text.chars() {
        if character.is_whitespace() {
            unbroken_chars = 0;
            wrapped.push(character);
            continue;
        }
        if unbroken_chars >= MAX_UNBROKEN_CHARS {
            wrapped.push('\u{200B}');
            unbroken_chars = 0;
        }
        wrapped.push(character);
        unbroken_chars += 1;
    }
    wrapped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_task_activity_is_clamped_labeled_and_not_presented_as_running() {
        let paused = TaskActivity::new(1, 2);
        assert_eq!(paused.running(), 0);
        assert!(paused.label(Language::English).contains("Paused 1"));
        assert!(
            paused
                .label(Language::SimplifiedChinese)
                .contains("已暂停 1")
        );
        assert_eq!(TaskActivity::new(3, 1).running(), 2);
        assert!(
            !TaskActivity::new(2, 0)
                .label(Language::English)
                .contains("Paused")
        );
        assert_eq!(TaskActivity::new(0, 1), TaskActivity::default());
    }

    #[test]
    fn copy_keeps_line_breaks_and_the_entire_long_token_while_a_task_is_running() {
        let context = egui::Context::default();
        let message = format!("Failed\nC:/example/{}.bin", "long".repeat(80));
        let draw = |events| {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(480., 320.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        Language::English,
                        Some(&message),
                        TaskActivity::new(1, 0).with_job("Search", Some((2, 3))),
                    );
                    assert!(ui.available_height() >= 285.);
                },
            );
            let copied = output.platform_output.commands.iter().any(
                |cmd| matches!(cmd, egui::OutputCommand::CopyText(value) if value == &message),
            );
            output.drop_without_applying_deltas();
            copied
        };
        draw(vec![]);
        let pos = context
            .read_response(widgets::Icon::Copy.tool_id())
            .unwrap()
            .rect
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![egui::Event::PointerMoved(pos), press(true)]);
        assert!(draw(vec![press(false)]));
    }

    #[test]
    fn activity_reports_only_meaningful_single_job_percentages() {
        let label = |done, total| {
            TaskActivity::new(1, 0)
                .with_job("搜索", Some((done, total)))
                .label(Language::SimplifiedChinese)
        };
        assert_eq!(label(3, 4), "搜索  75%");
        assert_eq!(label(9, 0), "搜索");
        assert_eq!(label(u64::MAX, u64::MAX - 1), "搜索  100%");
        assert_eq!(
            TaskActivity::new(2, 0).with_job("Search", Some((1, 2))),
            TaskActivity::new(2, 0)
        );
    }

    #[test]
    fn soft_wrap_only_inserts_breaks_inside_long_tokens() {
        assert_eq!(
            soft_wrap_text("ordinary words stay intact".to_owned()),
            "ordinary words stay intact"
        );
        let wrapped = soft_wrap_text("A".repeat(40));
        assert!(wrapped.contains('\u{200B}'));
        assert_eq!(wrapped.replace('\u{200B}', "").len(), 40);
    }
}
