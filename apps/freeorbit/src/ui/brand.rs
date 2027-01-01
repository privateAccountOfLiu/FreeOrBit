//! The workbench and the native window share the same single-ink artwork.
use eframe::egui::{self, Color32};
use resvg::{tiny_skia, usvg};

const MARK: &[u8] = include_bytes!("../../assets/FreeOrBit.svg");
const COMPACT: &[u8] = include_bytes!("../../assets/FreeOrBit-small.svg");
const MENU_SIZE: f32 = 20.;

fn ink(dark: bool) -> Color32 {
    if dark { Color32::WHITE } else { Color32::BLACK }
}

/// Resolve the SVG at physical pixel size. Only coverage is needed so changing
/// the theme doesn't require re-uploading the menu or welcome-page texture.
fn coverage(source: &[u8], pixels: u32) -> Vec<u8> {
    let tree =
        usvg::Tree::from_data(source, &usvg::Options::default()).expect("embedded FreeOrBit SVG");
    let mut target = tiny_skia::Pixmap::new(pixels, pixels).expect("bounded icon size");
    let scale = pixels as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut target.as_mut(),
    );
    target.pixels().iter().map(|color| color.alpha()).collect()
}

pub fn brand_icon(ui: &mut egui::Ui, side: f32) -> egui::Response {
    let small = side <= MENU_SIZE;
    let id = egui::Id::new(("freeorbit_mark", side.to_bits()));
    let pixels = (side * ui.pixels_per_point()).round().clamp(1., 1024.) as u32;
    let cached = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = cached
        .filter(|t| t.size()[0] == pixels as usize)
        .unwrap_or_else(|| {
            let alpha = coverage(if small { COMPACT } else { MARK }, pixels);
            let image = egui::ColorImage::new(
                [pixels as usize; 2],
                alpha.into_iter().map(Color32::from_white_alpha).collect(),
            );
            let texture = ui
                .ctx()
                .load_texture("FreeOrBit", image, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    ui.add(
        egui::Image::new((texture.id(), egui::Vec2::splat(side)))
            .tint(ink(ui.visuals().dark_mode))
            .alt_text("FreeOrBit"),
    )
}

pub(crate) fn window_icon(dark: bool) -> egui::IconData {
    const SIDE: u32 = 64;
    let [r, g, b, _] = ink(dark).to_array();
    let rgba = coverage(COMPACT, SIDE)
        .into_iter()
        .flat_map(|a| [r, g, b, a])
        .collect();
    egui::IconData {
        rgba,
        width: SIDE,
        height: SIDE,
    }
}

/// Also follows system theme changes while the application is running.
pub(crate) fn sync_window_icon(ctx: &egui::Context) {
    let dark = ctx.theme() == egui::Theme::Dark;
    let id = egui::Id::new("freeorbit_window_ink");
    let changed = ctx.data_mut(|data| {
        if data.get_temp::<bool>(id) == Some(dark) {
            return false;
        }
        data.insert_temp(id, dark);
        true
    });
    if changed {
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(window_icon(dark).into())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_icon_updates_only_when_the_theme_changes() {
        let ctx = egui::Context::default();
        let frame = |theme: egui::Theme| {
            ctx.set_theme(theme);
            let out = ctx.run_ui(Default::default(), |ui| sync_window_icon(ui.ctx()));
            let icons = out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .filter_map(|cmd| match cmd {
                    egui::ViewportCommand::Icon(Some(icon)) => Some(icon.rgba[0]),
                    _ => None,
                })
                .collect::<Vec<_>>();
            out.drop_without_applying_deltas();
            icons
        };
        assert_eq!(frame(egui::Theme::Dark), [255]);
        assert!(frame(egui::Theme::Dark).is_empty());
        assert_eq!(frame(egui::Theme::Light), [0]);
    }

    #[test]
    fn native_mark_has_identical_transparent_edges_in_both_themes() {
        let dark = window_icon(true);
        let light = window_icon(false);
        for (white, black) in dark.rgba.chunks_exact(4).zip(light.rgba.chunks_exact(4)) {
            assert_eq!(&white[..3], &[255; 3]);
            assert_eq!(&black[..3], &[0; 3]);
            assert_eq!(white[3], black[3]);
        }
    }
    #[test]
    fn both_optical_sizes_have_an_open_center_and_no_backplate() {
        for source in [MARK, COMPACT] {
            for side in [20, 25, 32, 64, 128, 256] {
                let mask = coverage(source, side);
                let size = side as usize;
                assert_eq!(mask.len(), size * size);
                assert!(mask.iter().any(|&a| a > 235));
                assert!(mask.iter().any(|&a| a > 0 && a < 255));
                for index in [
                    0,
                    size - 1,
                    size * (size - 1),
                    size * size - 1,
                    (size + 1) * (size / 2),
                ] {
                    assert_eq!(mask[index], 0);
                }
            }
        }
    }
}
