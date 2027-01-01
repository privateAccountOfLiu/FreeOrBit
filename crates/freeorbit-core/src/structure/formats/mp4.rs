use crate::Document;

use super::{NativeParser, be_u32, be_u64, bytes_field, group, scalar};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Mp4,
        "builtin.mp4.ftyp",
        "ISO Base Media File Type Box",
        limits,
    );
    let (head, head_status) = parser.read(0, 16, "mp4.ftyp");
    let mut children = Vec::new();
    let size32 = head.get(..4).and_then(be_u32);
    if let Some(size) = size32 {
        children.push(scalar(
            "box size",
            "u32be",
            size,
            0,
            4,
            "mp4.ftyp.size",
            ScalarType::U32be,
        ));
    }
    if let Some(kind) = head.get(4..8) {
        children.push(bytes_field(
            "box type",
            "fourcc",
            kind,
            4,
            4,
            "mp4.ftyp.type",
            FieldStatus::Complete,
            true,
        ));
    }
    let (box_size, payload_offset) = match size32 {
        Some(1) => match head.get(8..16).and_then(be_u64) {
            Some(size) => {
                children.push(scalar(
                    "extended size",
                    "u64be",
                    size,
                    8,
                    8,
                    "mp4.ftyp.extended_size",
                    ScalarType::U64be,
                ));
                (size, 16_u64)
            }
            None => (document.len(), 16),
        },
        Some(0) => (document.len(), 8),
        Some(size) => (u64::from(size), 8),
        None => (document.len(), 8),
    };
    if box_size < payload_offset.saturating_add(8) {
        parser.diag(
            "mp4.ftyp.size",
            0,
            "ftyp box is too small for mandatory fields",
        );
    } else {
        let (mandatory, mandatory_status) = parser.read(payload_offset, 8, "mp4.ftyp.brands");
        if let Some(major) = mandatory.get(..4) {
            children.push(bytes_field(
                "major brand",
                "fourcc",
                major,
                payload_offset,
                4,
                "mp4.ftyp.major_brand",
                FieldStatus::Complete,
                true,
            ));
        }
        if let Some(minor) = mandatory.get(4..8).and_then(be_u32) {
            children.push(scalar(
                "minor version",
                "u32be",
                minor,
                payload_offset + 4,
                4,
                "mp4.ftyp.minor_version",
                ScalarType::U32be,
            ));
        }
        if mandatory_status == FieldStatus::Complete {
            let compatible_bytes = box_size.saturating_sub(payload_offset + 8);
            if compatible_bytes % 4 != 0 {
                parser.diag(
                    "mp4.ftyp.compatible_brands",
                    payload_offset + 8,
                    "compatible brands do not end on a fourcc boundary",
                );
            }
            let inspected = compatible_bytes.min(64);
            if compatible_bytes > inspected {
                parser.diag(
                    "mp4.ftyp.compatible_brands",
                    payload_offset + 8 + inspected,
                    "compatible brands truncated at 64-byte parser limit",
                );
            }
            let (brands, brands_status) =
                parser.read(payload_offset + 8, inspected, "mp4.ftyp.compatible_brands");
            let brand_fields = brands
                .chunks_exact(4)
                .enumerate()
                .map(|(index, brand)| {
                    bytes_field(
                        &format!("compatible brand {index}"),
                        "fourcc",
                        brand,
                        payload_offset + 8 + index as u64 * 4,
                        4,
                        &format!("mp4.ftyp.compatible_brands[{index}]"),
                        FieldStatus::Complete,
                        true,
                    )
                })
                .collect();
            let mut brands_group = group(
                "compatible brands",
                "repeat",
                payload_offset + 8,
                inspected,
                "mp4.ftyp.compatible_brands",
                brand_fields,
            );
            if brands_status != FieldStatus::Complete {
                brands_group.status = brands_status;
            }
            children.push(brands_group);
        }
    }
    let box_truncated = box_size > document.len();
    if box_truncated {
        parser.diag(
            "mp4.ftyp",
            document.len(),
            "ftyp box extends beyond document",
        );
    }
    if head_status != FieldStatus::Complete {
        parser.diag("mp4.ftyp", head.len() as u64, "ftyp header is truncated");
    }
    let mut root = group("ftyp", "MP4 box", 0, box_size, "mp4.ftyp", children);
    if box_truncated && root.status == FieldStatus::Complete {
        root.status = FieldStatus::Truncated;
    }
    parser.finish(vec![root])
}
