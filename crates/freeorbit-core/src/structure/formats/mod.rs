mod gif;
mod jpeg;
mod mp3;
mod mp4;
mod pdf;
mod pe;
mod webp;
mod zip;

pub(crate) use gif::parse as parse_gif;
pub(crate) use jpeg::parse as parse_jpeg;
pub(crate) use mp3::parse as parse_mp3;
pub(crate) use mp4::parse as parse_mp4;
pub(crate) use pdf::parse as parse_pdf;
pub(crate) use pe::parse as parse_pe;
pub(crate) use webp::parse as parse_webp;
pub(crate) use zip::parse as parse_zip;

use crate::Document;

use super::{
    BytesDisplay, Diagnostic, FieldStatus, ParseLimits, ScalarType, StructureAnalysis,
    StructureField, StructureFormat, TemplateIdentity,
};

pub(crate) struct NativeParser<'a> {
    document: &'a Document,
    format: StructureFormat,
    identity: TemplateIdentity,
    limits: ParseLimits,
    total_read: u64,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> NativeParser<'a> {
    pub(crate) fn new(
        document: &'a Document,
        format: StructureFormat,
        id: &str,
        name: &str,
        limits: ParseLimits,
    ) -> Self {
        Self {
            document,
            format,
            identity: TemplateIdentity {
                schema_version: 1,
                id: id.into(),
                name: name.into(),
            },
            limits,
            total_read: 0,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn read(&mut self, offset: u64, length: u64, path: &str) -> (Vec<u8>, FieldStatus) {
        if length > self.limits.max_field_bytes {
            self.diag(path, offset, "max_field_bytes exceeded");
            return (Vec::new(), FieldStatus::Invalid);
        }
        let Some(total) = self.total_read.checked_add(length) else {
            self.diag(path, offset, "total read overflow");
            return (Vec::new(), FieldStatus::Invalid);
        };
        if total > self.limits.max_total_read {
            self.diag(path, offset, "max_total_read exceeded");
            return (Vec::new(), FieldStatus::Invalid);
        }
        self.total_read = total;
        let Ok(length_usize) = usize::try_from(length) else {
            self.diag(path, offset, "field size does not fit this platform");
            return (Vec::new(), FieldStatus::Invalid);
        };
        match self.document.read(offset, length_usize) {
            Ok(bytes) if bytes.len() == length_usize => (bytes, FieldStatus::Complete),
            Ok(bytes) => {
                self.diag(path, offset, "field extends beyond document");
                (bytes, FieldStatus::Truncated)
            }
            Err(_) => {
                self.diag(path, offset, "field offset is outside document");
                (Vec::new(), FieldStatus::Truncated)
            }
        }
    }

    pub(crate) fn diag(&mut self, path: &str, offset: u64, message: &str) {
        self.diagnostics.push(Diagnostic {
            path: path.into(),
            offset,
            message: message.into(),
            severity: Default::default(),
        });
    }

    pub(crate) fn finish(self, fields: Vec<StructureField>) -> StructureAnalysis {
        StructureAnalysis {
            paged_arrays: Default::default(),
            layout_arrays: Default::default(),
            record_arrays: Default::default(),
            format: self.format,
            status: status(&fields),
            fields,
            template: Some(self.identity),
            diagnostics: self.diagnostics,
        }
    }
}

pub(crate) fn field(
    name: &str,
    r#type: &str,
    value: String,
    offset: u64,
    size: u64,
    path: &str,
    status: FieldStatus,
) -> StructureField {
    StructureField {
        name: name.into(),
        r#type: r#type.into(),
        description: None,
        value,
        offset,
        size,
        children: Vec::new(),
        path: path.into(),
        status,
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

pub(crate) fn scalar(
    name: &str,
    r#type: &str,
    value: impl ToString,
    offset: u64,
    size: u64,
    path: &str,
    dtype: ScalarType,
) -> StructureField {
    let mut result = field(
        name,
        r#type,
        value.to_string(),
        offset,
        size,
        path,
        FieldStatus::Complete,
    );
    result.dtype = Some(dtype);
    result
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn bytes_field(
    name: &str,
    r#type: &str,
    bytes: &[u8],
    offset: u64,
    declared_size: u64,
    path: &str,
    status: FieldStatus,
    ascii: bool,
) -> StructureField {
    let value = if ascii {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut result = field(name, r#type, value, offset, declared_size, path, status);
    result.display = Some(if ascii {
        BytesDisplay::Ascii
    } else {
        BytesDisplay::Hex
    });
    result
}

pub(crate) fn group(
    name: &str,
    r#type: &str,
    offset: u64,
    size: u64,
    path: &str,
    children: Vec<StructureField>,
) -> StructureField {
    StructureField {
        name: name.into(),
        r#type: r#type.into(),
        description: None,
        value: String::new(),
        offset,
        size,
        status: status(&children),
        children,
        path: path.into(),
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

pub(crate) fn status(fields: &[StructureField]) -> FieldStatus {
    if fields
        .iter()
        .any(|field| field.status == FieldStatus::Invalid)
    {
        FieldStatus::Invalid
    } else if fields
        .iter()
        .any(|field| field.status == FieldStatus::Truncated)
    {
        FieldStatus::Truncated
    } else {
        FieldStatus::Complete
    }
}

pub(crate) fn be_u16(bytes: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(..2)?.try_into().ok()?))
}

pub(crate) fn be_u32(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(crate) fn le_u16(bytes: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?))
}

pub(crate) fn le_u32(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(crate) fn le_u64(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?))
}

pub(crate) fn be_u64(bytes: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(..8)?.try_into().ok()?))
}
