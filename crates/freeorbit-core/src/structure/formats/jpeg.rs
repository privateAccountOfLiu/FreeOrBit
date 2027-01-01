use crate::Document;

use super::{NativeParser, be_u16, bytes_field, group};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Jpeg,
        "builtin.jpeg.header",
        "JPEG Header",
        limits,
    );
    let (head, head_status) = parser.read(0, 4, "jpeg");
    let mut children = Vec::new();
    let soi = &head[..head.len().min(2)];
    children.push(bytes_field(
        "SOI",
        "signature",
        soi,
        0,
        2,
        "jpeg.soi",
        if soi.len() == 2 {
            FieldStatus::Complete
        } else {
            FieldStatus::Truncated
        },
        false,
    ));
    if let Some(marker) = head.get(2..4) {
        children.push(bytes_field(
            "marker",
            "JPEG marker",
            marker,
            2,
            2,
            "jpeg.marker",
            FieldStatus::Complete,
            false,
        ));
        let code = marker[1];
        let standalone = code == 0x01 || (0xd0..=0xd9).contains(&code);
        if marker[0] != 0xff {
            parser.diag("jpeg.marker", 2, "JPEG marker must start with 0xFF");
            children.last_mut().unwrap().status = FieldStatus::Invalid;
        } else if !standalone {
            let (length_bytes, length_status) = parser.read(4, 2, "jpeg.segment_length");
            children.push(bytes_field(
                "segment length",
                "u16be",
                &length_bytes,
                4,
                2,
                "jpeg.segment_length",
                length_status,
                false,
            ));
            if let Some(length) = be_u16(&length_bytes) {
                children.last_mut().unwrap().value = length.to_string();
                children.last_mut().unwrap().dtype = Some(ScalarType::U16be);
                if length < 2 {
                    parser.diag(
                        "jpeg.segment_length",
                        4,
                        "segment length is smaller than its length field",
                    );
                    children.last_mut().unwrap().status = FieldStatus::Invalid;
                } else {
                    let payload_size = u64::from(length - 2);
                    let preview_size = payload_size.min(32);
                    let (preview, mut status) =
                        parser.read(6, preview_size, "jpeg.payload_preview");
                    let segment_end = 6_u64.saturating_add(payload_size);
                    if document.len() < segment_end {
                        status = FieldStatus::Truncated;
                    }
                    children.push(bytes_field(
                        "payload preview",
                        "bytes",
                        &preview,
                        6,
                        preview_size,
                        "jpeg.payload_preview",
                        status,
                        false,
                    ));
                    if document.len() < segment_end {
                        parser.diag("jpeg.segment", 6, "JPEG segment extends beyond document");
                    }
                }
            }
        }
    } else if head_status != FieldStatus::Complete {
        parser.diag("jpeg.marker", 2, "first marker is truncated");
    }
    let size = children
        .iter()
        .map(|field| field.offset.saturating_add(field.size))
        .max()
        .unwrap_or(0)
        .min(document.len());
    parser.finish(vec![group(
        "JPEG",
        "JPEG header",
        0,
        size,
        "jpeg",
        children,
    )])
}
