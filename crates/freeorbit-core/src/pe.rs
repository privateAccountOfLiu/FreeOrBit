use thiserror::Error;

use crate::{ByteView, DocumentError};

const MAX_SECTIONS: u16 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeKind {
    Pe32,
    Pe32Plus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeSection {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_offset: u32,
    pub characteristics: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeImage {
    pub kind: PeKind,
    pub machine: u16,
    pub image_base: u64,
    pub entry_point_rva: u32,
    pub size_of_headers: u32,
    pub sections: Vec<PeSection>,
    pub data_directories: [Option<(u32, u32)>; 16],
}

impl PeImage {
    pub fn entry_point_file_offset(&self) -> Option<u64> {
        self.rva_to_file_offset(self.entry_point_rva)
    }

    pub fn rva_to_file_offset(&self, rva: u32) -> Option<u64> {
        if rva < self.size_of_headers {
            return Some(u64::from(rva));
        }
        self.sections.iter().find_map(|section| {
            let span = section.virtual_size.max(section.raw_size);
            let relative = rva.checked_sub(section.virtual_address)?;
            (relative < span && relative < section.raw_size)
                .then(|| u64::from(section.raw_offset) + u64::from(relative))
        })
    }

    pub fn file_offset_to_rva(&self, offset: u64) -> Option<u32> {
        if offset < u64::from(self.size_of_headers) {
            return u32::try_from(offset).ok();
        }
        self.sections.iter().find_map(|section| {
            let relative = offset.checked_sub(u64::from(section.raw_offset))?;
            (relative < u64::from(section.raw_size)).then(|| {
                u64::from(section.virtual_address)
                    .checked_add(relative)
                    .and_then(|rva| u32::try_from(rva).ok())
            })?
        })
    }

    pub fn virtual_address_for_file_offset(&self, offset: u64) -> Option<u64> {
        self.file_offset_to_rva(offset)
            .and_then(|rva| self.image_base.checked_add(u64::from(rva)))
    }

    pub fn data_directory(&self, index: usize) -> Option<(u32, u32)> {
        self.data_directories.get(index).copied().flatten()
    }
}

#[derive(Debug, Error)]
pub enum PeError {
    #[error("document is not a valid PE image: {0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Document(#[from] DocumentError),
}

pub fn parse_pe_image(document: &dyn ByteView) -> Result<PeImage, PeError> {
    let dos = exact(document, 0, 64)?;
    if dos.get(..2) != Some(b"MZ") {
        return Err(PeError::Invalid("missing MZ signature"));
    }
    let nt_offset = u64::from(le_u32(&dos[60..64]));
    let signature = exact(document, nt_offset, 4)?;
    if signature.as_slice() != b"PE\0\0" {
        return Err(PeError::Invalid("missing PE signature"));
    }
    let coff_offset = nt_offset
        .checked_add(4)
        .ok_or(PeError::Invalid("COFF header offset overflow"))?;
    let coff = exact(document, coff_offset, 20)?;
    let machine = le_u16(&coff[..2]);
    let section_count = le_u16(&coff[2..4]);
    if section_count > MAX_SECTIONS {
        return Err(PeError::Invalid("section count exceeds parser limit"));
    }
    let optional_size = u64::from(le_u16(&coff[16..18]));
    let optional_offset = coff_offset + 20;
    let optional = exact(document, optional_offset, optional_size)?;
    let magic = optional
        .get(..2)
        .map(le_u16)
        .ok_or(PeError::Invalid("optional header is truncated"))?;
    let (kind, image_base) = match magic {
        0x10B => (
            PeKind::Pe32,
            u64::from(read_u32(&optional, 28, "PE32 image base is truncated")?),
        ),
        0x20B => (
            PeKind::Pe32Plus,
            read_u64(&optional, 24, "PE32+ image base is truncated")?,
        ),
        _ => return Err(PeError::Invalid("unsupported optional header magic")),
    };
    let entry_point_rva = read_u32(&optional, 16, "entry point is truncated")?;
    let size_of_headers = read_u32(&optional, 60, "size of headers is truncated")?;
    let directory_count_offset: usize = if matches!(kind, PeKind::Pe32) {
        92
    } else {
        108
    };
    let directory_offset: usize = if matches!(kind, PeKind::Pe32) {
        96
    } else {
        112
    };
    let directory_count = read_u32(
        &optional,
        directory_count_offset,
        "data-directory count is truncated",
    )?;
    let mut data_directories = [None; 16];
    for (index, directory) in data_directories.iter_mut().enumerate() {
        if u64::try_from(index).unwrap_or(u64::MAX) >= u64::from(directory_count) {
            break;
        }
        let offset = directory_offset
            .checked_add(index * 8)
            .ok_or(PeError::Invalid("data-directory offset overflow"))?;
        let Some(data) = optional.get(offset..offset + 8) else {
            break;
        };
        let rva = le_u32(&data[..4]);
        let size = le_u32(&data[4..]);
        if rva != 0 && size != 0 {
            *directory = Some((rva, size));
        }
    }
    let section_offset = optional_offset
        .checked_add(optional_size)
        .ok_or(PeError::Invalid("section table offset overflow"))?;
    let mut sections = Vec::with_capacity(section_count as usize);
    for index in 0..section_count {
        let offset = section_offset
            .checked_add(u64::from(index) * 40)
            .ok_or(PeError::Invalid("section header offset overflow"))?;
        let section = exact(document, offset, 40)?;
        let name_end = section[..8].iter().position(|byte| *byte == 0).unwrap_or(8);
        sections.push(PeSection {
            name: String::from_utf8_lossy(&section[..name_end]).into_owned(),
            virtual_size: le_u32(&section[8..12]),
            virtual_address: le_u32(&section[12..16]),
            raw_size: le_u32(&section[16..20]),
            raw_offset: le_u32(&section[20..24]),
            characteristics: le_u32(&section[36..40]),
        });
    }
    Ok(PeImage {
        kind,
        machine,
        image_base,
        entry_point_rva,
        size_of_headers,
        sections,
        data_directories,
    })
}

fn exact(document: &dyn ByteView, offset: u64, length: u64) -> Result<Vec<u8>, PeError> {
    let length = usize::try_from(length).map_err(|_| PeError::Invalid("field is too large"))?;
    let bytes = document.read(offset, length)?;
    if bytes.len() != length {
        return Err(PeError::Invalid("PE headers are truncated"));
    }
    Ok(bytes)
}

fn read_u32(data: &[u8], offset: usize, error: &'static str) -> Result<u32, PeError> {
    data.get(offset..offset + 4)
        .map(le_u32)
        .ok_or(PeError::Invalid(error))
}

fn read_u64(data: &[u8], offset: usize, error: &'static str) -> Result<u64, PeError> {
    data.get(offset..offset + 8)
        .map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap()))
        .ok_or(PeError::Invalid(error))
}

fn le_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes(bytes.try_into().unwrap())
}

fn le_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().unwrap())
}
