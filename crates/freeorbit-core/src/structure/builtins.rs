use std::sync::OnceLock;

use crate::Document;

use super::{
    BytesDisplay, CompiledTemplate, FieldStatus, ParseLimits, ScalarType, StructureAnalysis,
    StructureField, StructureFormat, TemplateDocument, TemplateField, TemplateFieldKind,
    TemplateMatcher, compile_template, parse_document_with_template,
};

pub(crate) const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn parse_builtin(
    document: &Document,
    template: &CompiledTemplate,
    format: StructureFormat,
) -> StructureAnalysis {
    let mut analysis = parse_document_with_template(document, template, ParseLimits::default());
    analysis.format = format;
    retain_complete(&mut analysis.fields);
    if let Some(signature) = analysis.fields.first_mut() {
        signature.r#type = "signature".into();
    }
    if let Some(root) = analysis
        .fields
        .iter_mut()
        .find(|field| field.name == "IHDR")
    {
        root.size = document.len().saturating_sub(8).min(25);
        root.r#type = "PNG chunk".into();
        if let Some(field) = root.children.iter_mut().find(|field| field.name == "type") {
            field.r#type = "fourcc".into();
        }
    }
    analysis
}

pub(crate) fn parse_png(document: &Document, _limits: ParseLimits) -> StructureAnalysis {
    let has_ihdr = document
        .read(12, 4)
        .is_ok_and(|bytes| bytes.as_slice() == b"IHDR");
    let mut analysis = if has_ihdr {
        parse_builtin(document, png_template(), StructureFormat::Png)
    } else {
        parse_builtin(document, png_signature_template(), StructureFormat::Png)
    };
    retain_complete(&mut analysis.fields);
    analysis
}

fn retain_complete(fields: &mut Vec<StructureField>) {
    fields.retain_mut(|field| {
        retain_complete(&mut field.children);
        !field.children.is_empty()
            || field.status == FieldStatus::Complete
            || matches!(field.r#type.as_str(), "struct" | "repeat")
    });
}

pub(crate) fn parse_unknown(document: &Document) -> StructureAnalysis {
    let data = document
        .read(0, document.len().min(64) as usize)
        .unwrap_or_default();
    let mut fields = Vec::new();
    for start in (0..data.len()).step_by(16) {
        let end = (start + 16).min(data.len());
        let children = (start..end)
            .map(|offset| StructureField {
                name: format!("byte_{offset:02X}"),
                r#type: "u8".into(),
                description: None,
                value: format!("0x{:02X}", data[offset]),
                offset: offset as u64,
                size: 1,
                children: Vec::new(),
                path: format!("bytes_{start:02X}.byte_{offset:02X}"),
                status: FieldStatus::Complete,
                dtype: Some(ScalarType::U8),
                display: None,
                display_value: None,
                bit_slice: None,
            })
            .collect();
        fields.push(StructureField {
            name: format!("Bytes 0x{start:02X}-0x{:02X}", end - 1),
            r#type: "byte group".into(),
            description: None,
            value: String::new(),
            offset: start as u64,
            size: (end - start) as u64,
            children,
            path: format!("bytes_{start:02X}"),
            status: FieldStatus::Complete,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        });
    }
    StructureAnalysis {
        paged_arrays: Default::default(),
        layout_arrays: Default::default(),
        record_arrays: Default::default(),
        format: StructureFormat::Unknown,
        fields,
        template: None,
        status: FieldStatus::Complete,
        diagnostics: Vec::new(),
    }
}

fn png_template() -> &'static CompiledTemplate {
    static TEMPLATE: OnceLock<CompiledTemplate> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        compile_template(TemplateDocument {
            schema_version: 1,
            id: "builtin.png_ihdr".into(),
            name: "PNG IHDR".into(),
            definitions: Default::default(),
            types: Default::default(),
            matchers: vec![
                TemplateMatcher::Magic {
                    offset: 0,
                    hex: "89504E470D0A1A0A".into(),
                },
                TemplateMatcher::Magic {
                    offset: 12,
                    hex: "49484452".into(),
                },
            ],
            fields: vec![
                bytes("signature", "PNG signature", 0, 8),
                structure(
                    "ihdr",
                    "IHDR",
                    8,
                    Some(25),
                    vec![
                        scalar("length", "length", 0, ScalarType::U32be),
                        bytes("type", "type", 4, 4),
                        scalar("width", "width", 8, ScalarType::U32be),
                        scalar("height", "height", 12, ScalarType::U32be),
                        scalar("bit_depth", "bit depth", 16, ScalarType::U8),
                        scalar("color_type", "color type", 17, ScalarType::U8),
                        scalar("compression", "compression method", 18, ScalarType::U8),
                        scalar("filter", "filter method", 19, ScalarType::U8),
                        scalar("interlace", "interlace method", 20, ScalarType::U8),
                        scalar("crc", "CRC", 21, ScalarType::U32be),
                    ],
                ),
            ],
        })
        .expect("valid built-in PNG template")
    })
}

fn png_signature_template() -> &'static CompiledTemplate {
    static TEMPLATE: OnceLock<CompiledTemplate> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        compile_template(TemplateDocument {
            schema_version: 1,
            id: "builtin.png".into(),
            name: "PNG".into(),
            definitions: Default::default(),
            types: Default::default(),
            matchers: vec![TemplateMatcher::Magic {
                offset: 0,
                hex: "89504E470D0A1A0A".into(),
            }],
            fields: vec![bytes("signature", "PNG signature", 0, 8)],
        })
        .expect("valid PNG signature template")
    })
}

fn scalar(id: &str, name: &str, at: u64, dtype: ScalarType) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: name.into(),
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Scalar { dtype },
    }
}
fn bytes(id: &str, name: &str, at: u64, length: u64) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: name.into(),
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Bytes {
            length,
            display: BytesDisplay::Hex,
            length_from: None,
        },
    }
}
fn structure(
    id: &str,
    name: &str,
    at: u64,
    size: Option<u64>,
    fields: Vec<TemplateField>,
) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: name.into(),
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind: TemplateFieldKind::Struct { size, fields },
    }
}
