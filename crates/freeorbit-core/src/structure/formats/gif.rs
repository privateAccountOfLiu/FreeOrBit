use crate::Document;

use super::{NativeParser, bytes_field, group, le_u16, scalar};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Gif,
        "builtin.gif.header",
        "GIF Header",
        limits,
    );
    let (data, status) = parser.read(0, 13, "gif.header");
    let mut children = Vec::new();
    let signature = &data[..data.len().min(3)];
    children.push(bytes_field(
        "signature",
        "signature",
        signature,
        0,
        3,
        "gif.signature",
        complete(signature.len(), 3),
        true,
    ));
    if data.len() > 3 {
        let version = &data[3..data.len().min(6)];
        children.push(bytes_field(
            "version",
            "ascii",
            version,
            3,
            3,
            "gif.version",
            complete(version.len(), 3),
            true,
        ));
    }
    if let Some(value) = data.get(6..8).and_then(le_u16) {
        children.push(scalar(
            "width",
            "u16le",
            value,
            6,
            2,
            "gif.width",
            ScalarType::U16le,
        ));
    }
    if let Some(value) = data.get(8..10).and_then(le_u16) {
        children.push(scalar(
            "height",
            "u16le",
            value,
            8,
            2,
            "gif.height",
            ScalarType::U16le,
        ));
    }
    if let Some(&packed) = data.get(10) {
        children.push(scalar(
            "packed fields",
            "u8",
            packed,
            10,
            1,
            "gif.packed",
            ScalarType::U8,
        ));
        children.push(scalar(
            "global color table flag",
            "bit",
            packed >> 7,
            10,
            1,
            "gif.packed.global_color_table",
            ScalarType::U8,
        ));
        children.push(scalar(
            "color resolution",
            "bits",
            ((packed >> 4) & 7) + 1,
            10,
            1,
            "gif.packed.color_resolution",
            ScalarType::U8,
        ));
        children.push(scalar(
            "sort flag",
            "bit",
            (packed >> 3) & 1,
            10,
            1,
            "gif.packed.sort",
            ScalarType::U8,
        ));
        children.push(scalar(
            "color table size",
            "entries",
            1_u16 << ((packed & 7) + 1),
            10,
            1,
            "gif.packed.table_size",
            ScalarType::U16le,
        ));
    }
    if let Some(&value) = data.get(11) {
        children.push(scalar(
            "background color index",
            "u8",
            value,
            11,
            1,
            "gif.background_color_index",
            ScalarType::U8,
        ));
    }
    if let Some(&value) = data.get(12) {
        children.push(scalar(
            "pixel aspect ratio",
            "u8",
            value,
            12,
            1,
            "gif.pixel_aspect_ratio",
            ScalarType::U8,
        ));
    }
    if status != FieldStatus::Complete {
        parser.diag(
            "gif.header",
            data.len() as u64,
            "logical screen descriptor is truncated",
        );
    }
    parser.finish(vec![group(
        "GIF header",
        "GIF logical screen descriptor",
        0,
        13.min(document.len()),
        "gif",
        children,
    )])
}

fn complete(actual: usize, expected: usize) -> FieldStatus {
    if actual == expected {
        FieldStatus::Complete
    } else {
        FieldStatus::Truncated
    }
}
