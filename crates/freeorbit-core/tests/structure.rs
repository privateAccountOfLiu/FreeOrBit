use std::sync::Arc;

use freeorbit_core::{
    Document, MemorySource, StructureAnalysis, StructureField, StructureFormat,
    parse_document_structure, parse_structure,
};

fn child<'a>(analysis: &'a StructureAnalysis, name: &str) -> &'a StructureField {
    analysis
        .fields
        .iter()
        .flat_map(|field| field.children.iter())
        .find(|field| field.name == name)
        .unwrap()
}

#[test]
fn parses_complete_pe_dos_header() {
    let mut data = vec![0_u8; 64];
    data[0..2].copy_from_slice(b"MZ");
    data[2..4].copy_from_slice(&144_u16.to_le_bytes());
    data[4..6].copy_from_slice(&3_u16.to_le_bytes());
    data[60..64].copy_from_slice(&128_u32.to_le_bytes());

    let analysis = parse_structure(&data);

    assert_eq!(analysis.format, StructureFormat::Pe);
    assert_eq!(child(&analysis, "e_magic").value, "4D 5A");
    assert_eq!(child(&analysis, "e_cblp").value, "144");
    assert_eq!(child(&analysis, "e_cp").value, "3");
    assert_eq!(child(&analysis, "e_lfanew").value, "128");
}

#[test]
fn parses_complete_png_ihdr_as_big_endian() {
    let mut data = Vec::from(b"\x89PNG\r\n\x1a\n".as_slice());
    data.extend_from_slice(&13_u32.to_be_bytes());
    data.extend_from_slice(b"IHDR");
    data.extend_from_slice(&800_u32.to_be_bytes());
    data.extend_from_slice(&600_u32.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 1]);
    data.extend_from_slice(&0x1234_5678_u32.to_be_bytes());

    let analysis = parse_structure(&data);

    assert_eq!(analysis.format, StructureFormat::Png);
    assert_eq!(child(&analysis, "width").value, "800");
    assert_eq!(child(&analysis, "height").value, "600");
    assert_eq!(child(&analysis, "bit depth").value, "8");
    assert_eq!(child(&analysis, "color type").value, "6");
    assert_eq!(child(&analysis, "interlace method").value, "1");
}

#[test]
fn truncated_inputs_are_safe_and_only_report_complete_fields() {
    let pe = parse_structure(b"MZ\x90");
    assert_eq!(pe.format, StructureFormat::Pe);
    assert_eq!(pe.fields[0].size, 3);
    assert_eq!(pe.fields[0].children.len(), 1);

    for length in 0..33 {
        let mut png = Vec::from(b"\x89PNG\r\n\x1a\n".as_slice());
        png.extend_from_slice(&13_u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&[0_u8; 17]);
        png.truncate(length);
        let _ = parse_structure(&png);
    }
}

#[test]
fn unknown_format_groups_at_most_first_64_bytes() {
    let data: Vec<u8> = (0..100).collect();
    let analysis = parse_structure(&data);

    assert_eq!(analysis.format, StructureFormat::Unknown);
    assert_eq!(analysis.fields.len(), 4);
    assert!(analysis.fields.iter().all(|group| group.size == 16));
    assert_eq!(analysis.fields[3].children[15].offset, 63);
    assert_eq!(analysis.fields[3].children[15].value, "0x3F");
}

#[test]
fn reparses_edited_document_content() {
    let mut data = vec![0_u8; 64];
    data[0..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&64_u32.to_le_bytes());
    let mut document = Document::new(Arc::new(MemorySource::new(data)));

    assert_eq!(
        child(&parse_document_structure(&document).unwrap(), "e_lfanew").value,
        "64"
    );

    document.overwrite(60, &512_u32.to_le_bytes()).unwrap();

    assert_eq!(
        child(&parse_document_structure(&document).unwrap(), "e_lfanew").value,
        "512"
    );
}
