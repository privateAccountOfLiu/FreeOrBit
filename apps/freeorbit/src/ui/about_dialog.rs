use super::{controls as widgets, i18n::Language, theme};
use eframe::egui::{self, RichText, Vec2};

#[derive(Debug, Default)]
pub(crate) struct AboutDialog {
    open: bool,
}

impl AboutDialog {
    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    pub(crate) fn show(&mut self, context: &egui::Context, language: Language) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        let colors = theme::colors(context);
        widgets::fixed_footer_dialog_window(
            context,
            super::i18n::localized(language, "About FreeOrBit", "关于 FreeOrBit"),
            &mut open,
            Vec2::new(520.0, 420.0),
        )
        .id(egui::Id::new("about_dialog_v2"))
        .show(context, |ui| {
            widgets::dialog_body_scroll(ui, "about_dialog_body", 56.0, |ui| {
                ui.horizontal(|ui| {
                    widgets::brand_icon(ui, 64.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("FreeOrBit")
                                .size(24.0)
                                .variation(b"wght", 600.)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} {} · {}",
                                super::i18n::localized(language, "Version", "版本"),
                                env!("CARGO_PKG_VERSION"),
                                super::i18n::localized(
                                    language,
                                    "Rust binary analysis workstation",
                                    "Rust 二进制分析工作台"
                                )
                            ))
                            .color(colors.text_secondary),
                        );
                    });
                });
                ui.add_space(12.0);
                widgets::card(ui, |ui| {
                    widgets::section_header(ui, super::i18n::text(ui.ctx(), "SAFETY MODEL"));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "Process and raw-device sessions open read-only by default.",
                    ));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "Process writes require transient rights, explicit typed confirmation, verification and audit.",
                    ));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "Scripts and templates are bounded and never receive native handles.",
                    ));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "Long analysis work uses immutable snapshots and cancellable jobs.",
                    ));
                });
                ui.add_space(10.0);
                widgets::card(ui, |ui| {
                    widgets::section_header(ui, super::i18n::text(ui.ctx(), "CAPABILITIES"));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "64-bit Hex/ASCII editing · PE and common formats · search/replace · hashes",
                    ));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "disassembly · compare · ORF/numeric scans · memory maps/snapshots · ADB",
                    ));
                    ui.label(super::i18n::text(
                        ui.ctx(),
                        "Apache-2.0 · FreeOrBit contributors",
                    ));
                });
                font_licenses(ui, language);
            });
            widgets::action_bar(ui, |ui| {
                if ui
                    .add(widgets::primary_action_button(
                        ui,
                        super::i18n::text(ui.ctx(), "Close"),
                    ))
                    .clicked()
                {
                    self.open = false;
                }
            });
        });
        self.open &= open;
    }
}

fn font_licenses(ui: &mut egui::Ui, language: Language) {
    widgets::wrapped_disclosure(
        ui,
        "font_credits",
        super::i18n::localized(language, "Font licenses", "字体许可"),
        false,
        |ui| {
            for (name, license) in [
                ("Inter", include_str!("../../assets/fonts/Inter-OFL.txt")),
                (
                    "JetBrains Mono",
                    include_str!("../../assets/fonts/JetBrainsMono-OFL.txt"),
                ),
                (
                    "Noto Sans SC",
                    include_str!("../../assets/fonts/NotoSansSC-OFL.txt"),
                ),
            ] {
                widgets::wrapped_disclosure(ui, name, name, false, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(license).small())
                            .selectable(true)
                            .wrap(),
                    );
                });
            }
        },
    );
}
