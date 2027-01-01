use freeorbit_core::{
    FieldStatus, ScalarType, StructureAnalysis, StructureField, StructureFormat, parse_structure,
};

fn field<'a>(analysis: &'a StructureAnalysis, path: &str) -> &'a StructureField {
    fn find<'a>(fields: &'a [StructureField], path: &str) -> Option<&'a StructureField> {
        fields.iter().find_map(|field| {
            (field.path == path)
                .then_some(field)
                .or_else(|| find(&field.children, path))
        })
    }
    find(&analysis.fields, path).unwrap_or_else(|| panic!("missing field {path}"))
}

fn pe_fixture(pe64: bool) -> Vec<u8> {
    let nt = 0x80_usize;
    let optional_size = if pe64 { 240_usize } else { 224_usize };
    let section = nt + 4 + 20 + optional_size;
    let mut data = vec![0_u8; 0x400];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&(nt as u32).to_le_bytes());
    data[nt..nt + 4].copy_from_slice(b"PE\0\0");
    data[nt + 4..nt + 6].copy_from_slice(&(if pe64 { 0x8664_u16 } else { 0x014C }).to_le_bytes());
    data[nt + 6..nt + 8].copy_from_slice(&1_u16.to_le_bytes());
    data[nt + 8..nt + 12].copy_from_slice(&0x1234_5678_u32.to_le_bytes());
    data[nt + 20..nt + 22].copy_from_slice(&(optional_size as u16).to_le_bytes());
    data[nt + 22..nt + 24].copy_from_slice(&0x2022_u16.to_le_bytes());

    let optional = nt + 24;
    data[optional..optional + 2]
        .copy_from_slice(&(if pe64 { 0x20B_u16 } else { 0x10B }).to_le_bytes());
    data[optional + 16..optional + 20].copy_from_slice(&0x1234_u32.to_le_bytes());
    if pe64 {
        data[optional + 24..optional + 32]
            .copy_from_slice(&0x0000_0001_4000_0000_u64.to_le_bytes());
        data[optional + 108..optional + 112].copy_from_slice(&16_u32.to_le_bytes());
    } else {
        data[optional + 28..optional + 32].copy_from_slice(&0x0040_0000_u32.to_le_bytes());
        data[optional + 92..optional + 96].copy_from_slice(&16_u32.to_le_bytes());
    }
    data[optional + 32..optional + 36].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[optional + 36..optional + 40].copy_from_slice(&0x200_u32.to_le_bytes());
    data[optional + 56..optional + 60].copy_from_slice(&0x3000_u32.to_le_bytes());
    data[optional + 60..optional + 64].copy_from_slice(&0x200_u32.to_le_bytes());
    data[optional + 68..optional + 70].copy_from_slice(&3_u16.to_le_bytes());
    data[optional + 70..optional + 72].copy_from_slice(&0x8160_u16.to_le_bytes());

    data[section..section + 8].copy_from_slice(b".text\0\0\0");
    data[section + 8..section + 12].copy_from_slice(&0x180_u32.to_le_bytes());
    data[section + 12..section + 16].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[section + 16..section + 20].copy_from_slice(&0x200_u32.to_le_bytes());
    data[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());
    data[section + 36..section + 40].copy_from_slice(&0x6000_0020_u32.to_le_bytes());
    data
}

#[test]
fn parses_pe32_headers_and_section_table() {
    let analysis = parse_structure(&pe_fixture(false));
    assert_eq!(analysis.format, StructureFormat::Pe);
    assert_eq!(analysis.template.as_ref().unwrap().id, "builtin.pe.headers");
    assert_eq!(
        field(&analysis, "nt_headers.coff_header.machine").value,
        "332"
    );
    assert_eq!(
        field(&analysis, "nt_headers.optional_header").r#type,
        "IMAGE_OPTIONAL_HEADER32"
    );
    assert_eq!(
        field(
            &analysis,
            "nt_headers.optional_header.address_of_entry_point"
        )
        .value,
        "4660"
    );
    assert_eq!(
        field(&analysis, "nt_headers.optional_header.image_base").value,
        "4194304"
    );
    assert_eq!(
        field(&analysis, "nt_headers.sections[0].name")
            .value
            .trim_end_matches('\0'),
        ".text"
    );
    assert_eq!(
        field(&analysis, "nt_headers.sections[0].pointer_to_raw_data").offset,
        0x18C
    );
}

#[test]
fn parses_pe32_plus_image_base_as_u64() {
    let analysis = parse_structure(&pe_fixture(true));
    let optional = field(&analysis, "nt_headers.optional_header");
    assert_eq!(optional.r#type, "IMAGE_OPTIONAL_HEADER64");
    let image_base = field(&analysis, "nt_headers.optional_header.image_base");
    assert_eq!(image_base.value, "5368709120");
    assert_eq!(image_base.dtype, Some(ScalarType::U64le));
}

#[test]
fn invalid_nt_signature_stops_before_coff_parsing() {
    let mut data = pe_fixture(false);
    data[0x80..0x84].copy_from_slice(b"PX\0\0");
    let analysis = parse_structure(&data);
    assert_eq!(
        field(&analysis, "nt_headers.signature").status,
        FieldStatus::Invalid
    );
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("PE\\0\\0"))
    );
    assert!(
        !analysis
            .fields
            .iter()
            .any(|item| item.path == "nt_headers.coff_header")
    );
}

#[test]
fn pe_prefixes_and_out_of_range_nt_offsets_are_safe() {
    let fixture = pe_fixture(true);
    for length in 2..=fixture.len() {
        let analysis = parse_structure(&fixture[..length]);
        assert_eq!(analysis.format, StructureFormat::Pe);
    }
    let mut data = vec![0_u8; 64];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
    let analysis = parse_structure(&data);
    assert_eq!(
        field(&analysis, "nt_headers.signature").status,
        FieldStatus::Truncated
    );
}

#[test]
fn reports_section_raw_data_beyond_document() {
    let mut data = pe_fixture(false);
    data.truncate(0x300);
    let analysis = parse_structure(&data);
    assert_eq!(
        field(&analysis, "nt_headers.sections[0]").status,
        FieldStatus::Truncated
    );
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|item| item.message.contains("raw data extends"))
    );
}
