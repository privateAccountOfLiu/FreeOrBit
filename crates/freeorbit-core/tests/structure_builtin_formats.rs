use std::{path::PathBuf, sync::Arc};

use freeorbit_core::{
    Document, FieldStatus, MemorySource, ScalarType, StructureAnalysis, StructureField,
    StructureFormat, parse_document_structure, parse_structure,
};

fn at<'a>(analysis: &'a StructureAnalysis, path: &str) -> &'a StructureField {
    fn find<'a>(fields: &'a [StructureField], path: &str) -> Option<&'a StructureField> {
        fields.iter().find_map(|field| {
            if field.path == path {
                Some(field)
            } else {
                find(&field.children, path)
            }
        })
    }
    find(&analysis.fields, path).unwrap()
}

fn has_path(fields: &[StructureField], path: &str) -> bool {
    fields
        .iter()
        .any(|field| field.path == path || has_path(&field.children, path))
}

fn assert_identity(analysis: &StructureAnalysis, format: StructureFormat, id: &str) {
    assert_eq!(analysis.format, format);
    let identity = analysis.template.as_ref().unwrap();
    assert_eq!(identity.id, id);
    assert_eq!(identity.schema_version, 1);
}

#[test]
fn parses_seven_builtin_golden_headers() {
    let jpeg = parse_structure(b"\xff\xd8\xff\xe0\x00\x06ABCD");
    assert_identity(&jpeg, StructureFormat::Jpeg, "builtin.jpeg.header");
    assert_eq!(
        (
            at(&jpeg, "jpeg.segment_length").offset,
            at(&jpeg, "jpeg.segment_length").size,
            at(&jpeg, "jpeg.segment_length").value.as_str(),
            at(&jpeg, "jpeg.segment_length").dtype
        ),
        (4, 2, "6", Some(ScalarType::U16be))
    );
    assert_eq!(
        (
            at(&jpeg, "jpeg.payload_preview").offset,
            at(&jpeg, "jpeg.payload_preview").size
        ),
        (6, 4)
    );

    let gif = parse_structure(b"GIF89a\x20\x03\x58\x02\x91\x02\x00");
    assert_identity(&gif, StructureFormat::Gif, "builtin.gif.header");
    assert_eq!(
        (
            at(&gif, "gif.width").offset,
            at(&gif, "gif.width").size,
            at(&gif, "gif.width").value.as_str()
        ),
        (6, 2, "800")
    );
    assert_eq!(at(&gif, "gif.height").value, "600");

    let webp = parse_structure(b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00DATA");
    assert_identity(&webp, StructureFormat::WebP, "builtin.webp.header");
    assert_eq!(
        (
            at(&webp, "webp.chunk.type").offset,
            at(&webp, "webp.chunk.type").value.as_str()
        ),
        (12, "VP8 ")
    );
    assert_eq!(
        (
            at(&webp, "webp.chunk.preview").offset,
            at(&webp, "webp.chunk.preview").size
        ),
        (20, 4)
    );

    let mut zip = b"PK\x03\x04\x14\x00\x00\x08\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x05\x00\x02\x00".to_vec();
    zip.extend_from_slice(b"a.txtXY");
    let zip = parse_structure(&zip);
    assert_identity(&zip, StructureFormat::Zip, "builtin.zip.local_header");
    assert_eq!(
        (
            at(&zip, "zip.local_header.filename").offset,
            at(&zip, "zip.local_header.filename").size,
            at(&zip, "zip.local_header.filename").value.as_str()
        ),
        (30, 5, "a.txt")
    );
    assert_eq!(
        (
            at(&zip, "zip.local_header.extra").offset,
            at(&zip, "zip.local_header.extra").size
        ),
        (35, 2)
    );

    let pdf = parse_structure(b"%PDF-1.7\r\n1 0 obj");
    assert_identity(&pdf, StructureFormat::Pdf, "builtin.pdf.header");
    assert_eq!(
        (
            at(&pdf, "pdf.header.line").offset,
            at(&pdf, "pdf.header.line").value.as_str()
        ),
        (0, "%PDF-1.7")
    );
    assert_eq!(
        (
            at(&pdf, "pdf.body_preview").offset,
            at(&pdf, "pdf.body_preview").value.as_str()
        ),
        (10, "1 0 obj")
    );

    let mp4 = parse_structure(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41");
    assert_identity(&mp4, StructureFormat::Mp4, "builtin.mp4.ftyp");
    assert_eq!(
        (
            at(&mp4, "mp4.ftyp.major_brand").offset,
            at(&mp4, "mp4.ftyp.major_brand").size,
            at(&mp4, "mp4.ftyp.major_brand").value.as_str()
        ),
        (8, 4, "isom")
    );
    assert_eq!(at(&mp4, "mp4.ftyp.compatible_brands").children.len(), 2);

    let mp3 = parse_structure(b"ID3\x04\x00\x00\x00\x00\x00\x04DATA");
    assert_identity(&mp3, StructureFormat::Mp3, "builtin.mp3.header");
    assert_eq!(
        (
            at(&mp3, "mp3.id3.size").offset,
            at(&mp3, "mp3.id3.size").size,
            at(&mp3, "mp3.id3.size").value.as_str()
        ),
        (6, 4, "4")
    );
    assert_eq!(
        (
            at(&mp3, "mp3.id3.preview").offset,
            at(&mp3, "mp3.id3.preview").size
        ),
        (10, 4)
    );
}

#[test]
fn all_short_prefixes_are_safe() {
    let fixtures: &[&[u8]] = &[
        b"\xff\xd8\xff\xe0\x00\x06ABCD",
        b"GIF89a\x20\x03\x58\x02\x91\x02\x00",
        b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00DATA",
        b"PK\x03\x04\x14\x00\x00\x00",
        b"%PDF-1.7\nbody",
        b"\x00\x00\x00\x18ftypisom\x00\x00\x00\x00isommp41",
        b"ID3\x04\x00\x00\x00\x00\x00\x04DATA",
    ];
    for fixture in fixtures {
        for length in 0..=fixture.len() {
            let _ = parse_structure(&fixture[..length]);
        }
    }
}

#[test]
fn content_beats_deceptive_extension() {
    let document = Document::with_path(
        Arc::new(MemorySource::new(b"%PDF-1.7\n".to_vec())),
        PathBuf::from("fake.jpg"),
    );
    assert_eq!(
        parse_document_structure(&document).unwrap().format,
        StructureFormat::Pdf
    );
}

#[test]
fn format_specific_regressions_are_bounded_and_diagnostic() {
    for length in 16..20 {
        let mut webp = b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00".to_vec();
        webp.truncate(length);
        let _ = parse_structure(&webp);
    }

    let standalone = parse_structure(b"\xff\xd8\xff\xd9");
    assert!(!has_path(&standalone.fields, "jpeg.segment_length"));
    let invalid_marker = parse_structure(b"\xff\xd8\x00\xe0\x00\x10payload");
    assert_eq!(
        at(&invalid_marker, "jpeg.marker").status,
        FieldStatus::Invalid
    );
    assert!(!has_path(&invalid_marker.fields, "jpeg.segment_length"));

    let invalid_id3 = parse_structure(b"ID3\x04\x00\x00\x80\x00\x00\x00");
    assert_eq!(
        at(&invalid_id3, "mp3.id3.size").status,
        FieldStatus::Invalid
    );
    assert!(
        invalid_id3
            .diagnostics
            .iter()
            .any(|item| item.message.contains("syncsafe"))
    );

    let mut zip = vec![0; 32];
    zip[..4].copy_from_slice(b"PK\x03\x04");
    zip[26..28].copy_from_slice(&5_u16.to_le_bytes());
    let zip = parse_structure(&zip);
    assert_eq!(
        at(&zip, "zip.local_header.filename").status,
        FieldStatus::Truncated
    );
    assert!(
        zip.diagnostics
            .iter()
            .any(|item| item.message.contains("filename is truncated"))
    );

    let mp4 = parse_structure(
        b"\x00\x00\x00\x01ftyp\x00\x00\x00\x00\x00\x00\x00\x20isom\x00\x00\x00\x00isommp41",
    );
    assert_eq!(at(&mp4, "mp4.ftyp.extended_size").value, "32");
    assert_eq!(at(&mp4, "mp4.ftyp.major_brand").offset, 16);

    assert_eq!(
        parse_structure(&[0xff, 0xe0, 0x00, 0x00]).format,
        StructureFormat::Unknown
    );
    assert_eq!(
        parse_structure(&[0xff, 0xfb, 0x90, 0x64]).format,
        StructureFormat::Mp3
    );
}
