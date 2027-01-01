use crate::Document;

use super::{NativeParser, bytes_field, group, le_u16, le_u32, le_u64, scalar};
use crate::structure::{
    FieldStatus, ParseLimits, ScalarType, StructureAnalysis, StructureField, StructureFormat,
};

const DOS_HEADER_SIZE: u64 = 64;
const COFF_HEADER_SIZE: u64 = 20;
const SECTION_HEADER_SIZE: u64 = 40;

pub(crate) fn parse(document: &Document, limits: ParseLimits) -> StructureAnalysis {
    let mut parser = NativeParser::new(
        document,
        StructureFormat::Pe,
        "builtin.pe.headers",
        "PE Headers",
        limits,
    );
    let (dos, dos_status) = parser.read(0, DOS_HEADER_SIZE, "dos_header");
    let mut fields = vec![dos_header(&dos, dos_status, document.len())];
    let Some(nt_offset) = dos.get(60..64).and_then(le_u32).map(u64::from) else {
        return parser.finish(fields);
    };
    let Some(coff_offset) = nt_offset.checked_add(4) else {
        parser.diag("nt_headers", nt_offset, "NT header offset overflow");
        return parser.finish(fields);
    };

    let (signature, signature_status) = parser.read(nt_offset, 4, "nt_headers.signature");
    let mut signature_field = bytes_field(
        "signature",
        "signature",
        &signature,
        nt_offset,
        4,
        "nt_headers.signature",
        signature_status,
        false,
    );
    if signature_status == FieldStatus::Complete && signature.as_slice() != b"PE\0\0" {
        signature_field.status = FieldStatus::Invalid;
        parser.diag(
            "nt_headers.signature",
            nt_offset,
            "expected PE\\0\\0 signature",
        );
    }
    if signature_field.status != FieldStatus::Complete {
        fields.push(group(
            "NT headers",
            "IMAGE_NT_HEADERS",
            nt_offset,
            4,
            "nt_headers",
            vec![signature_field],
        ));
        return parser.finish(fields);
    }

    let (coff, coff_status) = parser.read(coff_offset, COFF_HEADER_SIZE, "nt_headers.coff_header");
    let coff_fields = coff_header(&coff, coff_offset);
    let mut coff_group = group(
        "COFF header",
        "IMAGE_FILE_HEADER",
        coff_offset,
        COFF_HEADER_SIZE,
        "nt_headers.coff_header",
        coff_fields,
    );
    if coff_status != FieldStatus::Complete {
        coff_group.status = coff_status;
    }

    let mut nt_children = vec![signature_field, coff_group];
    if coff_status == FieldStatus::Complete {
        let section_count = le_u16(&coff[2..4]).unwrap();
        let optional_size = u64::from(le_u16(&coff[16..18]).unwrap());
        let optional_offset = coff_offset + COFF_HEADER_SIZE;
        let (optional, optional_status) =
            parser.read(optional_offset, optional_size, "nt_headers.optional_header");
        let optional_group = optional_header(
            &mut parser,
            &optional,
            optional_offset,
            optional_size,
            optional_status,
        );
        nt_children.push(optional_group);

        if let Some(section_offset) = optional_offset.checked_add(optional_size) {
            let sections = section_headers(
                &mut parser,
                document.len(),
                section_offset,
                section_count,
                limits,
            );
            nt_children.push(sections);
        } else {
            parser.diag(
                "nt_headers.sections",
                optional_offset,
                "section table offset overflow",
            );
        }
    }
    let nt_size = nt_children
        .iter()
        .map(|field| field.offset.saturating_add(field.size))
        .max()
        .unwrap_or(nt_offset)
        .saturating_sub(nt_offset);
    fields.push(group(
        "NT headers",
        "IMAGE_NT_HEADERS",
        nt_offset,
        nt_size,
        "nt_headers",
        nt_children,
    ));
    parser.finish(fields)
}

fn dos_header(data: &[u8], read_status: FieldStatus, document_len: u64) -> StructureField {
    let mut children = Vec::new();
    if let Some(value) = data.get(..2) {
        children.push(bytes_field(
            "e_magic",
            "signature",
            value,
            0,
            2,
            "dos_header.e_magic",
            FieldStatus::Complete,
            false,
        ));
    }
    for (offset, name) in [
        (2, "e_cblp"),
        (4, "e_cp"),
        (6, "e_crlc"),
        (8, "e_cparhdr"),
        (10, "e_minalloc"),
        (12, "e_maxalloc"),
        (14, "e_ss"),
        (16, "e_sp"),
        (18, "e_csum"),
        (20, "e_ip"),
        (22, "e_cs"),
        (24, "e_lfarlc"),
        (26, "e_ovno"),
        (36, "e_oemid"),
        (38, "e_oeminfo"),
    ] {
        add_u16(
            &mut children,
            data,
            offset,
            name,
            &format!("dos_header.{name}"),
            0,
        );
    }
    add_bytes(
        &mut children,
        data,
        28,
        8,
        "e_res",
        "u16[4]",
        "dos_header.e_res",
        0,
    );
    add_bytes(
        &mut children,
        data,
        40,
        20,
        "e_res2",
        "u16[10]",
        "dos_header.e_res2",
        0,
    );
    add_u32(
        &mut children,
        data,
        60,
        "e_lfanew",
        "dos_header.e_lfanew",
        0,
    );
    let mut root = group(
        "PE DOS Header",
        "IMAGE_DOS_HEADER",
        0,
        document_len.min(DOS_HEADER_SIZE),
        "dos_header",
        children,
    );
    if read_status != FieldStatus::Complete {
        root.status = read_status;
    }
    root
}

fn coff_header(data: &[u8], base: u64) -> Vec<StructureField> {
    let mut fields = Vec::new();
    add_u16(
        &mut fields,
        data,
        0,
        "Machine",
        "nt_headers.coff_header.machine",
        base,
    );
    add_u16(
        &mut fields,
        data,
        2,
        "NumberOfSections",
        "nt_headers.coff_header.number_of_sections",
        base,
    );
    add_u32(
        &mut fields,
        data,
        4,
        "TimeDateStamp",
        "nt_headers.coff_header.time_date_stamp",
        base,
    );
    add_u32(
        &mut fields,
        data,
        8,
        "PointerToSymbolTable",
        "nt_headers.coff_header.pointer_to_symbol_table",
        base,
    );
    add_u32(
        &mut fields,
        data,
        12,
        "NumberOfSymbols",
        "nt_headers.coff_header.number_of_symbols",
        base,
    );
    add_u16(
        &mut fields,
        data,
        16,
        "SizeOfOptionalHeader",
        "nt_headers.coff_header.size_of_optional_header",
        base,
    );
    add_u16(
        &mut fields,
        data,
        18,
        "Characteristics",
        "nt_headers.coff_header.characteristics",
        base,
    );
    fields
}

fn optional_header(
    parser: &mut NativeParser<'_>,
    data: &[u8],
    base: u64,
    declared_size: u64,
    read_status: FieldStatus,
) -> StructureField {
    let mut fields = Vec::new();
    let magic = data.get(..2).and_then(le_u16);
    add_u16(
        &mut fields,
        data,
        0,
        "Magic",
        "nt_headers.optional_header.magic",
        base,
    );
    add_u32(
        &mut fields,
        data,
        16,
        "AddressOfEntryPoint",
        "nt_headers.optional_header.address_of_entry_point",
        base,
    );
    match magic {
        Some(0x10B) => add_u32(
            &mut fields,
            data,
            28,
            "ImageBase",
            "nt_headers.optional_header.image_base",
            base,
        ),
        Some(0x20B) => add_u64(
            &mut fields,
            data,
            24,
            "ImageBase",
            "nt_headers.optional_header.image_base",
            base,
        ),
        Some(value) => parser.diag(
            "nt_headers.optional_header.magic",
            base,
            &format!("unsupported optional header magic 0x{value:04X}"),
        ),
        None => {}
    }
    add_u32(
        &mut fields,
        data,
        32,
        "SectionAlignment",
        "nt_headers.optional_header.section_alignment",
        base,
    );
    add_u32(
        &mut fields,
        data,
        36,
        "FileAlignment",
        "nt_headers.optional_header.file_alignment",
        base,
    );
    add_u32(
        &mut fields,
        data,
        56,
        "SizeOfImage",
        "nt_headers.optional_header.size_of_image",
        base,
    );
    add_u32(
        &mut fields,
        data,
        60,
        "SizeOfHeaders",
        "nt_headers.optional_header.size_of_headers",
        base,
    );
    add_u16(
        &mut fields,
        data,
        68,
        "Subsystem",
        "nt_headers.optional_header.subsystem",
        base,
    );
    add_u16(
        &mut fields,
        data,
        70,
        "DllCharacteristics",
        "nt_headers.optional_header.dll_characteristics",
        base,
    );
    let rva_offset = if magic == Some(0x20B) { 108 } else { 92 };
    add_u32(
        &mut fields,
        data,
        rva_offset,
        "NumberOfRvaAndSizes",
        "nt_headers.optional_header.number_of_rva_and_sizes",
        base,
    );
    let mut result = group(
        "optional header",
        match magic {
            Some(0x10B) => "IMAGE_OPTIONAL_HEADER32",
            Some(0x20B) => "IMAGE_OPTIONAL_HEADER64",
            _ => "IMAGE_OPTIONAL_HEADER",
        },
        base,
        declared_size,
        "nt_headers.optional_header",
        fields,
    );
    if read_status != FieldStatus::Complete {
        result.status = read_status;
    } else if !matches!(magic, Some(0x10B | 0x20B)) {
        result.status = FieldStatus::Invalid;
    }
    result
}

fn section_headers(
    parser: &mut NativeParser<'_>,
    document_len: u64,
    base: u64,
    declared_count: u16,
    limits: ParseLimits,
) -> StructureField {
    let node_limit = limits.max_nodes.saturating_sub(50) / 11;
    let count = u64::from(declared_count)
        .min(limits.max_repeat)
        .min(node_limit);
    if count < u64::from(declared_count) {
        parser.diag(
            "nt_headers.sections",
            base,
            "section count exceeds parser limits",
        );
    }
    let mut sections = Vec::new();
    for index in 0..count {
        let Some(offset) = base.checked_add(index.saturating_mul(SECTION_HEADER_SIZE)) else {
            parser.diag(
                "nt_headers.sections",
                base,
                "section header offset overflow",
            );
            break;
        };
        let path = format!("nt_headers.sections[{index}]");
        let (data, read_status) = parser.read(offset, SECTION_HEADER_SIZE, &path);
        let mut fields = Vec::new();
        add_bytes(
            &mut fields,
            &data,
            0,
            8,
            "Name",
            "ASCII[8]",
            &format!("{path}.name"),
            offset,
        );
        add_u32(
            &mut fields,
            &data,
            8,
            "VirtualSize",
            &format!("{path}.virtual_size"),
            offset,
        );
        add_u32(
            &mut fields,
            &data,
            12,
            "VirtualAddress",
            &format!("{path}.virtual_address"),
            offset,
        );
        add_u32(
            &mut fields,
            &data,
            16,
            "SizeOfRawData",
            &format!("{path}.size_of_raw_data"),
            offset,
        );
        add_u32(
            &mut fields,
            &data,
            20,
            "PointerToRawData",
            &format!("{path}.pointer_to_raw_data"),
            offset,
        );
        add_u32(
            &mut fields,
            &data,
            36,
            "Characteristics",
            &format!("{path}.characteristics"),
            offset,
        );
        let mut section = group(
            &format!("section {index}"),
            "IMAGE_SECTION_HEADER",
            offset,
            SECTION_HEADER_SIZE,
            &path,
            fields,
        );
        if read_status != FieldStatus::Complete {
            section.status = read_status;
        }
        if let (Some(raw_size), Some(raw_offset)) = (
            data.get(16..20).and_then(le_u32),
            data.get(20..24).and_then(le_u32),
        ) && u64::from(raw_offset)
            .checked_add(u64::from(raw_size))
            .is_none_or(|end| end > document_len)
        {
            parser.diag(
                &format!("{path}.pointer_to_raw_data"),
                offset + 20,
                "section raw data extends beyond document",
            );
            section.status = FieldStatus::Truncated;
        }
        sections.push(section);
        if read_status != FieldStatus::Complete {
            break;
        }
    }
    group(
        "section table",
        "IMAGE_SECTION_HEADER[]",
        base,
        count.saturating_mul(SECTION_HEADER_SIZE),
        "nt_headers.sections",
        sections,
    )
}

#[allow(clippy::too_many_arguments)]
fn add_bytes(
    fields: &mut Vec<StructureField>,
    data: &[u8],
    offset: usize,
    size: usize,
    name: &str,
    kind: &str,
    path: &str,
    base: u64,
) {
    if let Some(bytes) = data.get(offset..offset + size) {
        fields.push(bytes_field(
            name,
            kind,
            bytes,
            base + offset as u64,
            size as u64,
            path,
            FieldStatus::Complete,
            kind.starts_with("ASCII"),
        ));
    }
}

fn add_u16(
    fields: &mut Vec<StructureField>,
    data: &[u8],
    offset: usize,
    name: &str,
    path: &str,
    base: u64,
) {
    if let Some(value) = data.get(offset..offset + 2).and_then(le_u16) {
        fields.push(scalar(
            name,
            "u16le",
            value,
            base + offset as u64,
            2,
            path,
            ScalarType::U16le,
        ));
    }
}

fn add_u32(
    fields: &mut Vec<StructureField>,
    data: &[u8],
    offset: usize,
    name: &str,
    path: &str,
    base: u64,
) {
    if let Some(value) = data.get(offset..offset + 4).and_then(le_u32) {
        fields.push(scalar(
            name,
            "u32le",
            value,
            base + offset as u64,
            4,
            path,
            ScalarType::U32le,
        ));
    }
}

fn add_u64(
    fields: &mut Vec<StructureField>,
    data: &[u8],
    offset: usize,
    name: &str,
    path: &str,
    base: u64,
) {
    if let Some(value) = data.get(offset..offset + 8).and_then(le_u64) {
        fields.push(scalar(
            name,
            "u64le",
            value,
            base + offset as u64,
            8,
            path,
            ScalarType::U64le,
        ));
    }
}
