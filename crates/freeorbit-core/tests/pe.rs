use std::sync::Arc;

use freeorbit_core::{Document, MemorySource, PeKind, parse_pe_image};

fn fixture(pe64: bool) -> Document {
    let nt = 0x80_usize;
    let optional_size = if pe64 { 240_usize } else { 224_usize };
    let section = nt + 24 + optional_size;
    let mut data = vec![0_u8; 0x600];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&(nt as u32).to_le_bytes());
    data[nt..nt + 4].copy_from_slice(b"PE\0\0");
    data[nt + 4..nt + 6].copy_from_slice(&(if pe64 { 0x8664_u16 } else { 0x014C }).to_le_bytes());
    data[nt + 6..nt + 8].copy_from_slice(&1_u16.to_le_bytes());
    data[nt + 20..nt + 22].copy_from_slice(&(optional_size as u16).to_le_bytes());
    let optional = nt + 24;
    data[optional..optional + 2]
        .copy_from_slice(&(if pe64 { 0x20B_u16 } else { 0x10B }).to_le_bytes());
    data[optional + 16..optional + 20].copy_from_slice(&0x1010_u32.to_le_bytes());
    data[optional + 60..optional + 64].copy_from_slice(&0x200_u32.to_le_bytes());
    let directory_count_offset = if pe64 { 108 } else { 92 };
    let directory_offset = if pe64 { 112 } else { 96 };
    data[optional + directory_count_offset..optional + directory_count_offset + 4]
        .copy_from_slice(&2_u32.to_le_bytes());
    data[optional + directory_offset..optional + directory_offset + 4]
        .copy_from_slice(&0x120_u32.to_le_bytes());
    data[optional + directory_offset + 4..optional + directory_offset + 8]
        .copy_from_slice(&40_u32.to_le_bytes());
    if pe64 {
        data[optional + 24..optional + 32]
            .copy_from_slice(&0x0000_0001_4000_0000_u64.to_le_bytes());
    } else {
        data[optional + 28..optional + 32].copy_from_slice(&0x0040_0000_u32.to_le_bytes());
    }
    data[section..section + 8].copy_from_slice(b".text\0\0\0");
    data[section + 8..section + 12].copy_from_slice(&0x300_u32.to_le_bytes());
    data[section + 12..section + 16].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[section + 16..section + 20].copy_from_slice(&0x200_u32.to_le_bytes());
    data[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());
    data[section + 36..section + 40].copy_from_slice(&0x6000_0020_u32.to_le_bytes());
    Document::new(Arc::new(MemorySource::new(data)))
}

#[test]
fn parses_pe32_and_maps_entry_point() {
    let image = parse_pe_image(&fixture(false)).unwrap();
    assert_eq!(image.kind, PeKind::Pe32);
    assert_eq!(image.machine, 0x014C);
    assert_eq!(image.image_base, 0x0040_0000);
    assert_eq!(image.entry_point_file_offset(), Some(0x210));
    assert_eq!(
        image.virtual_address_for_file_offset(0x210),
        Some(0x0040_1010)
    );
    assert_eq!(image.file_offset_to_rva(0x250), Some(0x1050));
    assert_eq!(image.rva_to_file_offset(0x1050), Some(0x250));
}

#[test]
fn parses_pe32_plus_and_maps_headers() {
    let image = parse_pe_image(&fixture(true)).unwrap();
    assert_eq!(image.kind, PeKind::Pe32Plus);
    assert_eq!(image.machine, 0x8664);
    assert_eq!(image.image_base, 0x0000_0001_4000_0000);
    assert_eq!(image.rva_to_file_offset(0x100), Some(0x100));
    assert_eq!(image.file_offset_to_rva(0x100), Some(0x100));
    assert_eq!(image.data_directory(0), Some((0x120, 40)));
    assert_eq!(image.data_directory(1), None);
}

#[test]
fn rejects_virtual_tail_without_raw_bytes() {
    let image = parse_pe_image(&fixture(false)).unwrap();
    assert_eq!(image.rva_to_file_offset(0x1250), None);
    assert_eq!(image.file_offset_to_rva(0x500), None);
}

#[test]
fn rejects_invalid_and_truncated_headers() {
    let invalid = Document::new(Arc::new(MemorySource::new(b"not a PE".to_vec())));
    assert!(parse_pe_image(&invalid).is_err());
    let document = fixture(false);
    let bytes = document.read(0, 0x90).unwrap();
    let truncated = Document::new(Arc::new(MemorySource::new(bytes)));
    assert!(parse_pe_image(&truncated).is_err());
}
