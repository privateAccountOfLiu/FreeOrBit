use crate::Document;

use super::{NativeParser, bytes_field, group, scalar};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Mp3,
        "builtin.mp3.header",
        "MP3 Header",
        limits,
    );
    let (head, head_status) = parser.read(0, 10, "mp3.header");
    let mut children = Vec::new();
    if head.starts_with(b"ID3") {
        children.push(bytes_field(
            "identifier",
            "signature",
            &head[..3],
            0,
            3,
            "mp3.id3.identifier",
            FieldStatus::Complete,
            true,
        ));
        if let Some(version) = head.get(3..5) {
            children.push(bytes_field(
                "version",
                "bytes",
                version,
                3,
                2,
                "mp3.id3.version",
                FieldStatus::Complete,
                false,
            ));
        }
        if let Some(&flags) = head.get(5) {
            children.push(scalar(
                "flags",
                "u8",
                flags,
                5,
                1,
                "mp3.id3.flags",
                ScalarType::U8,
            ));
        }
        if let Some(size_bytes) = head.get(6..10) {
            if size_bytes.iter().any(|byte| byte & 0x80 != 0) {
                parser.diag(
                    "mp3.id3.size",
                    6,
                    "invalid syncsafe size: high bit must be clear in every byte",
                );
                children.push(bytes_field(
                    "tag size",
                    "syncsafe u28",
                    size_bytes,
                    6,
                    4,
                    "mp3.id3.size",
                    FieldStatus::Invalid,
                    false,
                ));
            } else {
                let tag_size = size_bytes
                    .iter()
                    .fold(0_u32, |value, byte| (value << 7) | u32::from(*byte));
                children.push(scalar(
                    "tag size",
                    "syncsafe u28",
                    tag_size,
                    6,
                    4,
                    "mp3.id3.size",
                    ScalarType::U32be,
                ));
                let preview_size = u64::from(tag_size).min(32);
                let (preview, mut preview_status) =
                    parser.read(10, preview_size, "mp3.id3.preview");
                let tag_end = 10_u64.saturating_add(u64::from(tag_size));
                if document.len() < tag_end {
                    preview_status = FieldStatus::Truncated;
                }
                children.push(bytes_field(
                    "tag preview",
                    "bytes",
                    &preview,
                    10,
                    preview_size,
                    "mp3.id3.preview",
                    preview_status,
                    false,
                ));
                if document.len() < tag_end {
                    parser.diag("mp3.id3", document.len(), "ID3 tag extends beyond document");
                }
            }
        } else if head_status != FieldStatus::Complete {
            parser.diag("mp3.id3", head.len() as u64, "ID3 header is truncated");
        }
        parser.finish(vec![group(
            "ID3",
            "ID3v2 header",
            0,
            document.len().min(42),
            "mp3.id3",
            children,
        )])
    } else {
        let available = head.len().min(4);
        let status = if available >= 4 {
            FieldStatus::Complete
        } else {
            FieldStatus::Truncated
        };
        children.push(bytes_field(
            "MPEG frame header",
            "MPEG audio header",
            &head[..available],
            0,
            4,
            "mp3.mpeg.header",
            status,
            false,
        ));
        if available < 4 {
            parser.diag(
                "mp3.mpeg.header",
                available as u64,
                "MPEG audio header is truncated",
            );
        }
        parser.finish(vec![group(
            "MPEG audio",
            "MPEG audio frame",
            0,
            4,
            "mp3.mpeg",
            children,
        )])
    }
}
