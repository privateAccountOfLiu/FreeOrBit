use crate::Document;

use super::{NativeParser, bytes_field, group};
use crate::structure::{FieldStatus, ParseLimits, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Pdf,
        "builtin.pdf.header",
        "PDF Header",
        limits,
    );
    let scan_length = document.len().min(64);
    let (scan, _) = parser.read(0, scan_length, "pdf.header");
    let newline = scan.iter().position(|byte| matches!(byte, b'\r' | b'\n'));
    let header_length = newline.unwrap_or(scan.len()).min(32);
    if newline.is_none() && scan.len() > 32 {
        parser.diag(
            "pdf.header",
            32,
            "PDF header line exceeds 32-byte inspection limit",
        );
    }
    let mut children = vec![bytes_field(
        "header",
        "latin-1 text",
        &scan[..header_length],
        0,
        header_length as u64,
        "pdf.header.line",
        FieldStatus::Complete,
        true,
    )];
    let preview_offset = newline.map_or(header_length, |index| {
        if scan.get(index) == Some(&b'\r') && scan.get(index + 1) == Some(&b'\n') {
            index + 2
        } else {
            index + 1
        }
    });
    let preview_length = scan.len().saturating_sub(preview_offset).min(32);
    children.push(bytes_field(
        "body preview",
        "latin-1 text",
        &scan[preview_offset..preview_offset + preview_length],
        preview_offset as u64,
        preview_length as u64,
        "pdf.body_preview",
        FieldStatus::Complete,
        true,
    ));
    parser.finish(vec![group(
        "PDF",
        "PDF header",
        0,
        scan.len() as u64,
        "pdf",
        children,
    )])
}
