use std::sync::Arc;

use freeorbit_core::{
    Document, MemorySource, StaticFormat, StringEncoding, StringExtractionOptions, analyze_static,
};

fn pe32_fixture() -> Document {
    let nt = 0x80_usize;
    let optional = nt + 24;
    let optional_size = 224_usize;
    let section = optional + optional_size;
    let mut data = vec![0_u8; 0x800];
    data[..2].copy_from_slice(b"MZ");
    data[60..64].copy_from_slice(&(nt as u32).to_le_bytes());
    data[nt..nt + 4].copy_from_slice(b"PE\0\0");
    data[nt + 4..nt + 6].copy_from_slice(&0x014C_u16.to_le_bytes());
    data[nt + 6..nt + 8].copy_from_slice(&1_u16.to_le_bytes());
    data[nt + 8..nt + 12].copy_from_slice(&0x65AA_1234_u32.to_le_bytes());
    data[nt + 20..nt + 22].copy_from_slice(&(optional_size as u16).to_le_bytes());
    data[nt + 22..nt + 24].copy_from_slice(&0x2102_u16.to_le_bytes());

    data[optional..optional + 2].copy_from_slice(&0x10B_u16.to_le_bytes());
    data[optional + 2] = 14;
    data[optional + 16..optional + 20].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[optional + 28..optional + 32].copy_from_slice(&0x0040_0000_u32.to_le_bytes());
    data[optional + 32..optional + 36].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[optional + 36..optional + 40].copy_from_slice(&0x200_u32.to_le_bytes());
    data[optional + 56..optional + 60].copy_from_slice(&0x2000_u32.to_le_bytes());
    data[optional + 60..optional + 64].copy_from_slice(&0x200_u32.to_le_bytes());
    data[optional + 68..optional + 70].copy_from_slice(&3_u16.to_le_bytes());
    data[optional + 92..optional + 96].copy_from_slice(&16_u32.to_le_bytes());
    set_directory(&mut data, optional, 0, 0x1100, 0x80);
    set_directory(&mut data, optional, 1, 0x1180, 0x40);
    set_directory(&mut data, optional, 4, 0x700, 0x20);

    data[section..section + 8].copy_from_slice(b".rdata\0\0");
    data[section + 8..section + 12].copy_from_slice(&0x500_u32.to_le_bytes());
    data[section + 12..section + 16].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[section + 16..section + 20].copy_from_slice(&0x500_u32.to_le_bytes());
    data[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());
    data[section + 36..section + 40].copy_from_slice(&0x4000_0040_u32.to_le_bytes());

    // Export directory at RVA 0x1100 / file offset 0x300.
    data[0x30C..0x310].copy_from_slice(&0x1160_u32.to_le_bytes());
    data[0x310..0x314].copy_from_slice(&1_u32.to_le_bytes());
    data[0x314..0x318].copy_from_slice(&1_u32.to_le_bytes());
    data[0x318..0x31C].copy_from_slice(&1_u32.to_le_bytes());
    data[0x31C..0x320].copy_from_slice(&0x1140_u32.to_le_bytes());
    data[0x320..0x324].copy_from_slice(&0x1144_u32.to_le_bytes());
    data[0x324..0x328].copy_from_slice(&0x1148_u32.to_le_bytes());
    data[0x340..0x344].copy_from_slice(&0x1000_u32.to_le_bytes());
    data[0x344..0x348].copy_from_slice(&0x1170_u32.to_le_bytes());
    data[0x348..0x34A].copy_from_slice(&0_u16.to_le_bytes());
    data[0x360..0x36B].copy_from_slice(b"sample.dll\0");
    data[0x370..0x379].copy_from_slice(b"Exported\0");

    // Import descriptor and thunk table.
    data[0x380..0x384].copy_from_slice(&0x11C0_u32.to_le_bytes());
    data[0x38C..0x390].copy_from_slice(&0x11B0_u32.to_le_bytes());
    data[0x390..0x394].copy_from_slice(&0x11D0_u32.to_le_bytes());
    data[0x3B0..0x3BD].copy_from_slice(b"KERNEL32.dll\0");
    data[0x3C0..0x3C4].copy_from_slice(&0x11E0_u32.to_le_bytes());
    data[0x3D0..0x3D4].copy_from_slice(&0x11E0_u32.to_le_bytes());
    data[0x3E0..0x3E2].copy_from_slice(&3_u16.to_le_bytes());
    data[0x3E2..0x3EE].copy_from_slice(b"CreateFileW\0");

    data[0x450..0x45C].copy_from_slice("中文分析".as_bytes());
    data[0x45C] = 0;
    let mut wide_offset = 0x480;
    for unit in "文文文文".encode_utf16() {
        data[wide_offset..wide_offset + 2].copy_from_slice(&unit.to_le_bytes());
        wide_offset += 2;
    }
    data[wide_offset..wide_offset + 2].copy_from_slice(&[0, 0]);
    // A pointer in initialized data gives the wide string static-reference
    // evidence instead of accepting it solely because its bytes decode.
    data[0x420..0x424].copy_from_slice(&0x0040_1280_u32.to_le_bytes());
    let mut noise_offset = 0x4C0;
    for unit in [0x4E01_u16, 0x4E02, 0x4E03, 0x4E04] {
        data[noise_offset..noise_offset + 2].copy_from_slice(&unit.to_le_bytes());
        noise_offset += 2;
    }
    data[noise_offset..noise_offset + 2].copy_from_slice(&[0, 0]);
    Document::new(Arc::new(MemorySource::new(data)))
}

fn set_directory(data: &mut [u8], optional: usize, index: usize, address: u32, size: u32) {
    let offset = optional + 96 + index * 8;
    data[offset..offset + 4].copy_from_slice(&address.to_le_bytes());
    data[offset + 4..offset + 8].copy_from_slice(&size.to_le_bytes());
}

#[test]
fn analyzes_pe_headers_sections_imports_exports_and_strings() {
    let report = analyze_static(
        &pe32_fixture(),
        StringExtractionOptions {
            minimum_characters: 4,
            maximum_results: 1000,
            include_utf8: true,
            include_utf16: true,
            ..Default::default()
        },
        None,
    )
    .unwrap();

    assert_eq!(report.format, StaticFormat::Pe32);
    assert_eq!(report.architecture, "x86");
    assert_eq!(report.md5.len(), 32);
    assert_eq!(report.sha1.len(), 40);
    assert_eq!(report.sha256.len(), 64);
    let pe = report.pe.unwrap();
    assert!(pe.is_dll);
    assert_eq!(pe.timestamp, 0x65AA_1234);
    assert_eq!(pe.subsystem_name, "Windows CUI");
    assert_eq!(pe.sections[0].permissions, "R--");
    assert_eq!(pe.imports[0].name, "KERNEL32.dll");
    assert_eq!(
        pe.imports[0].symbols[0].name.as_deref(),
        Some("CreateFileW")
    );
    assert_eq!(pe.imports[0].symbols[0].hint, Some(3));
    assert_eq!(pe.exports[0].name.as_deref(), Some("Exported"));
    assert_eq!(pe.exports[0].ordinal, 1);
    assert_eq!(pe.authenticode_size, Some(0x20));
    assert!(pe.import_hash.is_some());
    assert!(
        report
            .strings
            .strings
            .iter()
            .any(|item| item.value == "中文分析")
    );
    assert!(report.strings.strings.iter().any(|item| {
        item.value == "CreateFileW" && item.region.as_deref() == Some("PE Import")
    }));
    let wide = report
        .strings
        .strings
        .iter()
        .filter(|item| item.offset == 0x480 && item.encoding != StringEncoding::Utf8)
        .collect::<Vec<_>>();
    assert_eq!(wide.len(), 1);
    assert_eq!(wide[0].value, "文文文文");
    assert_eq!(wide[0].encoding, StringEncoding::Utf16Le);
    assert!(
        !report
            .strings
            .strings
            .iter()
            .any(|item| item.offset == 0x4C0)
    );
}

#[test]
fn rejects_unterminated_utf8_cjk_noise() {
    let mut bytes = "随机乱码".as_bytes().to_vec();
    bytes.push(0xFF);
    let document = Document::new(Arc::new(MemorySource::new(bytes)));
    let report = analyze_static(
        &document,
        StringExtractionOptions {
            minimum_characters: 4,
            include_utf16: false,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(report.strings.strings.is_empty());
}

#[test]
fn skips_executable_sections_and_pe_headers_when_extracting_strings() {
    let mut document = pe32_fixture();
    document
        .replace(0x40, 13, b"HEADER_NOISE\0")
        .expect("fixture header should be writable");

    let report = analyze_static(
        &document,
        StringExtractionOptions {
            minimum_characters: 4,
            include_utf16: false,
            ..Default::default()
        },
        None,
    )
    .unwrap();

    assert!(
        !report
            .strings
            .strings
            .iter()
            .any(|item| item.value == "HEADER_NOISE")
    );
    assert!(
        report
            .strings
            .strings
            .iter()
            .all(|item| item.region.as_deref() != Some("PE Headers"))
    );
}
