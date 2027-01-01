mod resources;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{
    ByteView, DocumentError, ExtractedString, PeImage, PeKind, StringEncoding,
    StringExtractionError, StringExtractionMode, StringExtractionOptions, StringExtractionRange,
    StringExtractionResult, classify_string, extract_strings, parse_pe_image,
};

const IO_CHUNK_SIZE: usize = 64 * 1024;
const MAX_PE_IMPORT_DESCRIPTORS: usize = 4096;
const MAX_PE_SYMBOLS: usize = 32_768;
const MAX_PE_EXPORTS: usize = 32_768;
const MAX_STATIC_RANGES: usize = 256;
const MAX_METADATA_STRING_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticFormat {
    Pe32,
    Pe32Plus,
    Elf32,
    Elf64,
    MachO32,
    MachO64,
    Unknown,
}

impl StaticFormat {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pe32 => "PE32",
            Self::Pe32Plus => "PE32+",
            Self::Elf32 => "ELF32",
            Self::Elf64 => "ELF64",
            Self::MachO32 => "Mach-O 32-bit",
            Self::MachO64 => "Mach-O 64-bit",
            Self::Unknown => "Unknown binary",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StaticAnalysisReport {
    pub format: StaticFormat,
    pub architecture: String,
    pub byte_order: &'static str,
    pub bitness: Option<u8>,
    pub file_size: u64,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub pe: Option<PeStaticAnalysis>,
    pub strings: StringExtractionResult,
}

#[derive(Debug, Clone)]
pub struct PeStaticAnalysis {
    pub machine: u16,
    pub machine_name: &'static str,
    pub timestamp: u32,
    pub characteristics: u16,
    pub is_dll: bool,
    pub image_base: u64,
    pub entry_point_rva: u32,
    pub entry_point_file_offset: Option<u64>,
    pub entry_point_section: Option<String>,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub checksum: u32,
    pub subsystem: u16,
    pub subsystem_name: &'static str,
    pub dll_characteristics: u16,
    pub linker_version: String,
    pub pdb_path: Option<String>,
    pub pdb_path_file_offset: Option<u64>,
    pub authenticode_size: Option<u32>,
    pub overlay_offset: Option<u64>,
    pub overlay_size: u64,
    pub import_hash: Option<String>,
    pub data_directories: Vec<PeDataDirectory>,
    pub sections: Vec<PeSectionAnalysis>,
    pub imports: Vec<PeImportLibrary>,
    pub exports: Vec<PeExportSymbol>,
}

#[derive(Debug, Clone)]
pub struct PeDataDirectory {
    pub index: usize,
    pub name: &'static str,
    pub address: u32,
    pub size: u32,
    pub file_offset: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PeSectionAnalysis {
    pub name: String,
    pub virtual_address: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
    pub characteristics: u32,
    pub permissions: String,
    pub entropy: f64,
}

#[derive(Debug, Clone)]
pub struct PeImportLibrary {
    pub name: String,
    pub file_offset: Option<u64>,
    pub symbols: Vec<PeImportSymbol>,
}

#[derive(Debug, Clone)]
pub struct PeImportSymbol {
    pub name: Option<String>,
    pub ordinal: Option<u16>,
    pub hint: Option<u16>,
    pub thunk_rva: u32,
    pub iat_rva: u32,
    pub file_offset: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PeExportSymbol {
    pub name: Option<String>,
    pub ordinal: u32,
    pub address_rva: u32,
    pub file_offset: Option<u64>,
    pub name_file_offset: Option<u64>,
    pub forwarder: Option<String>,
}

#[derive(Debug, Error)]
pub enum StaticAnalysisError {
    #[error(transparent)]
    Document(#[from] DocumentError),
    #[error(transparent)]
    Strings(#[from] StringExtractionError),
}

pub fn analyze_static(
    view: &dyn ByteView,
    mut string_options: StringExtractionOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<StaticAnalysisReport, StaticAnalysisError> {
    if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(DocumentError::Cancelled.into());
    }
    let header = view.read(0, view.len().min(512) as usize)?;
    let parsed_pe = header
        .starts_with(b"MZ")
        .then(|| parse_pe_image(view).ok())
        .flatten();
    let (format, architecture, byte_order, bitness) = if let Some(image) = &parsed_pe {
        (
            match image.kind {
                PeKind::Pe32 => StaticFormat::Pe32,
                PeKind::Pe32Plus => StaticFormat::Pe32Plus,
            },
            pe_machine_name(image.machine).to_owned(),
            "Little endian",
            Some(if matches!(image.kind, PeKind::Pe32) {
                32
            } else {
                64
            }),
        )
    } else {
        detect_format(&header)
    };
    let pe = parsed_pe
        .as_ref()
        .map(|image| analyze_pe(view, image, cancellation))
        .transpose()?;
    let (md5, sha1, sha256) = calculate_hashes(view, cancellation)?;

    if byte_order == "Little endian" && format != StaticFormat::Unknown {
        string_options.include_utf16_big_endian = false;
    }
    string_options.mode = StringExtractionMode::StaticAnalysis;
    let mut resources = if let Some(image) = parsed_pe.as_ref() {
        resources::scan(view, image, &string_options, cancellation)?
    } else {
        resources::Resources::default()
    };
    let maximum = string_options.maximum_results.clamp(1, 1_000_000);
    let minimum = string_options.minimum_characters.clamp(2, 4096);
    let include_utf8 = string_options.include_utf8;
    string_options.ranges =
        resources.exclude_payloads(static_string_ranges(view, format, pe.as_ref()));
    string_options.fallback_to_entire_view = format == StaticFormat::Unknown;
    let mut strings = extract_strings(view, string_options, cancellation, None)?;
    if let (Some(image), Some(pe)) = (parsed_pe.as_ref(), pe.as_ref()) {
        retain_pe_evidenced_wide_strings(view, image, &mut strings, cancellation)?;
        if include_utf8 {
            merge_metadata_strings(&mut strings, pe, minimum);
        }
        strings.scanned_bytes = strings
            .scanned_bytes
            .saturating_add(resources.decoded_bytes);
        strings.scanned_regions += resources.decoded_regions;
        strings.truncated |= resources.truncated;
        strings.strings.extend(resources.strings);
        strings
            .strings
            .sort_by_key(|item| (item.offset, item.encoding.name()));
        strings.strings.dedup_by(|a, b| {
            a.offset == b.offset && a.encoding == b.encoding && a.value == b.value
        });
        if strings.strings.len() > maximum {
            strings.strings.truncate(maximum);
            strings.truncated = true;
        }
    }

    Ok(StaticAnalysisReport {
        format,
        architecture,
        byte_order,
        bitness,
        file_size: view.len(),
        md5,
        sha1,
        sha256,
        pe,
        strings,
    })
}

fn detect_format(header: &[u8]) -> (StaticFormat, String, &'static str, Option<u8>) {
    if header.starts_with(b"MZ") {
        if let Some(nt_offset) =
            read_int(header, 60, 4, false).and_then(|value| usize::try_from(value).ok())
            && let Some(optional_magic) = read_int(header, nt_offset + 24, 2, false)
        {
            let machine = read_int(header, nt_offset + 4, 2, false).unwrap_or_default() as u16;
            let architecture = pe_machine_name(machine).to_owned();
            return match optional_magic {
                0x10B => (StaticFormat::Pe32, architecture, "Little endian", Some(32)),
                0x20B => (
                    StaticFormat::Pe32Plus,
                    architecture,
                    "Little endian",
                    Some(64),
                ),
                _ => (StaticFormat::Unknown, architecture, "Little endian", None),
            };
        }
        return (
            StaticFormat::Unknown,
            "Unknown PE machine".to_owned(),
            "Little endian",
            None,
        );
    }
    if header.starts_with(b"\x7FELF") {
        let bitness = match header.get(4) {
            Some(1) => Some(32),
            Some(2) => Some(64),
            _ => None,
        };
        let big_endian = header.get(5) == Some(&2);
        let machine = read_int(header, 18, 2, big_endian).unwrap_or_default() as u16;
        let format = match bitness {
            Some(32) => StaticFormat::Elf32,
            Some(64) => StaticFormat::Elf64,
            _ => StaticFormat::Unknown,
        };
        return (
            format,
            elf_machine_name(machine).to_owned(),
            if big_endian {
                "Big endian"
            } else {
                "Little endian"
            },
            bitness,
        );
    }
    let magic: Option<[u8; 4]> = header.get(..4).and_then(|bytes| bytes.try_into().ok());
    if let Some(magic) = magic {
        let (format, big_endian, bitness) = match magic {
            [0xFE, 0xED, 0xFA, 0xCE] => (StaticFormat::MachO32, true, 32),
            [0xCE, 0xFA, 0xED, 0xFE] => (StaticFormat::MachO32, false, 32),
            [0xFE, 0xED, 0xFA, 0xCF] => (StaticFormat::MachO64, true, 64),
            [0xCF, 0xFA, 0xED, 0xFE] => (StaticFormat::MachO64, false, 64),
            _ => return (StaticFormat::Unknown, "Unknown".to_owned(), "Unknown", None),
        };
        let cpu = read_int(header, 4, 4, big_endian).unwrap_or_default() as u32;
        return (
            format,
            macho_cpu_name(cpu).to_owned(),
            if big_endian {
                "Big endian"
            } else {
                "Little endian"
            },
            Some(bitness),
        );
    }
    (StaticFormat::Unknown, "Unknown".to_owned(), "Unknown", None)
}

fn analyze_pe(
    view: &dyn ByteView,
    image: &PeImage,
    cancellation: Option<&AtomicBool>,
) -> Result<PeStaticAnalysis, DocumentError> {
    let dos = view.read(0, 64)?;
    let nt_offset = read_int(&dos, 60, 4, false).ok_or(DocumentError::OutOfBounds)?;
    let coff_offset = nt_offset.checked_add(4).ok_or(DocumentError::OutOfBounds)?;
    let coff = view.read(coff_offset, 20)?;
    let optional_size = read_int(&coff, 16, 2, false).unwrap_or_default() as usize;
    let optional_offset = coff_offset
        .checked_add(20)
        .ok_or(DocumentError::OutOfBounds)?;
    let optional = view.read(optional_offset, optional_size)?;
    let timestamp = read_int(&coff, 4, 4, false).unwrap_or_default() as u32;
    let characteristics = read_int(&coff, 18, 2, false).unwrap_or_default() as u16;
    let section_alignment = read_int(&optional, 32, 4, false).unwrap_or_default() as u32;
    let file_alignment = read_int(&optional, 36, 4, false).unwrap_or_default() as u32;
    let size_of_image = read_int(&optional, 56, 4, false).unwrap_or_default() as u32;
    let checksum = read_int(&optional, 64, 4, false).unwrap_or_default() as u32;
    let subsystem = read_int(&optional, 68, 2, false).unwrap_or_default() as u16;
    let dll_characteristics = read_int(&optional, 70, 2, false).unwrap_or_default() as u16;
    let linker_version = format!(
        "{}.{}",
        optional.get(2).copied().unwrap_or_default(),
        optional.get(3).copied().unwrap_or_default()
    );

    let mut sections = Vec::with_capacity(image.sections.len());
    for section in &image.sections {
        let raw_start = u64::from(section.raw_offset).min(view.len());
        let raw_end = raw_start
            .saturating_add(u64::from(section.raw_size))
            .min(view.len());
        let entropy = calculate_entropy(
            view,
            raw_start,
            raw_end.saturating_sub(raw_start),
            cancellation,
        )?;
        sections.push(PeSectionAnalysis {
            name: section.name.clone(),
            virtual_address: section.virtual_address,
            virtual_size: section.virtual_size,
            raw_offset: section.raw_offset,
            raw_size: section.raw_size,
            characteristics: section.characteristics,
            permissions: section_permissions(section.characteristics),
            entropy,
        });
    }

    let imports = parse_pe_imports(view, image);
    let exports = parse_pe_exports(view, image);
    let import_hash = calculate_import_hash(&imports);
    let data_directories = image
        .data_directories
        .iter()
        .enumerate()
        .filter_map(|(index, directory)| {
            let (address, size) = (*directory)?;
            let file_offset = if index == 4 {
                Some(u64::from(address)).filter(|offset| *offset < view.len())
            } else {
                image.rva_to_file_offset(address)
            };
            Some(PeDataDirectory {
                index,
                name: pe_directory_name(index),
                address,
                size,
                file_offset,
            })
        })
        .collect();
    let end_of_sections = image
        .sections
        .iter()
        .filter_map(|section| {
            u64::from(section.raw_offset).checked_add(u64::from(section.raw_size))
        })
        .max()
        .unwrap_or(u64::from(image.size_of_headers))
        .max(u64::from(image.size_of_headers));
    let overlay_offset = (end_of_sections < view.len()).then_some(end_of_sections);
    let overlay_size = view.len().saturating_sub(end_of_sections);
    let entry_point_section = image.sections.iter().find_map(|section| {
        let span = section.virtual_size.max(section.raw_size);
        let end = section.virtual_address.checked_add(span)?;
        (section.virtual_address <= image.entry_point_rva && image.entry_point_rva < end)
            .then(|| section.name.clone())
    });

    let pdb_path = parse_pe_pdb_path(view, image);
    Ok(PeStaticAnalysis {
        machine: image.machine,
        machine_name: pe_machine_name(image.machine),
        timestamp,
        characteristics,
        is_dll: characteristics & 0x2000 != 0,
        image_base: image.image_base,
        entry_point_rva: image.entry_point_rva,
        entry_point_file_offset: image.entry_point_file_offset(),
        entry_point_section,
        size_of_image,
        size_of_headers: image.size_of_headers,
        section_alignment,
        file_alignment,
        checksum,
        subsystem,
        subsystem_name: pe_subsystem_name(subsystem),
        dll_characteristics,
        linker_version,
        pdb_path: pdb_path.as_ref().map(|(_, path)| path.clone()),
        pdb_path_file_offset: pdb_path.map(|(offset, _)| offset),
        authenticode_size: image.data_directory(4).map(|(_, size)| size),
        overlay_offset,
        overlay_size,
        import_hash,
        data_directories,
        sections,
        imports,
        exports,
    })
}

fn parse_pe_imports(view: &dyn ByteView, image: &PeImage) -> Vec<PeImportLibrary> {
    let Some((directory_rva, directory_size)) = image.data_directory(1) else {
        return Vec::new();
    };
    let Some(directory_offset) = image.rva_to_file_offset(directory_rva) else {
        return Vec::new();
    };
    let directory_end = directory_offset
        .saturating_add(u64::from(directory_size))
        .min(view.len());
    let (stride, ordinal_mask) = match image.kind {
        PeKind::Pe32 => (4_u64, 0x8000_0000_u64),
        PeKind::Pe32Plus => (8_u64, 0x8000_0000_0000_0000_u64),
    };
    let mut libraries = Vec::new();
    let mut symbol_budget = MAX_PE_SYMBOLS;
    for descriptor_index in 0..MAX_PE_IMPORT_DESCRIPTORS {
        let descriptor_offset = directory_offset.saturating_add(descriptor_index as u64 * 20);
        if descriptor_offset.saturating_add(20) > directory_end {
            break;
        }
        let descriptor = match view.read(descriptor_offset, 20) {
            Ok(bytes) if bytes.len() == 20 => bytes,
            _ => break,
        };
        let original_thunk_rva = read_int(&descriptor, 0, 4, false).unwrap_or_default() as u32;
        let name_rva = read_int(&descriptor, 12, 4, false).unwrap_or_default() as u32;
        let first_thunk_rva = read_int(&descriptor, 16, 4, false).unwrap_or_default() as u32;
        if original_thunk_rva == 0 && name_rva == 0 && first_thunk_rva == 0 {
            break;
        }
        let name_offset = image.rva_to_file_offset(name_rva);
        let name = name_offset
            .and_then(|offset| read_c_string(view, offset, MAX_METADATA_STRING_BYTES))
            .unwrap_or_else(|| format!("<library #{descriptor_index}>"));
        let thunk_rva = if original_thunk_rva != 0 {
            original_thunk_rva
        } else {
            first_thunk_rva
        };
        let mut symbols = Vec::new();
        if let Some(thunk_offset) = image.rva_to_file_offset(thunk_rva) {
            for index in 0..symbol_budget {
                let entry_offset = thunk_offset.saturating_add(index as u64 * stride);
                let Some(value) = read_uint(view, entry_offset, stride as usize) else {
                    break;
                };
                if value == 0 {
                    break;
                }
                let thunk_entry_rva = thunk_rva.saturating_add(index as u32 * stride as u32);
                let iat_rva = first_thunk_rva.saturating_add(index as u32 * stride as u32);
                if value & ordinal_mask != 0 {
                    symbols.push(PeImportSymbol {
                        name: None,
                        ordinal: Some((value & 0xFFFF) as u16),
                        hint: None,
                        thunk_rva: thunk_entry_rva,
                        iat_rva,
                        file_offset: None,
                    });
                } else if let Ok(import_by_name_rva) = u32::try_from(value) {
                    let file_offset = image.rva_to_file_offset(import_by_name_rva);
                    let hint = file_offset.and_then(|offset| {
                        read_uint(view, offset, 2).and_then(|value| u16::try_from(value).ok())
                    });
                    let name = file_offset.and_then(|offset| {
                        read_c_string(view, offset.saturating_add(2), MAX_METADATA_STRING_BYTES)
                    });
                    symbols.push(PeImportSymbol {
                        name,
                        ordinal: None,
                        hint,
                        thunk_rva: thunk_entry_rva,
                        iat_rva,
                        file_offset: file_offset.map(|offset| offset.saturating_add(2)),
                    });
                }
            }
        }
        symbol_budget = symbol_budget.saturating_sub(symbols.len());
        libraries.push(PeImportLibrary {
            name,
            file_offset: name_offset,
            symbols,
        });
        if symbol_budget == 0 {
            break;
        }
    }
    libraries
}

fn parse_pe_exports(view: &dyn ByteView, image: &PeImage) -> Vec<PeExportSymbol> {
    let Some((directory_rva, directory_size)) = image.data_directory(0) else {
        return Vec::new();
    };
    let Some(directory_offset) = image.rva_to_file_offset(directory_rva) else {
        return Vec::new();
    };
    let directory = match view.read(directory_offset, 40) {
        Ok(bytes) if bytes.len() == 40 => bytes,
        _ => return Vec::new(),
    };
    let ordinal_base = read_int(&directory, 16, 4, false).unwrap_or_default() as u32;
    let function_count =
        (read_int(&directory, 20, 4, false).unwrap_or_default() as usize).min(MAX_PE_EXPORTS);
    let name_count =
        (read_int(&directory, 24, 4, false).unwrap_or_default() as usize).min(function_count);
    let functions_rva = read_int(&directory, 28, 4, false).unwrap_or_default() as u32;
    let names_rva = read_int(&directory, 32, 4, false).unwrap_or_default() as u32;
    let ordinals_rva = read_int(&directory, 36, 4, false).unwrap_or_default() as u32;
    let Some(functions_offset) = image.rva_to_file_offset(functions_rva) else {
        return Vec::new();
    };
    let mut names = vec![None; function_count];
    let mut name_offsets = vec![None; function_count];
    if let (Some(names_offset), Some(ordinals_offset)) = (
        image.rva_to_file_offset(names_rva),
        image.rva_to_file_offset(ordinals_rva),
    ) {
        for index in 0..name_count {
            let Some(name_rva) = read_uint(view, names_offset.saturating_add(index as u64 * 4), 4)
                .and_then(|value| u32::try_from(value).ok())
            else {
                break;
            };
            let Some(function_index) =
                read_uint(view, ordinals_offset.saturating_add(index as u64 * 2), 2)
                    .and_then(|value| usize::try_from(value).ok())
            else {
                break;
            };
            if function_index >= function_count {
                continue;
            }
            let name_offset = image.rva_to_file_offset(name_rva);
            names[function_index] = name_offset
                .and_then(|offset| read_c_string(view, offset, MAX_METADATA_STRING_BYTES));
            name_offsets[function_index] = name_offset;
        }
    }
    let export_end = directory_rva.saturating_add(directory_size);
    (0..function_count)
        .filter_map(|index| {
            let address_rva = read_uint(view, functions_offset.saturating_add(index as u64 * 4), 4)
                .and_then(|value| u32::try_from(value).ok())?;
            if address_rva == 0 {
                return None;
            }
            let forwarder = (directory_rva <= address_rva && address_rva < export_end)
                .then(|| image.rva_to_file_offset(address_rva))
                .flatten()
                .and_then(|offset| read_c_string(view, offset, MAX_METADATA_STRING_BYTES));
            Some(PeExportSymbol {
                name: names[index].clone(),
                ordinal: ordinal_base.saturating_add(index as u32),
                address_rva,
                file_offset: image.rva_to_file_offset(address_rva),
                name_file_offset: name_offsets[index],
                forwarder,
            })
        })
        .collect()
}

fn parse_pe_pdb_path(view: &dyn ByteView, image: &PeImage) -> Option<(u64, String)> {
    let (directory_rva, directory_size) = image.data_directory(6)?;
    let directory_offset = image.rva_to_file_offset(directory_rva)?;
    let count = (directory_size / 28).min(4096);
    for index in 0..count {
        let entry = view
            .read(directory_offset.saturating_add(u64::from(index) * 28), 28)
            .ok()?;
        if entry.len() < 28 || read_int(&entry, 12, 4, false)? != 2 {
            continue;
        }
        let data_size = read_int(&entry, 16, 4, false)? as usize;
        let data_offset = read_int(&entry, 24, 4, false)?;
        if data_size <= 24 {
            continue;
        }
        let signature = view.read(data_offset, 4).ok()?;
        if signature.as_slice() != b"RSDS" {
            continue;
        }
        let string_offset = data_offset.saturating_add(24);
        return read_c_string(
            view,
            string_offset,
            data_size.saturating_sub(24).min(MAX_METADATA_STRING_BYTES),
        )
        .map(|path| (string_offset, path));
    }
    None
}

fn static_string_ranges(
    view: &dyn ByteView,
    format: StaticFormat,
    pe: Option<&PeStaticAnalysis>,
) -> Vec<StringExtractionRange> {
    let header = view
        .read(0, view.len().min(128) as usize)
        .unwrap_or_default();
    let mut ranges = match format {
        StaticFormat::Pe32 | StaticFormat::Pe32Plus => pe
            .map(|pe| {
                pe.sections
                    .iter()
                    .filter_map(|section| {
                        let executable = section.characteristics & 0x2000_0000 != 0;
                        let readable = section.characteristics & 0x4000_0000 != 0;
                        let initialized_data = section.characteristics & 0x0000_0040 != 0;
                        let normalized_name = section.name.trim().to_ascii_lowercase();
                        let structural = matches!(
                            normalized_name.as_str(),
                            ".reloc" | ".pdata" | ".xdata" | ".sxdata" | ".gfids" | ".00cfg"
                        );
                        let resource_data = normalized_name == ".rsrc";
                        if section.raw_size == 0
                            || executable
                            || structural
                            || (!readable && !initialized_data)
                            || (section.entropy >= 7.6 && !resource_data)
                        {
                            return None;
                        }
                        let start = u64::from(section.raw_offset);
                        let end = start
                            .saturating_add(u64::from(section.raw_size))
                            .min(view.len());
                        (start < end).then_some(StringExtractionRange {
                            start,
                            end,
                            label: Some(section.name.clone()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        StaticFormat::Elf32 | StaticFormat::Elf64 => elf_string_ranges(view, &header),
        StaticFormat::MachO32 | StaticFormat::MachO64 => macho_string_ranges(view, &header),
        StaticFormat::Unknown => Vec::new(),
    };
    ranges.retain(|range| range.start < range.end);
    ranges.sort_by_key(|range| range.start);
    // A malformed section map can point many overlapping segments at the
    // same payload. Visit each byte once and keep the first section label.
    let mut consumed = 0;
    ranges.retain_mut(|range| {
        range.start = range.start.max(consumed);
        consumed = consumed.max(range.end);
        range.start < range.end
    });
    ranges.truncate(MAX_STATIC_RANGES);
    ranges
}

fn elf_string_ranges(view: &dyn ByteView, header: &[u8]) -> Vec<StringExtractionRange> {
    let (class, big_endian) = match (header.get(4).copied(), header.get(5).copied()) {
        (Some(1), Some(1)) => (32_usize, false),
        (Some(1), Some(2)) => (32_usize, true),
        (Some(2), Some(1)) => (64_usize, false),
        (Some(2), Some(2)) => (64_usize, true),
        _ => return Vec::new(),
    };
    let Some(program_offset) = read_int(
        header,
        if class == 32 { 28 } else { 32 },
        class / 8,
        big_endian,
    ) else {
        return Vec::new();
    };
    let Some(entry_size) = read_int(header, if class == 32 { 42 } else { 54 }, 2, big_endian)
        .and_then(|value| usize::try_from(value).ok())
    else {
        return Vec::new();
    };
    let count = read_int(header, if class == 32 { 44 } else { 56 }, 2, big_endian)
        .unwrap_or_default()
        .min(256) as usize;
    let mut ranges = Vec::new();
    for index in 0..count {
        let offset = program_offset.saturating_add((index * entry_size) as u64);
        let size = if class == 32 { 32 } else { 56 };
        if entry_size < size {
            break;
        }
        let Ok(entry) = view.read(offset, size) else {
            break;
        };
        let program_type = read_int(&entry, 0, 4, big_endian).unwrap_or_default();
        let (flags_offset, file_offset, size_offset) =
            if class == 32 { (24, 4, 16) } else { (4, 8, 32) };
        let flags = read_int(&entry, flags_offset, 4, big_endian).unwrap_or_default();
        let start = read_int(&entry, file_offset, class / 8, big_endian).unwrap_or_default();
        let size = read_int(&entry, size_offset, class / 8, big_endian).unwrap_or_default();
        if program_type == 1 && flags & 4 != 0 && flags & 1 == 0 {
            let end = start.saturating_add(size).min(view.len());
            if start < end {
                ranges.push(StringExtractionRange {
                    start,
                    end,
                    label: Some(format!("LOAD#{index}")),
                });
            }
        }
    }
    ranges
}

fn macho_string_ranges(view: &dyn ByteView, header: &[u8]) -> Vec<StringExtractionRange> {
    let magic: [u8; 4] = match header.get(..4).and_then(|bytes| bytes.try_into().ok()) {
        Some(magic) => magic,
        None => return Vec::new(),
    };
    let (class, big_endian) = match magic {
        [0xFE, 0xED, 0xFA, 0xCE] => (32_usize, true),
        [0xCE, 0xFA, 0xED, 0xFE] => (32_usize, false),
        [0xFE, 0xED, 0xFA, 0xCF] => (64_usize, true),
        [0xCF, 0xFA, 0xED, 0xFE] => (64_usize, false),
        _ => return Vec::new(),
    };
    let command_count = read_int(header, 16, 4, big_endian)
        .unwrap_or_default()
        .min(4096);
    let mut command_offset = if class == 64 { 32_u64 } else { 28_u64 };
    let mut ranges = Vec::new();
    for index in 0..command_count {
        let Ok(command_header) = view.read(command_offset, 8) else {
            break;
        };
        let command = read_int(&command_header, 0, 4, big_endian).unwrap_or_default() as u32;
        let command_size = read_int(&command_header, 4, 4, big_endian).unwrap_or_default();
        if command_size < 8 || command_size > view.len().saturating_sub(command_offset) {
            break;
        }
        // Only read the segment header, never an attacker-sized command body.
        let Ok(command_bytes) = view.read(command_offset, command_size.min(72) as usize) else {
            break;
        };
        if command == if class == 64 { 0x19 } else { 0x1 } {
            let (file_offset, file_size, protection_offset) = if class == 64 {
                (40, 48, 60)
            } else {
                (32, 36, 44)
            };
            let start =
                read_int(&command_bytes, file_offset, class / 8, big_endian).unwrap_or_default();
            let size =
                read_int(&command_bytes, file_size, class / 8, big_endian).unwrap_or_default();
            let protection =
                read_int(&command_bytes, protection_offset, 4, big_endian).unwrap_or_default();
            if protection & 1 != 0 && protection & 4 == 0 {
                let end = start.saturating_add(size).min(view.len());
                if start < end {
                    ranges.push(StringExtractionRange {
                        start,
                        end,
                        label: Some(format!("SEGMENT#{index}")),
                    });
                }
            }
        }
        command_offset = command_offset.saturating_add(command_size);
    }
    ranges
}

fn calculate_hashes(
    view: &dyn ByteView,
    cancellation: Option<&AtomicBool>,
) -> Result<(String, String, String), DocumentError> {
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut buffer = vec![0_u8; IO_CHUNK_SIZE];
    let mut offset = 0_u64;
    while offset < view.len() {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(DocumentError::Cancelled);
        }
        let wanted = (view.len() - offset).min(IO_CHUNK_SIZE as u64) as usize;
        let read = view.read_into(offset, &mut buffer[..wanted])?;
        if read == 0 {
            return Err(DocumentError::OutOfBounds);
        }
        md5.update(&buffer[..read]);
        sha1.update(&buffer[..read]);
        sha256.update(&buffer[..read]);
        offset = offset.saturating_add(read as u64);
    }
    Ok((
        format!("{:x}", md5.finalize()),
        format!("{:x}", sha1.finalize()),
        format!("{:x}", sha256.finalize()),
    ))
}

fn calculate_entropy(
    view: &dyn ByteView,
    start: u64,
    length: u64,
    cancellation: Option<&AtomicBool>,
) -> Result<f64, DocumentError> {
    if length == 0 {
        return Ok(0.0);
    }
    let mut counts = [0_u64; 256];
    let mut buffer = vec![0_u8; IO_CHUNK_SIZE];
    let mut offset = start;
    let end = start.saturating_add(length).min(view.len());
    let mut total = 0_u64;
    while offset < end {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(DocumentError::Cancelled);
        }
        let wanted = (end - offset).min(IO_CHUNK_SIZE as u64) as usize;
        let read = view.read_into(offset, &mut buffer[..wanted])?;
        if read == 0 {
            break;
        }
        for byte in &buffer[..read] {
            counts[*byte as usize] += 1;
        }
        total += read as u64;
        offset += read as u64;
    }
    if total == 0 {
        return Ok(0.0);
    }
    let total = total as f64;
    Ok(counts
        .into_iter()
        .filter(|count| *count > 0)
        .map(|count| {
            let probability = count as f64 / total;
            -probability * probability.log2()
        })
        .sum())
}

fn retain_pe_evidenced_wide_strings(
    view: &dyn ByteView,
    image: &PeImage,
    result: &mut StringExtractionResult,
    cancellation: Option<&AtomicBool>,
) -> Result<(), DocumentError> {
    let mut dword_targets = HashMap::<u32, Vec<usize>>::new();
    let mut qword_targets = HashMap::<u64, Vec<usize>>::new();
    let mut requires_reference = vec![false; result.strings.len()];

    for (index, item) in result.strings.iter().enumerate() {
        let wide_non_ascii = item.encoding != StringEncoding::Utf8 && !item.value.is_ascii();
        let resource = item
            .region
            .as_deref()
            .is_some_and(|region| region.trim().eq_ignore_ascii_case(".rsrc"));
        if !wide_non_ascii || resource || item.kind != crate::StringKind::Generic {
            continue;
        }
        let Some(rva) = image.file_offset_to_rva(item.offset) else {
            continue;
        };
        requires_reference[index] = true;
        dword_targets.entry(rva).or_default().push(index);
        let virtual_address = image.image_base.saturating_add(u64::from(rva));
        qword_targets
            .entry(virtual_address)
            .or_default()
            .push(index);
        if let Ok(address) = u32::try_from(virtual_address) {
            dword_targets.entry(address).or_default().push(index);
        }
    }

    if !requires_reference.iter().any(|required| *required) {
        return Ok(());
    }
    let mut referenced = vec![false; result.strings.len()];
    let scan = PeReferenceScan {
        dword_targets: &dword_targets,
        qword_targets: &qword_targets,
        strings: &result.strings,
        cancellation,
    };
    for section in &image.sections {
        let start = u64::from(section.raw_offset).min(view.len());
        let end = start
            .saturating_add(u64::from(section.raw_size))
            .min(view.len());
        scan_pe_string_references(view, start, end, &scan, &mut referenced)?;
    }

    let mut index = 0_usize;
    result.strings.retain(|_| {
        let keep = !requires_reference[index] || referenced[index];
        index += 1;
        keep
    });
    Ok(())
}

struct PeReferenceScan<'a> {
    dword_targets: &'a HashMap<u32, Vec<usize>>,
    qword_targets: &'a HashMap<u64, Vec<usize>>,
    strings: &'a [ExtractedString],
    cancellation: Option<&'a AtomicBool>,
}

fn scan_pe_string_references(
    view: &dyn ByteView,
    start: u64,
    end: u64,
    scan: &PeReferenceScan<'_>,
    referenced: &mut [bool],
) -> Result<(), DocumentError> {
    const REFERENCE_CHUNK_SIZE: usize = 1024 * 1024;
    const OVERLAP: u64 = 7;
    let mut buffer = vec![0_u8; REFERENCE_CHUNK_SIZE];
    let mut offset = start;
    while offset < end {
        if scan
            .cancellation
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(DocumentError::Cancelled);
        }
        let wanted = (end - offset).min(REFERENCE_CHUNK_SIZE as u64) as usize;
        let read = view.read_into(offset, &mut buffer[..wanted])?;
        if read == 0 {
            break;
        }
        let first_aligned = ((4 - offset % 4) % 4) as usize;
        for index in (first_aligned..read).step_by(4) {
            let reference_offset = offset.saturating_add(index as u64);
            if let Some(bytes) = buffer.get(index..index + 4) {
                let value = u32::from_le_bytes(bytes.try_into().unwrap());
                if let Some(targets) = scan.dword_targets.get(&value) {
                    mark_external_references(targets, reference_offset, scan.strings, referenced);
                }
            }
            if reference_offset.is_multiple_of(8)
                && let Some(bytes) = buffer.get(index..index + 8)
            {
                let value = u64::from_le_bytes(bytes.try_into().unwrap());
                if let Some(targets) = scan.qword_targets.get(&value) {
                    mark_external_references(targets, reference_offset, scan.strings, referenced);
                }
            }
        }
        if read < wanted || offset.saturating_add(read as u64) >= end {
            break;
        }
        offset = offset.saturating_add((read as u64).saturating_sub(OVERLAP).max(1));
    }
    Ok(())
}

fn mark_external_references(
    targets: &[usize],
    reference_offset: u64,
    strings: &[ExtractedString],
    referenced: &mut [bool],
) {
    for index in targets {
        let item = &strings[*index];
        if reference_offset < item.offset
            || reference_offset >= item.offset.saturating_add(item.byte_length)
        {
            referenced[*index] = true;
        }
    }
}

fn merge_metadata_strings(
    result: &mut StringExtractionResult,
    pe: &PeStaticAnalysis,
    minimum: usize,
) {
    let mut metadata = Vec::new();
    if let (Some(offset), Some(path)) = (pe.pdb_path_file_offset, pe.pdb_path.as_deref()) {
        metadata.push(metadata_string(offset, path, "PE Debug / PDB"));
    }
    for library in &pe.imports {
        if let Some(offset) = library.file_offset {
            metadata.push(metadata_string(offset, &library.name, "PE Import"));
        }
        for symbol in &library.symbols {
            if let (Some(offset), Some(name)) = (symbol.file_offset, symbol.name.as_deref()) {
                metadata.push(metadata_string(offset, name, "PE Import"));
            }
        }
    }
    for export in &pe.exports {
        if let (Some(offset), Some(name)) = (export.name_file_offset, export.name.as_deref()) {
            metadata.push(metadata_string(offset, name, "PE Export"));
        }
        if let (Some(offset), Some(forwarder)) = (export.file_offset, export.forwarder.as_deref()) {
            metadata.push(metadata_string(offset, forwarder, "PE Export"));
        }
    }
    metadata.retain(|s| s.character_count >= minimum);
    let metadata_keys = metadata
        .iter()
        .map(|item| (item.offset, item.encoding, item.value.as_str()))
        .collect::<HashSet<_>>();
    result
        .strings
        .retain(|item| !metadata_keys.contains(&(item.offset, item.encoding, item.value.as_str())));
    result.strings.extend(metadata);
}

fn metadata_string(offset: u64, value: &str, region: &str) -> ExtractedString {
    ExtractedString {
        offset,
        byte_length: value.len() as u64,
        character_count: value.chars().count(),
        encoding: StringEncoding::Utf8,
        value: value.to_owned(),
        region: Some(region.to_owned()),
        kind: classify_string(value),
    }
}

fn calculate_import_hash(imports: &[PeImportLibrary]) -> Option<String> {
    let mut parts = Vec::new();
    for library in imports {
        let library_name = library
            .name
            .to_ascii_lowercase()
            .trim_end_matches(".dll")
            .trim_end_matches(".ocx")
            .trim_end_matches(".sys")
            .to_owned();
        for symbol in &library.symbols {
            let symbol = symbol.name.as_ref().map_or_else(
                || format!("ord{}", symbol.ordinal.unwrap_or_default()),
                |name| name.to_ascii_lowercase(),
            );
            parts.push(format!("{library_name}.{symbol}"));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("{:x}", Md5::digest(parts.join(",").as_bytes())))
    }
}

fn read_c_string(view: &dyn ByteView, offset: u64, maximum: usize) -> Option<String> {
    if offset >= view.len() || maximum == 0 {
        return None;
    }
    let available = view.len().saturating_sub(offset).min(maximum as u64) as usize;
    let bytes = view.read(offset, available).ok()?;
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    if end == 0 {
        return None;
    }
    let value = std::str::from_utf8(&bytes[..end]).ok()?.trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
}

fn read_uint(view: &dyn ByteView, offset: u64, width: usize) -> Option<u64> {
    let bytes = view.read(offset, width).ok()?;
    read_int(&bytes, 0, width, false)
}

fn read_int(bytes: &[u8], offset: usize, width: usize, big_endian: bool) -> Option<u64> {
    let data = bytes.get(offset..offset.checked_add(width)?)?;
    match (width, big_endian) {
        (2, false) => Some(u64::from(u16::from_le_bytes(data.try_into().ok()?))),
        (2, true) => Some(u64::from(u16::from_be_bytes(data.try_into().ok()?))),
        (4, false) => Some(u64::from(u32::from_le_bytes(data.try_into().ok()?))),
        (4, true) => Some(u64::from(u32::from_be_bytes(data.try_into().ok()?))),
        (8, false) => Some(u64::from_le_bytes(data.try_into().ok()?)),
        (8, true) => Some(u64::from_be_bytes(data.try_into().ok()?)),
        _ => None,
    }
}

fn section_permissions(characteristics: u32) -> String {
    let read = if characteristics & 0x4000_0000 != 0 {
        'R'
    } else {
        '-'
    };
    let write = if characteristics & 0x8000_0000 != 0 {
        'W'
    } else {
        '-'
    };
    let execute = if characteristics & 0x2000_0000 != 0 {
        'X'
    } else {
        '-'
    };
    format!("{read}{write}{execute}")
}

fn pe_machine_name(machine: u16) -> &'static str {
    match machine {
        0x014C => "x86",
        0x8664 => "x86-64",
        0x01C0 | 0x01C4 => "ARM",
        0xAA64 => "ARM64",
        0x0200 => "Intel Itanium",
        _ => "Unknown PE machine",
    }
}

fn elf_machine_name(machine: u16) -> &'static str {
    match machine {
        3 => "x86",
        8 => "MIPS",
        20 => "PowerPC",
        40 => "ARM",
        62 => "x86-64",
        183 => "AArch64",
        243 => "RISC-V",
        _ => "Unknown ELF machine",
    }
}

fn macho_cpu_name(cpu: u32) -> &'static str {
    match cpu {
        7 => "x86",
        0x0100_0007 => "x86-64",
        12 => "ARM",
        0x0100_000C => "ARM64",
        _ => "Unknown Mach-O CPU",
    }
}

fn pe_subsystem_name(subsystem: u16) -> &'static str {
    match subsystem {
        1 => "Native",
        2 => "Windows GUI",
        3 => "Windows CUI",
        7 => "POSIX CUI",
        9 => "Windows CE GUI",
        10 => "EFI application",
        11 => "EFI boot service driver",
        12 => "EFI runtime driver",
        13 => "EFI ROM",
        14 => "Xbox",
        16 => "Windows boot application",
        _ => "Unknown",
    }
}

fn pe_directory_name(index: usize) -> &'static str {
    const NAMES: [&str; 16] = [
        "Export",
        "Import",
        "Resource",
        "Exception",
        "Security",
        "Base relocation",
        "Debug",
        "Architecture",
        "Global pointer",
        "TLS",
        "Load configuration",
        "Bound import",
        "Import address table",
        "Delay import",
        "CLR runtime header",
        "Reserved",
    ];
    NAMES.get(index).copied().unwrap_or("Unknown")
}

#[cfg(test)]
mod read_tests {
    use super::*;
    use crate::SourceId;

    struct PartialView(SourceId);

    impl ByteView for PartialView {
        fn len(&self) -> u64 {
            8
        }
        fn revision(&self) -> u64 {
            0
        }
        fn source_id(&self) -> SourceId {
            self.0
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
            if output.is_empty() {
                return Ok(0);
            }
            output[0] = 0xAB;
            Ok(1)
        }
    }

    #[test]
    fn typed_static_read_rejects_incomplete_view_data() {
        let view = PartialView(SourceId::new());
        assert_eq!(read_uint(&view, 0, 2), None);
        assert_eq!(read_uint(&view, 0, 4), None);
    }
}
