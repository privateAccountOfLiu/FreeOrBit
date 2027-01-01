//! Regenerate the checked-in Windows artwork with cargo run -p freeorbit --example windows_icon.
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{
        ico::{IcoEncoder, IcoFrame},
        png::PngEncoder,
    },
};
use resvg::{tiny_skia, usvg};
use std::path::Path;

const FULL: &[u8] = include_bytes!("../assets/FreeOrBit.svg");
const SMALL: &[u8] = include_bytes!("../assets/FreeOrBit-small.svg");
const SIZES: [u32; 11] = [16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 256];

fn pixels(side: u32) -> Vec<u8> {
    let svg = if side < 64 { SMALL } else { FULL };
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).unwrap();
    let mut mark = tiny_skia::Pixmap::new(side, side).unwrap();
    let scale = side as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut mark.as_mut(),
    );

    // Explorer uses the same icon on dark and light backgrounds. Put a thin
    // white edge underneath the black mark and leave the remaining area clear.
    let radius = side.div_ceil(96);
    let mut rgba = Vec::with_capacity(mark.data().len());
    for y in 0..side {
        for x in 0..side {
            let a = u32::from(mark.pixel(x, y).unwrap().alpha());
            let mut outline = 0;
            for j in y.saturating_sub(radius)..=(y + radius).min(side - 1) {
                for i in x.saturating_sub(radius)..=(x + radius).min(side - 1) {
                    if i.abs_diff(x).pow(2) + j.abs_diff(y).pow(2) <= radius.pow(2) {
                        outline = outline.max(u32::from(mark.pixel(i, j).unwrap().alpha()));
                    }
                }
            }
            let white = (outline * (255 - a) * 3) / (255 * 4);
            let alpha = a + white;
            let ink = (255 * white / alpha.max(1)) as u8;
            rgba.extend([ink, ink, ink, alpha as u8]);
        }
    }
    rgba
}

fn icon() -> Vec<u8> {
    let frames: Vec<_> = SIZES
        .into_iter()
        .map(|side| IcoFrame::as_png(&pixels(side), side, side, ExtendedColorType::Rgba8).unwrap())
        .collect();
    let mut bytes = vec![];
    IcoEncoder::new(&mut bytes).encode_images(&frames).unwrap();
    bytes
}

fn main() -> std::io::Result<()> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::write(assets.join("FreeOrBit.ico"), icon())?;
    let mut png = vec![];
    PngEncoder::new(&mut png)
        .write_image(&pixels(256), 256, 256, ExtendedColorType::Rgba8)
        .unwrap();
    std::fs::write(assets.join("FreeOrBit.png"), png)
}

#[test]
fn windows_icon_matches_both_vector_sources() {
    let ico = icon();
    assert!(
        ico == include_bytes!("../assets/FreeOrBit.ico").as_slice(),
        "Run cargo run -p freeorbit --example windows_icon after changing the SVGs"
    );
    for side in SIZES {
        let rgba = pixels(side);
        assert_eq!(rgba[3], 0);
        // The ring is left of the canvas center to make room for the arrow.
        let ring_x = if side < 64 {
            side * 13 / 32
        } else {
            side * 55 / 128
        };
        let middle = side * side / 2;
        assert_eq!(rgba[((middle + ring_x) * 4 + 3) as usize], 0);
        // The arrow's antialiased outline reaches the central pixel at 16 px.
        let center = rgba[((middle + side / 2) * 4 + 3) as usize];
        assert!(center == 0 || (side == 16 && center <= 8));
        assert!(rgba.chunks_exact(4).any(|p| p[3] > 230));
    }
}
