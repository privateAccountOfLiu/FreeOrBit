//! Strict, bounded PE resource traversal. A string-table block contains 16
//! length-prefixed UTF-16LE strings. Its lengths count code units, not bytes.
use super::*;
mod ui;
use ui::{DIALOG, MENU};

const MAX_DIRECTORY_BYTES: u32 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 16384;
const DIRECTORY: u32 = 1 << 31;
const RT_STRING: u32 = 6;

#[derive(Default)]
pub(super) struct Resources {
    pub strings: Vec<ExtractedString>,
    // Exclude confirmed string blocks (including their length words) and image
    // payloads from the unstructured scan. Keep unrelated resource types.
    skip: Vec<(u64, u64)>,
    pub truncated: bool,
    pub decoded_bytes: u64,
    pub decoded_regions: usize,
}

impl Resources {
    pub(super) fn exclude_payloads(
        &mut self,
        ranges: Vec<StringExtractionRange>,
    ) -> Vec<StringExtractionRange> {
        if self.skip.is_empty() {
            return ranges;
        }
        self.skip.sort_unstable();
        let mut merged = Vec::<(u64, u64)>::new();
        for &(a, b) in &self.skip {
            if let Some(last) = merged.last_mut()
                && a <= last.1
            {
                last.1 = last.1.max(b);
            } else {
                merged.push((a, b));
            }
        }
        let mut result = Vec::new();
        for range in ranges {
            let mut start = range.start;
            let first = merged.partition_point(|entry| entry.1 <= start);
            for &(a, b) in &merged[first..] {
                if a >= range.end {
                    break;
                }
                if start < a {
                    result.push(StringExtractionRange {
                        start,
                        end: a,
                        label: range.label.clone(),
                    });
                }
                start = start.max(b);
            }
            if start < range.end {
                result.push(StringExtractionRange { start, ..range });
            }
        }
        result
    }
}

fn word(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}
fn dword(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn entries<'a>(bytes: &'a [u8], offset: u32, budget: &mut usize) -> Option<&'a [u8]> {
    let at = offset as usize;
    let count = usize::from(word(bytes, at + 12)?) + usize::from(word(bytes, at + 14)?);
    *budget = budget.checked_sub(count)?;
    bytes.get(at + 16..at + 16 + count * 8)
}

fn records(bytes: &[u8]) -> impl Iterator<Item = (u32, u32)> + '_ {
    bytes
        .chunks_exact(8)
        .filter_map(|entry| Some((dword(entry, 0)?, dword(entry, 4)?)))
}

fn decoded_item(
    units: &[u8],
    offset: u64,
    minimum: usize,
    region: &str,
) -> Option<ExtractedString> {
    if units.len() < minimum * 2 || units.len() > 8192 {
        return None;
    }
    let value = char::decode_utf16(
        units
            .chunks_exact(2)
            .map(|u| u16::from_le_bytes([u[0], u[1]])),
    )
    .collect::<Result<String, _>>()
    .ok()?;
    let character_count = value.chars().count();
    if character_count < minimum
        || !value.chars().any(char::is_alphanumeric)
        || value
            .chars()
            .any(|c| c == '\u{FFFD}' || c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        return None;
    }
    Some(ExtractedString {
        offset,
        byte_length: units.len() as u64,
        character_count,
        encoding: StringEncoding::Utf16Le,
        kind: classify_string(&value),
        value,
        region: Some(region.into()),
    })
}

fn string_block(
    bytes: &[u8],
    base: u64,
    block: u32,
    language: u32,
    minimum: usize,
) -> Option<Vec<ExtractedString>> {
    if !(1..=4096).contains(&block) || language > u16::MAX.into() {
        return None;
    }
    let mut offset = 0;
    let mut strings = Vec::new();
    for index in 0..16 {
        let len = usize::from(word(bytes, offset)?) * 2;
        offset += 2;
        let start = offset;
        offset += len;
        let units = bytes.get(start..offset)?;
        if units.is_empty() {
            continue;
        }
        let id = (block - 1) * 16 + index;
        let region = format!("PE RT_STRING #{id} (0x{language:04X})");
        if let Some(item) = decoded_item(units, base + start as u64, minimum, &region) {
            strings.push(item);
        }
    }
    (bytes.len() - offset <= 3 && bytes[offset..].iter().all(|b| *b == 0)).then_some(strings)
}

pub(super) fn scan(
    view: &dyn ByteView,
    image: &PeImage,
    options: &StringExtractionOptions,
    cancel: Option<&AtomicBool>,
) -> Result<Resources, DocumentError> {
    let mut result = Resources::default();
    let Some((rva, size)) = image.data_directory(2) else {
        return Ok(result);
    };
    if !(16..=MAX_DIRECTORY_BYTES).contains(&size) || rva < image.size_of_headers {
        return Ok(result);
    }
    let Some(base) = image.rva_to_file_offset(rva) else {
        return Ok(result);
    };
    let Some(end) = rva.checked_add(size - 1) else {
        return Ok(result);
    };
    if image.rva_to_file_offset(end) != Some(base + u64::from(size) - 1)
        || base + u64::from(size) > view.len()
    {
        return Ok(result);
    }
    let bytes = view.read(base, size as usize)?;
    if bytes.len() != size as usize {
        return Ok(result);
    }
    let mut budget = MAX_ENTRIES;
    let mut seen = HashSet::new();
    let Some(types) = entries(&bytes, 0, &mut budget) else {
        return Ok(result);
    };
    let mut processed = 0;
    for (kind, link) in records(types) {
        if !matches!(kind, 1 | 2 | 3 | MENU | DIALOG | RT_STRING | 9 | 12 | 14)
            || link & DIRECTORY == 0
        {
            continue;
        }
        let Some(blocks) = entries(&bytes, link & !DIRECTORY, &mut budget) else {
            continue;
        };
        for (block, link) in records(blocks) {
            if link & DIRECTORY == 0 {
                continue;
            }
            let Some(languages) = entries(&bytes, link & !DIRECTORY, &mut budget) else {
                continue;
            };
            for (language, entry) in records(languages) {
                if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                    return Err(DocumentError::Cancelled);
                }
                if entry & DIRECTORY != 0 {
                    continue;
                }
                let Some(descriptor) = bytes.get(entry as usize..).and_then(|b| b.get(..16)) else {
                    continue;
                };
                let Some(relative) = dword(descriptor, 0).and_then(|v| v.checked_sub(rva)) else {
                    continue;
                };
                let Some(len) = dword(descriptor, 4) else {
                    continue;
                };
                let start = relative as usize;
                let Some(payload) = bytes.get(start..).and_then(|b| b.get(..len as usize)) else {
                    continue;
                };
                if payload.is_empty() || !seen.insert(start) {
                    continue;
                }
                let offset = base + u64::from(relative);
                if matches!(kind, MENU | DIALOG | RT_STRING) {
                    processed += payload.len();
                    if processed > MAX_DIRECTORY_BYTES as usize {
                        result.truncated = true;
                        return Ok(result);
                    }
                    let minimum = options.minimum_characters.clamp(2, 4096);
                    let decoded = if kind == RT_STRING {
                        string_block(payload, offset, block, language, minimum)
                    } else {
                        ui::captions(payload, offset, kind, block, language, minimum)
                    };
                    let Some(mut strings) = decoded else { continue };
                    result.decoded_regions += 1;
                    result.decoded_bytes += u64::from(len);
                    if options.include_utf16 {
                        let free = options
                            .maximum_results
                            .clamp(1, 1_000_000)
                            .saturating_sub(result.strings.len());
                        if strings.len() > free {
                            result.truncated = true;
                            strings.truncate(free);
                        }
                        result.strings.extend(strings);
                    }
                }
                result.skip.push((offset, offset + u64::from(len)));
            }
        }
    }
    Ok(result)
}
