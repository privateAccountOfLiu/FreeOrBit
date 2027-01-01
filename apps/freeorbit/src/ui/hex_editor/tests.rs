use super::interaction::{
    PointerAction, apply_pointer, structure_field_contains, structure_field_tooltip,
};
use super::*;
use crate::ui::panels::structure::FieldInfo as StructureFieldInfo;
#[test]
fn sparse_sized_document_render_only_reads_the_visible_window() {
    use freeorbit_core::{ByteSource, SourceCapabilities, SourceError, SourceId};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct LargeSource {
        id: SourceId,
        largest_read: AtomicUsize,
    }
    impl ByteSource for LargeSource {
        fn id(&self) -> SourceId {
            self.id
        }
        fn len(&self) -> u64 {
            1_u64 << 40
        }
        fn capabilities(&self) -> SourceCapabilities {
            SourceCapabilities::READ_ONLY
        }
        fn read_at(&self, offset: u64, bytes: &mut [u8]) -> Result<usize, SourceError> {
            self.largest_read.fetch_max(bytes.len(), Ordering::Relaxed);
            assert!(
                bytes.len() <= 4096,
                "Hex rendering must not read a complete source"
            );
            let count = bytes.len().min(self.len().saturating_sub(offset) as usize);
            bytes[..count].fill(0x61);
            Ok(count)
        }
    }
    let source = Arc::new(LargeSource {
        id: SourceId::new(),
        largest_read: AtomicUsize::new(0),
    });
    let mut tab = DocumentTab::untitled(1);
    tab.document = freeorbit_core::Document::new(source.clone());
    tab.view.first_row = ((1_u64 << 40) - 4096) / 16;
    tab.reveal_cursor = false;
    let context = egui::Context::default();
    context
        .run_ui(Default::default(), |ui| {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                |ui| {
                    assert!(
                        show(
                            ui,
                            &mut tab,
                            Language::English,
                            RowWidthPolicy::Bytes16,
                            &mut None,
                            &[]
                        )
                        .is_none()
                    );
                },
            );
        })
        .drop_without_applying_deltas();
    assert!(source.largest_read.load(Ordering::Relaxed) > 0);
    assert!(tab.view.first_row > 0);
    assert_eq!(tab.document.len(), 1_u64 << 40);
}
fn tab(length: usize) -> DocumentTab {
    let mut tab = DocumentTab::untitled(1);
    tab.document = freeorbit_core::Document::new(std::sync::Arc::new(
        freeorbit_core::MemorySource::new(vec![0; length]),
    ));
    tab
}
#[test]
fn rendered_hex_headers_bytes_and_ascii_stay_centered_in_their_cells() {
    use egui::epaint::Shape;
    for (columns, width, scale) in [
        (8, 480., 2.),
        (8, 635., 1.),
        (16, 930., 1.25),
        (32, 1591., 1.5),
        (16, 517., 1.),
    ] {
        let mut tab = tab(columns);
        tab.document = freeorbit_core::Document::new(std::sync::Arc::new(
            freeorbit_core::MemorySource::new(vec![b'A'; columns]),
        ));
        let ctx = egui::Context::default();
        crate::ui::theme::configure(&ctx);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 260.),
            )),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut layout = None;
        let frame = ctx.run_ui(input, |ui| {
            let font = FontId::monospace(BYTE_FONT_SIZE);
            let (cw, line) =
                ui.fonts_mut(|fonts| (fonts.glyph_width(&font, '0'), fonts.row_height(&font)));
            layout = Some(HexLayout::new(
                cw,
                line,
                columns as u64,
                ui.available_width() - 32.,
            ));
            show(
                ui,
                &mut tab,
                Language::English,
                RowWidthPolicy::Bytes16,
                &mut Some(columns as u64),
                &[],
            );
        });
        let layout = layout.unwrap();
        if columns == 8 {
            assert!(layout.width <= width - 32. + 0.5);
        }
        let positions = |name: &str| {
            frame
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    Shape::Text(text) if text.galley.text() == name => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let origin = positions("ADDRESS")[0].left() - layout.address_x;
        let bytes = positions("41");
        let ascii = positions("A");
        assert_eq!(bytes.len(), columns);
        assert_eq!(ascii.len(), columns);
        for column in 0..columns {
            let header = positions(&format!("{column:02X}"))[0];
            let hx = origin + layout.hex_byte_x(column) + layout.hex_stride / 2.;
            let ax = origin + layout.ascii_byte_x(column) + layout.ascii_stride / 2.;
            assert_eq!(header.center().x, bytes[column].center().x);
            assert_eq!(bytes[column].center().y, ascii[column].center().y);
            // Allow at most one physical pixel for snapping a glyph to the pixel grid.
            for (actual, expected) in [(header.center().x, hx), (ascii[column].center().x, ax)] {
                assert!(
                    (actual - expected).abs() * scale <= 1.01,
                    "width {width}, column {column}, {actual} vs {expected}"
                );
            }
        }
        frame.drop_without_applying_deltas();
    }
}
#[test]
fn drag_shift_and_context_selection_preserve_original_semantics() {
    let mut tab = tab(20);
    apply_pointer(&mut tab, PointerAction::StartDrag(2));
    apply_pointer(&mut tab, PointerAction::Drag(5));
    apply_pointer(&mut tab, PointerAction::EndDrag);
    assert_eq!(tab.selection(), Some((2, 6)));
    assert!(!tab.dragging_selection);
    apply_pointer(&mut tab, PointerAction::Click(8, true));
    assert_eq!(tab.selection(), Some((2, 9)));
    apply_pointer(&mut tab, PointerAction::Context(4));
    assert_eq!(tab.selection(), Some((2, 9)));
    apply_pointer(&mut tab, PointerAction::Context(12));
    assert_eq!(tab.view.cursor, 12);
    assert_eq!(tab.selection(), None);
}
#[test]
fn row_selection_stops_at_document_end_and_invalid_hits_do_nothing() {
    let mut tab = tab(20);
    tab.view.bytes_per_row = 16;
    apply_pointer(&mut tab, PointerAction::Row(18));
    assert_eq!(tab.selection(), Some((16, 20)));
    apply_pointer(&mut tab, PointerAction::Click(20, false));
    assert_eq!(tab.selection(), Some((16, 20)));
    apply_pointer(&mut tab, PointerAction::Click(3, false));
    assert_eq!(tab.selection(), None);
    assert_eq!(tab.view.cursor, 3);
}
#[test]
fn structure_highlight_uses_half_open_bounded_ranges() {
    let field = StructureFieldInfo {
        name: "Field".to_owned(),
        r#type: "u32le".to_owned(),
        value: "1".to_owned(),
        offset: 10,
        size: 4,
        path: "root.field".to_owned(),
        status: freeorbit_core::FieldStatus::Complete,
        dtype: Some(freeorbit_core::ScalarType::U32le),
        display: None,
        bit_slice: None,
    };
    assert!(!structure_field_contains(&field, 9));
    assert!(structure_field_contains(&field, 10));
    assert!(structure_field_contains(&field, 13));
    assert!(!structure_field_contains(&field, 14));
    assert!(structure_field_tooltip(&field).contains("root.field"));
}
