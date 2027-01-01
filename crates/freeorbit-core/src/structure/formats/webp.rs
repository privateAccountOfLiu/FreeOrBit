use crate::Document;

use super::{NativeParser, bytes_field, group, le_u32, scalar};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::WebP,
        "builtin.webp.header",
        "WebP Header",
        limits,
    );
    let (head, status) = parser.read(0, 20, "webp.header");
    let mut children = Vec::new();
    add_ascii(&mut children, &head, 0, 4, "RIFF", "webp.riff");
    if let Some(size) = head.get(4..8).and_then(le_u32) {
        children.push(scalar(
            "RIFF size",
            "u32le",
            size,
            4,
            4,
            "webp.riff_size",
            ScalarType::U32le,
        ));
    }
    add_ascii(&mut children, &head, 8, 4, "format", "webp.format");
    if head.len() >= 20 {
        add_ascii(
            &mut children,
            &head,
            12,
            4,
            "first chunk type",
            "webp.chunk.type",
        );
        let chunk_size = le_u32(&head[16..20]).unwrap();
        children.push(scalar(
            "first chunk size",
            "u32le",
            chunk_size,
            16,
            4,
            "webp.chunk.size",
            ScalarType::U32le,
        ));
        let preview_size = u64::from(chunk_size).min(32);
        let (preview, mut preview_status) = parser.read(20, preview_size, "webp.chunk.preview");
        let chunk_end = 20_u64.saturating_add(u64::from(chunk_size));
        if document.len() < chunk_end {
            preview_status = FieldStatus::Truncated;
        }
        children.push(bytes_field(
            "chunk preview",
            "bytes",
            &preview,
            20,
            preview_size,
            "webp.chunk.preview",
            preview_status,
            false,
        ));
        if document.len() < chunk_end {
            parser.diag("webp.chunk", 20, "first chunk extends beyond document");
        }
    } else if status != FieldStatus::Complete {
        parser.diag("webp.chunk", 12, "first chunk header is truncated");
    }
    parser.finish(vec![group(
        "WebP",
        "RIFF WebP header",
        0,
        document.len().min(52),
        "webp",
        children,
    )])
}

fn add_ascii(
    fields: &mut Vec<crate::structure::StructureField>,
    data: &[u8],
    offset: usize,
    length: usize,
    name: &str,
    path: &str,
) {
    if offset >= data.len() {
        return;
    }
    let bytes = &data[offset..data.len().min(offset + length)];
    fields.push(bytes_field(
        name,
        "fourcc",
        bytes,
        offset as u64,
        length as u64,
        path,
        if bytes.len() == length {
            FieldStatus::Complete
        } else {
            FieldStatus::Truncated
        },
        true,
    ));
}
