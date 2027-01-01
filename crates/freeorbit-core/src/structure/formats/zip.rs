use crate::Document;

use super::{NativeParser, bytes_field, group, le_u16, le_u32, scalar};
use crate::structure::{FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureFormat};

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Zip,
        "builtin.zip.local_header",
        "ZIP Local File Header",
        limits,
    );
    let (head, head_status) = parser.read(0, 30, "zip.local_header");
    let mut children = Vec::new();
    let signature = &head[..head.len().min(4)];
    children.push(bytes_field(
        "signature",
        "signature",
        signature,
        0,
        4,
        "zip.local_header.signature",
        complete(signature.len(), 4),
        false,
    ));
    add_u16(&mut children, &head, 4, "version needed", "version_needed");
    add_u16(&mut children, &head, 6, "flags", "flags");
    add_u16(
        &mut children,
        &head,
        8,
        "compression method",
        "compression_method",
    );
    add_u16(
        &mut children,
        &head,
        10,
        "modification time",
        "modification_time",
    );
    add_u16(
        &mut children,
        &head,
        12,
        "modification date",
        "modification_date",
    );
    add_u32(&mut children, &head, 14, "CRC-32", "crc32");
    add_u32(
        &mut children,
        &head,
        18,
        "compressed size",
        "compressed_size",
    );
    add_u32(
        &mut children,
        &head,
        22,
        "uncompressed size",
        "uncompressed_size",
    );
    add_u16(
        &mut children,
        &head,
        26,
        "filename length",
        "filename_length",
    );
    add_u16(
        &mut children,
        &head,
        28,
        "extra field length",
        "extra_length",
    );

    if head.len() == 30 {
        let flags = le_u16(&head[6..8]).unwrap();
        let filename_length = u64::from(le_u16(&head[26..28]).unwrap());
        let extra_length = u64::from(le_u16(&head[28..30]).unwrap());
        let (filename, filename_status) =
            parser.read(30, filename_length, "zip.local_header.filename");
        let filename_value = if flags & 0x0800 != 0 {
            match String::from_utf8(filename.clone()) {
                Ok(value) => value,
                Err(_) => {
                    parser.diag(
                        "zip.local_header.filename",
                        30,
                        "UTF-8 flag is set but filename is not valid UTF-8",
                    );
                    String::from_utf8_lossy(&filename).into_owned()
                }
            }
        } else {
            String::from_utf8_lossy(&filename).into_owned()
        };
        let mut filename_field = bytes_field(
            "filename",
            if flags & 0x0800 != 0 {
                "utf-8"
            } else {
                "lossy text"
            },
            &filename,
            30,
            filename_length,
            "zip.local_header.filename",
            filename_status,
            true,
        );
        filename_field.value = filename_value;
        children.push(filename_field);
        let extra_offset = 30_u64.checked_add(filename_length);
        if let Some(extra_offset) = extra_offset {
            let (extra, extra_status) =
                parser.read(extra_offset, extra_length, "zip.local_header.extra");
            children.push(bytes_field(
                "extra field",
                "bytes",
                &extra,
                extra_offset,
                extra_length,
                "zip.local_header.extra",
                extra_status,
                false,
            ));
        } else {
            parser.diag("zip.local_header.extra", 30, "extra field offset overflow");
        }
        if filename_status != FieldStatus::Complete {
            parser.diag("zip.local_header.filename", 30, "filename is truncated");
        }
    } else if head_status != FieldStatus::Complete {
        parser.diag(
            "zip.local_header",
            head.len() as u64,
            "fixed local file header is truncated",
        );
    }
    let declared_size = if head.len() == 30 {
        30_u64
            .checked_add(u64::from(le_u16(&head[26..28]).unwrap()))
            .and_then(|size| size.checked_add(u64::from(le_u16(&head[28..30]).unwrap())))
            .unwrap_or(30)
    } else {
        30
    };
    parser.finish(vec![group(
        "local file header",
        "ZIP local file header",
        0,
        declared_size,
        "zip.local_header",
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

fn add_u16(
    fields: &mut Vec<crate::structure::StructureField>,
    data: &[u8],
    offset: usize,
    name: &str,
    id: &str,
) {
    if let Some(value) = data.get(offset..offset + 2).and_then(le_u16) {
        fields.push(scalar(
            name,
            "u16le",
            value,
            offset as u64,
            2,
            &format!("zip.local_header.{id}"),
            ScalarType::U16le,
        ));
    }
}

fn add_u32(
    fields: &mut Vec<crate::structure::StructureField>,
    data: &[u8],
    offset: usize,
    name: &str,
    id: &str,
) {
    if let Some(value) = data.get(offset..offset + 4).and_then(le_u32) {
        fields.push(scalar(
            name,
            "u32le",
            value,
            offset as u64,
            4,
            &format!("zip.local_header.{id}"),
            ScalarType::U32le,
        ));
    }
}
