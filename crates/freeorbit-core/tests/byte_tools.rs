use std::sync::Arc;

use freeorbit_core::{ByteTool, ByteToolError, Document, Fill, MemorySource};

fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}

#[test]
fn fill_modes_wrap_in_both_directions() {
    let mut constant = document(&[0; 4]);
    constant
        .apply_byte_tool(0..4, ByteTool::Fill(Fill::Constant(0xA5)))
        .unwrap();
    assert_eq!(constant.read(0, 4).unwrap(), [0xA5; 4]);

    let mut increment = document(&[0; 4]);
    increment
        .apply_byte_tool(0..4, ByteTool::Fill(Fill::Increment(0xFE)))
        .unwrap();
    assert_eq!(increment.read(0, 4).unwrap(), [0xFE, 0xFF, 0, 1]);

    let mut decrement = document(&[0; 4]);
    decrement
        .apply_byte_tool(0..4, ByteTool::Fill(Fill::Decrement(1)))
        .unwrap();
    assert_eq!(decrement.read(0, 4).unwrap(), [1, 0, 0xFF, 0xFE]);
}

#[test]
fn bitwise_tools_transform_each_byte() {
    let cases = [
        (ByteTool::Xor(0x0F), vec![0xFF, 0x5A]),
        (ByteTool::And(0x0F), vec![0x00, 0x05]),
        (ByteTool::Or(0x0F), vec![0xFF, 0x5F]),
        (ByteTool::Not, vec![0x0F, 0xAA]),
    ];
    for (tool, expected) in cases {
        let mut document = document(&[0xF0, 0x55]);
        document.apply_byte_tool(0..2, tool).unwrap();
        assert_eq!(document.read(0, 2).unwrap(), expected);
    }
}

#[test]
fn rotate_left_rotates_each_byte() {
    let mut document = document(&[0b1000_0001, 0b0100_0010]);
    document
        .apply_byte_tool(0..2, ByteTool::RotateLeft(1))
        .unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0b0000_0011, 0b1000_0100]);
}

#[test]
fn swaps_two_and_four_byte_words() {
    let mut two = document(&[0, 1, 2, 3]);
    two.apply_byte_tool(0..4, ByteTool::SwapEndianWords(2))
        .unwrap();
    assert_eq!(two.read(0, 4).unwrap(), [1, 0, 3, 2]);

    let mut four = document(&[0, 1, 2, 3, 4, 5, 6, 7]);
    four.apply_byte_tool(0..8, ByteTool::SwapEndianWords(4))
        .unwrap();
    assert_eq!(four.read(0, 8).unwrap(), [3, 2, 1, 0, 7, 6, 5, 4]);
}

#[test]
fn tool_crosses_piece_boundaries_and_is_one_undo_edit() {
    let mut document = document(b"abcdefgh");
    document.replace(2, 2, b"XY").unwrap();
    let before_tool = document.read(0, 8).unwrap();

    document.apply_byte_tool(1..7, ByteTool::Xor(0x20)).unwrap();
    assert_eq!(document.read(0, 8).unwrap(), b"aBxyEFGh");
    assert!(document.undo().unwrap());
    assert_eq!(document.read(0, 8).unwrap(), before_tool);
    assert!(document.redo().unwrap());
    assert_eq!(document.read(0, 8).unwrap(), b"aBxyEFGh");
}

#[test]
fn rejects_invalid_ranges_and_parameters_without_editing() {
    let mut document = document(&[0; 8]);
    let reversed_start = 7_u64;
    let reversed_end = document.len() - 2;
    let reversed = reversed_start..reversed_end;

    assert!(matches!(
        document.apply_byte_tool(reversed, ByteTool::Not),
        Err(ByteToolError::InvalidRange)
    ));
    assert!(matches!(
        document.apply_byte_tool(0..9, ByteTool::Not),
        Err(ByteToolError::InvalidRange)
    ));
    assert!(matches!(
        document.apply_byte_tool(0..8, ByteTool::RotateLeft(8)),
        Err(ByteToolError::InvalidRotateCount(8))
    ));
    assert!(matches!(
        document.apply_byte_tool(0..8, ByteTool::SwapEndianWords(3)),
        Err(ByteToolError::InvalidWordSize(3))
    ));
    assert!(matches!(
        document.apply_byte_tool(1..7, ByteTool::SwapEndianWords(2)),
        Err(ByteToolError::UnalignedWordRange { .. })
    ));
    assert!(matches!(
        document.apply_byte_tool(0..6, ByteTool::SwapEndianWords(4)),
        Err(ByteToolError::UnalignedWordRange { .. })
    ));
    assert!(!document.can_undo());
}
