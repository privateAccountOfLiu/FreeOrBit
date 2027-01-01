use eframe::egui::{self, Color32, CornerRadius, Stroke};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
    HighContrast,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub background: Color32,
    pub layer: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub input: Color32,
    pub control: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub match_highlight: Color32,
    pub structure_highlight: Color32,
    pub ascii_text: Color32,
}

impl Colors {
    pub const fn light() -> Self {
        Self {
            background: Color32::from_rgb(237, 241, 246),
            layer: Color32::from_rgb(246, 248, 251),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(243, 246, 250),
            input: Color32::from_rgb(250, 252, 255),
            control: Color32::from_rgb(255, 255, 255),
            hover: Color32::from_rgb(232, 239, 249),
            border: Color32::from_rgb(221, 228, 238),
            border_strong: Color32::from_rgb(190, 202, 218),
            text: Color32::from_rgb(32, 44, 63),
            text_secondary: Color32::from_rgb(100, 115, 136),
            accent: Color32::from_rgb(42, 101, 210),
            accent_soft: Color32::from_rgb(226, 236, 253),
            success: Color32::from_rgb(15, 123, 68),
            warning: Color32::from_rgb(157, 93, 0),
            error: Color32::from_rgb(196, 43, 28),
            match_highlight: Color32::from_rgb(255, 235, 154),
            structure_highlight: Color32::from_rgb(218, 235, 224),
            ascii_text: Color32::from_rgb(35, 91, 62),
        }
    }

    // Precision Binary Workbench. Keep the byte canvas at the lowest
    // surface level, separated from panels by a single outline.
    pub const fn dark() -> Self {
        Self {
            background: Color32::from_rgb(16, 20, 26),
            layer: Color32::from_rgb(28, 32, 38),
            surface: Color32::from_rgb(20, 24, 30),
            surface_alt: Color32::from_rgb(32, 36, 43),
            input: Color32::from_rgb(10, 14, 20),
            control: Color32::from_rgb(38, 42, 49),
            hover: Color32::from_rgb(49, 53, 60),
            border: Color32::from_rgb(53, 59, 68),
            border_strong: Color32::from_rgb(71, 78, 89),
            text: Color32::from_rgb(223, 226, 235),
            text_secondary: Color32::from_rgb(169, 177, 191),
            accent: Color32::from_rgb(162, 201, 255),
            accent_soft: Color32::from_rgb(31, 55, 84),
            success: Color32::from_rgb(103, 223, 112),
            warning: Color32::from_rgb(250, 188, 69),
            error: Color32::from_rgb(255, 180, 171),
            match_highlight: Color32::from_rgb(95, 71, 20),
            structure_highlight: Color32::from_rgb(24, 69, 42),
            ascii_text: Color32::from_rgb(192, 199, 212),
        }
    }

    pub fn canvas(self) -> Color32 {
        if self.background == Self::dark().background {
            self.input
        } else {
            self.surface
        }
    }

    pub fn action_fill(self) -> Color32 {
        if self.background == Self::dark().background {
            Color32::from_rgb(88, 166, 255)
        } else {
            self.accent
        }
    }

    pub const fn high_contrast() -> Self {
        Self {
            background: Color32::BLACK,
            layer: Color32::from_rgb(8, 8, 8),
            surface: Color32::from_rgb(16, 16, 16),
            surface_alt: Color32::from_rgb(28, 28, 28),
            input: Color32::BLACK,
            control: Color32::from_rgb(16, 16, 16),
            hover: Color32::from_rgb(48, 48, 48),
            border: Color32::from_rgb(255, 255, 255),
            border_strong: Color32::WHITE,
            text: Color32::WHITE,
            text_secondary: Color32::from_rgb(230, 230, 230),
            accent: Color32::from_rgb(255, 225, 0),
            accent_soft: Color32::from_rgb(72, 64, 0),
            success: Color32::from_rgb(80, 255, 100),
            warning: Color32::from_rgb(255, 225, 0),
            error: Color32::from_rgb(255, 105, 120),
            match_highlight: Color32::from_rgb(92, 74, 0),
            structure_highlight: Color32::from_rgb(0, 70, 20),
            ascii_text: Color32::from_rgb(120, 255, 135),
        }
    }
}

const PREFERENCE_ID: &str = "freeorbit_theme_preference";
const DENSITY_ID: &str = "freeorbit_ui_density";

pub fn configure(context: &egui::Context) {
    context.set_fonts(font_definitions());
    set_density(context, UiDensity::Comfortable);
    set_preference(context, ThemePreference::System);
}

pub fn set_preference(context: &egui::Context, preference: ThemePreference) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new(PREFERENCE_ID), preference);
    });
    let density = density(context);
    context.set_style_of(egui::Theme::Light, style(Colors::light(), false, density));
    context.set_style_of(
        egui::Theme::Dark,
        style(
            if preference == ThemePreference::HighContrast {
                Colors::high_contrast()
            } else {
                Colors::dark()
            },
            true,
            density,
        ),
    );
    context.set_theme(match preference {
        ThemePreference::System => egui::ThemePreference::System,
        ThemePreference::Light => egui::ThemePreference::Light,
        ThemePreference::Dark | ThemePreference::HighContrast => egui::ThemePreference::Dark,
    });
}

pub fn set_density(context: &egui::Context, density: UiDensity) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new(DENSITY_ID), density);
    });
    let preference = preference(context);
    set_preference(context, preference);
}

pub fn set_scale(context: &egui::Context, percent: u16) {
    context.set_zoom_factor(f32::from(percent.clamp(80, 200)) / 100.0);
}

/// Queue scale changes until the pointer is released: resizing the menu
/// during a drag changes the slider coordinate system under the pointer.
pub fn queue_scale(context: &egui::Context, percent: u16) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new("pending_ui_scale"), percent.clamp(80, 200))
    });
}

pub fn apply_pending_scale(context: &egui::Context) -> bool {
    if context.input(|input| input.pointer.any_down()) {
        return false;
    }
    let percent =
        context.data_mut(|data| data.remove_temp::<u16>(egui::Id::new("pending_ui_scale")));
    if let Some(percent) = percent {
        set_scale(context, percent);
        return true;
    }
    false
}

fn preference(context: &egui::Context) -> ThemePreference {
    context.data(|data| {
        data.get_temp(egui::Id::new(PREFERENCE_ID))
            .unwrap_or_default()
    })
}

fn density(context: &egui::Context) -> UiDensity {
    context.data(|data| data.get_temp(egui::Id::new(DENSITY_ID)).unwrap_or_default())
}

pub fn colors(context: &egui::Context) -> Colors {
    if preference(context) == ThemePreference::HighContrast {
        return Colors::high_contrast();
    }
    match context.theme() {
        egui::Theme::Dark => Colors::dark(),
        egui::Theme::Light => Colors::light(),
    }
}

fn style(colors: Colors, dark: bool, density: UiDensity) -> egui::Style {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = dark;
    // Let widgets choose their foreground for disabled, hovered and focused
    // states; a global override erases these distinctions.
    visuals.override_text_color = None;
    visuals.panel_fill = colors.background;
    visuals.window_fill = colors.layer;
    visuals.extreme_bg_color = colors.surface;
    visuals.faint_bg_color = colors.surface_alt;
    visuals.code_bg_color = colors.surface_alt;
    visuals.selection.bg_fill = colors.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.hyperlink_color = colors.accent;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.bg_fill = colors.background;
    visuals.widgets.noninteractive.weak_bg_fill = colors.layer;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, colors.text);
    visuals.widgets.inactive.bg_fill = colors.control;
    visuals.widgets.inactive.weak_bg_fill = colors.control;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, colors.border_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, colors.text);
    visuals.widgets.hovered.bg_fill = colors.hover;
    visuals.widgets.hovered.weak_bg_fill = colors.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, colors.text);
    visuals.widgets.active.bg_fill = colors.accent_soft;
    visuals.widgets.active.weak_bg_fill = colors.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, colors.accent);
    visuals.widgets.open.bg_fill = colors.layer;
    visuals.widgets.open.weak_bg_fill = colors.layer;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, colors.border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, colors.text);
    visuals.weak_text_color = Some(colors.text_secondary);
    visuals.text_edit_bg_color = Some(colors.input);
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, colors.accent);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);
    visuals.window_corner_radius = CornerRadius::same(5);
    visuals.menu_corner_radius = CornerRadius::same(4);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 30,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 100 } else { 38 }),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 100 } else { 38 }),
    };

    let mut style = egui::Style {
        visuals,
        ..Default::default()
    };
    let (item_y, button_y, interact_y) = match density {
        UiDensity::Compact => (5.0, 4.0, 26.0),
        UiDensity::Comfortable => (8.0, 6.0, 32.0),
        UiDensity::Spacious => (11.0, 8.0, 34.0),
    };
    style.spacing.item_spacing = egui::vec2(8.0, item_y);
    style.spacing.button_padding = egui::vec2(10.0, button_y);
    style.spacing.interact_size = egui::vec2(40.0, interact_y);
    style.spacing.combo_width = 140.0;
    style.spacing.scroll = crate::ui::controls::vertical_scroll_style();

    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
    style
}

fn font_definitions() -> egui::FontDefinitions {
    use egui::FontFamily::{Monospace, Proportional};
    let mut fonts = egui::FontDefinitions::default();
    let faces: [(&str, &'static [u8], f32, f32); 3] = [
        (
            "Inter",
            include_bytes!("../../assets/fonts/Inter.ttf"),
            400.,
            0.,
        ),
        (
            "JetBrains Mono",
            include_bytes!("../../assets/fonts/JetBrainsMono.ttf"),
            450.,
            0.,
        ),
        // Noto Sans SC defaults to weight 100. Center its ink in Inter’s line box.
        (
            "Noto Sans SC",
            include_bytes!("../../assets/fonts/NotoSansSC.ttf"),
            410.,
            -0.045,
        ),
    ];
    for (name, bytes, weight, y_offset_factor) in faces {
        let mut tweak = egui::FontTweak {
            y_offset_factor,
            ..Default::default()
        };
        tweak.coords.push(b"wght", weight);
        fonts.font_data.insert(
            name.into(),
            egui::FontData::from_static(bytes).tweak(tweak).into(),
        );
    }
    for (family, primary) in [(Proportional, "Inter"), (Monospace, "JetBrains Mono")] {
        // Keep egui's symbol and emoji faces after the text fonts.
        fonts
            .families
            .entry(family)
            .or_default()
            .splice(0..0, [primary.to_owned(), "Noto Sans SC".to_owned()]);
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_stable_during_drag_and_commits_latest_value_once_on_release() {
        let context = egui::Context::default();
        let pointer = |pressed| egui::Event::PointerButton {
            pos: egui::pos2(50.0, 50.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let output = context.run_ui(
            egui::RawInput {
                events: vec![pointer(true)],
                ..Default::default()
            },
            |_| {
                for percent in [80, 200, 125] {
                    queue_scale(&context, percent);
                    assert!(!apply_pending_scale(&context));
                    assert_eq!(context.zoom_factor(), 1.0);
                }
            },
        );
        output.drop_without_applying_deltas();
        let output = context.run_ui(
            egui::RawInput {
                events: vec![pointer(false)],
                ..Default::default()
            },
            |_| {
                assert!(apply_pending_scale(&context));
                assert!(!apply_pending_scale(&context));
            },
        );
        output.drop_without_applying_deltas();
        let output = context.run_ui(Default::default(), |_| {
            assert_eq!(context.zoom_factor(), 1.25);
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn native_controls_use_the_same_surface_and_interaction_tokens() {
        for (colors, dark) in [
            (Colors::light(), false),
            (Colors::dark(), true),
            (Colors::high_contrast(), true),
        ] {
            let styled = style(colors, dark, UiDensity::Comfortable);
            assert_eq!(styled.visuals.text_edit_bg_color, Some(colors.input));
            assert_eq!(styled.visuals.widgets.inactive.weak_bg_fill, colors.control);
            assert_eq!(styled.visuals.widgets.hovered.weak_bg_fill, colors.hover);
            assert_eq!(styled.visuals.widgets.active.fg_stroke.color, colors.accent);
            assert_eq!(styled.visuals.weak_text_color, Some(colors.text_secondary));
            assert_eq!(styled.visuals.override_text_color, None);
        }
    }

    #[test]
    fn light_and_dark_tokens_preserve_readable_contrast_direction() {
        let light = Colors::light();
        let dark = Colors::dark();
        assert!(light.background.r() > light.text.r());
        assert!(dark.background.r() < dark.text.r());
        assert_ne!(light.surface, dark.surface);
        let high_contrast = Colors::high_contrast();
        assert_eq!(high_contrast.background, Color32::BLACK);
        assert_eq!(high_contrast.text, Color32::WHITE);
    }

    #[test]
    fn embedded_latin_faces_precede_the_shared_chinese_fallback() {
        let fonts = font_definitions();
        for (family, primary) in [
            (egui::FontFamily::Proportional, "Inter"),
            (egui::FontFamily::Monospace, "JetBrains Mono"),
        ] {
            let names = &fonts.families[&family];
            assert_eq!(names[0], primary);
            assert_eq!(names[1], "Noto Sans SC");
        }
    }

    #[test]
    fn embedded_faces_cover_bilingual_tables_and_preserve_byte_advances() {
        let context = egui::Context::default();
        configure(&context);
        context
            .run_ui(Default::default(), |ui| {
                ui.fonts_mut(|fonts| {
                    for size in [11., 12., 13., 14., 18.] {
                        let mono = egui::FontId::monospace(size);
                        for id in [&egui::FontId::proportional(size), &mono] {
                            for c in "偏移值检查器静态分析路径示例应用，。Aa0".chars()
                            {
                                assert!(fonts.has_glyph(id, c), "{c} in {id:?}");
                            }
                            let plain =
                                fonts.layout_no_wrap("ABC".into(), id.clone(), Color32::WHITE);
                            let mixed =
                                fonts.layout_no_wrap("ABC文件".into(), id.clone(), Color32::WHITE);
                            assert_eq!(plain.size().y, mixed.size().y);
                        }
                        let advance = fonts.glyph_width(&mono, '0');
                        for c in ' '..='~' {
                            assert!(
                                (fonts.glyph_width(&mono, c) - advance).abs() < 0.01,
                                "{c} at {size}"
                            );
                        }
                    }
                });
            })
            .drop_without_applying_deltas();
    }
}
