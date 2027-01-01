use super::*;
use freeorbit_core::MemorySource;
use std::sync::Arc;

#[test]
fn manual_byte_tool_ranges_are_half_open_and_bounded() {
    assert_eq!(parse_byte_tool_range("0x10", "32", 64), Ok((16, 32)));
    assert!(parse_byte_tool_range("5", "5", 64).is_err());
    assert!(parse_byte_tool_range("0", "65", 64).is_err());
    assert!(parse_byte_tool_range("nope", "10", 64).is_err());
}

#[test]
fn manual_range_transform_is_one_undo_and_invalid_ranges_do_not_modify() {
    let mut document = Document::new(Arc::new(MemorySource::new(vec![0, 1, 2, 3])));
    let mut tool = ByteOperations {
        manual_range: true,
        range_start: "1".into(),
        range_end: "3".into(),
        ..Default::default()
    };
    tool.apply(&mut document, None, ByteTool::Xor(0xFF))
        .unwrap();
    assert_eq!(document.read(0, 4).unwrap(), vec![0, 254, 253, 3]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 4).unwrap(), vec![0, 1, 2, 3]);
    assert!(!document.can_undo());
    tool.range_end = "10".into();
    assert!(tool.apply(&mut document, None, ByteTool::Not).is_err());
    assert_eq!(document.read(0, 4).unwrap(), vec![0, 1, 2, 3]);
}

#[test]
fn fill_uses_selection_only_and_operand_handles_both_prefix_cases() {
    let mut document = Document::new(Arc::new(MemorySource::new(vec![0; 4])));
    ByteOperations::fill_selection(&mut document, Some((1, 3)), 0xFF).unwrap();
    assert_eq!(document.read(0, 4).unwrap(), vec![0, 255, 255, 0]);
    document.undo().unwrap();
    assert!(ByteOperations::fill_selection(&mut document, None, 0).is_err());
    let mut tool = ByteOperations::default();
    for operand in ["ff", "0xff", "0XFF"] {
        tool.operand = operand.into();
        assert_eq!(tool.parse_operand(), Some(255));
    }
    tool.operand = "100".into();
    assert!(tool.parse_operand().is_none());
    assert!(tool.take_error().is_some());
}
