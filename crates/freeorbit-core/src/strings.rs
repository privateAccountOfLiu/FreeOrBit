use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ByteView, DocumentError};

const CHUNK_SIZE: usize = 1024 * 1024;
const MAX_CAPTURED_STRING_CHARACTERS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StringEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StringExtractionMode {
    /// Preserve every syntactically valid candidate. This is useful for raw
    /// byte sources where no executable-file structure is available.
    #[default]
    Raw,
    /// Prefer statically credible strings and suppress byte patterns that only
    /// happen to decode as text.
    StaticAnalysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StringKind {
    Generic,
    Url,
    Domain,
    Email,
    Ipv4,
    FilePath,
    RegistryKey,
    CommandLine,
    Guid,
    Hash,
}

impl StringKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Generic => "Text",
            Self::Url => "URL",
            Self::Domain => "Domain",
            Self::Email => "Email",
            Self::Ipv4 => "IPv4",
            Self::FilePath => "File path",
            Self::RegistryKey => "Registry",
            Self::CommandLine => "Command",
            Self::Guid => "GUID",
            Self::Hash => "Hash",
        }
    }
}

impl StringEncoding {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedString {
    pub offset: u64,
    pub byte_length: u64,
    pub character_count: usize,
    pub encoding: StringEncoding,
    pub value: String,
    pub region: Option<String>,
    pub kind: StringKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringExtractionOptions {
    pub minimum_characters: usize,
    pub maximum_results: usize,
    pub include_utf8: bool,
    pub include_utf16: bool,
    /// Scan big-endian UTF-16 in addition to little-endian UTF-16. Static
    /// analysis disables this for little-endian executable formats because
    /// byte-swapped pairs are a common source of meaningless CJK output.
    pub include_utf16_big_endian: bool,
    /// Controls whether extraction preserves raw candidates or applies the
    /// stricter evidence rules used by executable static analysis.
    pub mode: StringExtractionMode,
    /// Optional statically identified file ranges to scan. An empty list
    /// preserves the legacy whole-view behaviour for generic byte sources.
    pub ranges: Vec<StringExtractionRange>,
    /// Fall back to the entire byte view when `ranges` is empty. Executable
    /// analysis disables this after recognizing a structured file so that an
    /// image without a suitable data section never becomes a raw byte scan.
    pub fallback_to_entire_view: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringExtractionRange {
    pub start: u64,
    pub end: u64,
    pub label: Option<String>,
}

impl Default for StringExtractionOptions {
    fn default() -> Self {
        Self {
            minimum_characters: 4,
            maximum_results: 50_000,
            include_utf8: true,
            include_utf16: true,
            include_utf16_big_endian: true,
            mode: StringExtractionMode::Raw,
            ranges: Vec::new(),
            fallback_to_entire_view: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringExtractionResult {
    pub strings: Vec<ExtractedString>,
    pub scanned_bytes: u64,
    pub scanned_regions: usize,
    pub truncated: bool,
}

#[derive(Debug, Error)]
pub enum StringExtractionError {
    #[error("string extraction was cancelled")]
    Cancelled,
    #[error(transparent)]
    Document(#[from] DocumentError),
}

pub fn extract_strings(
    view: &dyn ByteView,
    options: StringExtractionOptions,
    cancellation: Option<&AtomicBool>,
    mut progress: Option<&mut dyn FnMut(u64, u64)>,
) -> Result<StringExtractionResult, StringExtractionError> {
    let minimum = options.minimum_characters.clamp(2, 4096);
    let maximum = options.maximum_results.clamp(1, 1_000_000);
    let total = view.len();
    let ranges = if options.ranges.is_empty() && options.fallback_to_entire_view {
        vec![StringExtractionRange {
            start: 0,
            end: total,
            label: None,
        }]
    } else {
        options
            .ranges
            .iter()
            .filter_map(|range| {
                let start = range.start.min(total);
                let end = range.end.min(total);
                (start < end).then_some(StringExtractionRange {
                    start,
                    end,
                    label: range.label.clone(),
                })
            })
            .collect()
    };
    let scan_total = ranges
        .iter()
        .map(|range| range.end.saturating_sub(range.start))
        .fold(0_u64, u64::saturating_add);
    let mut output = Vec::new();
    let mut scanned_bytes = 0_u64;
    let mut buffer = vec![0_u8; total.min(CHUNK_SIZE as u64) as usize];
    let mut truncated = false;

    if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(StringExtractionError::Cancelled);
    }
    let mut scanned_regions = 0;
    for range in &ranges {
        scanned_regions += 1;
        let first_output = output.len();
        let mut utf8 = Utf8Scanner::default();
        let mut utf16 = [
            Utf16Scanner::new(StringEncoding::Utf16Le, range.start),
            Utf16Scanner::new(StringEncoding::Utf16Le, range.start + 1),
            Utf16Scanner::new(StringEncoding::Utf16Be, range.start),
            Utf16Scanner::new(StringEncoding::Utf16Be, range.start + 1),
        ];
        let mut utf16_indices: &[usize] = match (options.mode, options.include_utf16_big_endian) {
            (StringExtractionMode::Raw, true) => &[0, 1, 2, 3],
            (StringExtractionMode::Raw, false) => &[0, 1],
            // Executable sections have file-aligned starts. Scanning the
            // opposite byte parity is the most common source of plausible but
            // meaningless CJK decoded from UTF-16 data.
            (StringExtractionMode::StaticAnalysis, true) => &[0, 2],
            (StringExtractionMode::StaticAnalysis, false) => &[0],
        };
        let mut bom_first = None;
        let mut wide_text = false;
        let mut offset = range.start;
        while offset < range.end {
            if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(StringExtractionError::Cancelled);
            }
            let wanted = (range.end - offset).min(CHUNK_SIZE as u64) as usize;
            let read = view.read_into(offset, &mut buffer[..wanted])?;
            if read == 0 {
                return Err(DocumentError::OutOfBounds.into());
            }
            let mut processed = 0_usize;
            for (index, byte) in buffer[..read].iter().copied().enumerate() {
                if index % 16384 == 0
                    && cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
                {
                    return Err(StringExtractionError::Cancelled);
                }
                processed = index + 1;
                let byte_offset = offset + index as u64;
                if options.mode == StringExtractionMode::StaticAnalysis
                    && byte_offset == range.start
                {
                    bom_first = Some(byte);
                } else if options.mode == StringExtractionMode::StaticAnalysis
                    && byte_offset == range.start + 1
                {
                    let bom = match (bom_first, byte) {
                        (Some(0xff), 0xfe) => Some(0),
                        (Some(0xfe), 0xff) if options.include_utf16_big_endian => Some(2),
                        _ => None,
                    };
                    if let Some(index) = bom {
                        // A BOM is authoritative only at the start of an unstructured file.
                        // Executable regions retain their native encoding policy.
                        if range.start == 0 && range.end == total && range.label.is_none() {
                            wide_text = true;
                            utf16_indices = if index == 0 { &[0] } else { &[2] };
                            utf16[index].bom_text = true;
                        }
                    }
                }
                if options.include_utf8 && !wide_text {
                    utf8.feed(byte_offset, byte, minimum, options.mode, &mut output);
                }
                if options.include_utf16 {
                    for index in utf16_indices {
                        utf16[*index].feed(byte_offset, byte, minimum, options.mode, &mut output);
                    }
                }
                if output.len() >= maximum {
                    output.truncate(maximum);
                    truncated = true;
                    break;
                }
            }
            offset += processed as u64;
            scanned_bytes = scanned_bytes.saturating_add(processed as u64);
            if let Some(callback) = progress.as_deref_mut() {
                callback(scanned_bytes, scan_total);
            }
            if truncated {
                break;
            }
        }
        if !truncated {
            if options.include_utf8 {
                utf8.finish(minimum, options.mode, &mut output);
            }
            if options.include_utf16 {
                for index in utf16_indices {
                    utf16[*index].finish(minimum, options.mode, &mut output);
                }
            }
        }
        for item in &mut output[first_output..] {
            item.region.clone_from(&range.label);
        }
        if truncated || output.len() > maximum {
            break;
        }
    }
    if output.len() > maximum {
        output.truncate(maximum);
        truncated = true;
    }
    output.sort_by_key(|item| (item.offset, item.encoding.name()));
    output.dedup_by(|left, right| {
        left.offset == right.offset && left.encoding == right.encoding && left.value == right.value
    });

    Ok(StringExtractionResult {
        strings: output,
        scanned_bytes,
        scanned_regions,
        truncated,
    })
}

#[derive(Default)]
struct Utf8Scanner {
    candidate: Candidate,
    pending: [u8; 4],
    used: usize,
    expected: usize,
}

impl Utf8Scanner {
    fn feed(
        &mut self,
        offset: u64,
        byte: u8,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        if self.used > 0 && (byte & 0xC0) != 0x80 {
            // Reprocess a new lead byte or delimiter immediately. A malformed
            // sequence must not consume the following ASCII or UTF-8 string.
            self.used = 0;
            self.candidate
                .flush(StringEncoding::Utf8, minimum, mode, output);
        }
        if self.used == 0 {
            if byte.is_ascii() {
                if printable(char::from(byte)) {
                    self.candidate
                        .push(char::from(byte), offset, offset + 1, false);
                } else {
                    self.candidate.flush_terminated(
                        StringEncoding::Utf8,
                        minimum,
                        byte == 0
                            || (mode == StringExtractionMode::StaticAnalysis
                                && matches!(byte, b'\r' | b'\n' | b'\t')
                                && self.candidate.coherent_utf8()),
                        mode,
                        output,
                    );
                }
                return;
            }
            self.expected = match byte {
                0xC2..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF4 => 4,
                _ => {
                    self.candidate
                        .flush(StringEncoding::Utf8, minimum, mode, output);
                    return;
                }
            };
        }

        self.pending[self.used] = byte;
        self.used += 1;
        if self.used < self.expected {
            return;
        }
        let start = offset + 1 - self.expected as u64;
        let decoded = std::str::from_utf8(&self.pending[..self.used])
            .ok()
            .and_then(|text| text.chars().next());
        self.used = 0;
        if let Some(character) = decoded.filter(|character| printable(*character)) {
            self.candidate.push(character, start, offset + 1, false);
        } else {
            self.candidate
                .flush(StringEncoding::Utf8, minimum, mode, output);
        }
    }

    fn finish(
        &mut self,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        let text_end = mode == StringExtractionMode::StaticAnalysis
            && self.used == 0
            && self.candidate.coherent_utf8();
        self.used = 0;
        self.candidate
            .flush_terminated(StringEncoding::Utf8, minimum, text_end, mode, output);
    }
}

struct Utf16Scanner {
    encoding: StringEncoding,
    alignment: u64,
    first_byte: Option<(u64, u8)>,
    high_surrogate: Option<(u64, u16)>,
    bom_text: bool,
    candidate: Candidate,
}

impl Utf16Scanner {
    fn new(encoding: StringEncoding, alignment: u64) -> Self {
        Self {
            encoding,
            alignment,
            first_byte: None,
            high_surrogate: None,
            bom_text: false,
            candidate: Candidate::default(),
        }
    }

    fn feed(
        &mut self,
        offset: u64,
        byte: u8,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        if offset < self.alignment {
            return;
        }
        if (offset - self.alignment).is_multiple_of(2) {
            self.first_byte = Some((offset, byte));
            return;
        }
        let Some((start, first)) = self.first_byte.take() else {
            return;
        };
        let unit = match self.encoding {
            StringEncoding::Utf16Le => u16::from_le_bytes([first, byte]),
            StringEncoding::Utf16Be => u16::from_be_bytes([first, byte]),
            StringEncoding::Utf8 => unreachable!(),
        };
        let reversed_ascii_lane = match self.encoding {
            StringEncoding::Utf16Le => first == 0 && textual_ascii_byte(byte),
            StringEncoding::Utf16Be => textual_ascii_byte(first) && byte == 0,
            StringEncoding::Utf8 => false,
        };
        let suspicious_pair = reversed_ascii_lane
            || (textual_ascii_byte(first) && textual_ascii_byte(byte) && unit > 0x7F);
        self.feed_unit(start, unit, suspicious_pair, minimum, mode, output);
    }

    fn feed_unit(
        &mut self,
        offset: u64,
        unit: u16,
        suspicious_pair: bool,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        if let Some((high_offset, high)) = self.high_surrogate.take() {
            if (0xDC00..=0xDFFF).contains(&unit) {
                let scalar = 0x10000 + (((high - 0xD800) as u32) << 10) + (unit - 0xDC00) as u32;
                if let Some(character) =
                    char::from_u32(scalar).filter(|character| printable(*character))
                {
                    self.candidate
                        .push(character, high_offset, offset + 2, false);
                    return;
                }
            }
            self.candidate
                .flush_utf16(self.encoding, minimum, false, mode, output);
        }
        if (0xD800..=0xDBFF).contains(&unit) {
            self.high_surrogate = Some((offset, unit));
        } else if let Some(character) =
            char::from_u32(unit as u32).filter(|character| printable(*character))
        {
            self.candidate
                .push(character, offset, offset + 2, suspicious_pair);
        } else {
            self.candidate.flush_utf16(
                self.encoding,
                minimum,
                unit == 0 || (self.bom_text && matches!(unit, 9 | 10 | 13)),
                if self.bom_text {
                    StringExtractionMode::Raw
                } else {
                    mode
                },
                output,
            );
        }
    }

    fn finish(
        &mut self,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        let complete = self.bom_text && self.first_byte.is_none() && self.high_surrogate.is_none();
        self.first_byte = None;
        self.high_surrogate = None;
        self.candidate.flush_utf16(
            self.encoding,
            minimum,
            complete,
            if complete {
                StringExtractionMode::Raw
            } else {
                mode
            },
            output,
        );
    }
}

#[derive(Default)]
struct Candidate {
    start: Option<u64>,
    end: u64,
    value: String,
    characters: usize,
    meaningful_characters: usize,
    whitespace_characters: usize,
    suspicious_utf16_units: usize,
    contains_non_ascii: bool,
    script_mask: u8,
    script_transitions: usize,
    last_script: Option<u8>,
}

impl Candidate {
    fn push(&mut self, character: char, start: u64, end: u64, suspicious_utf16_unit: bool) {
        self.start.get_or_insert(start);
        self.end = end;
        if self.characters < MAX_CAPTURED_STRING_CHARACTERS {
            self.value.push(character);
        } else if self.characters == MAX_CAPTURED_STRING_CHARACTERS {
            self.value.push('…');
        }
        self.characters += 1;
        self.meaningful_characters += usize::from(character.is_alphanumeric());
        self.whitespace_characters += usize::from(character == ' ');
        self.suspicious_utf16_units += usize::from(suspicious_utf16_unit);
        self.contains_non_ascii |= !character.is_ascii();
        if let Some(script) = character_script(character) {
            self.script_mask |= 1 << script;
            if self.last_script.is_some_and(|previous| previous != script) {
                self.script_transitions += 1;
            }
            self.last_script = Some(script);
        }
    }

    fn flush(
        &mut self,
        encoding: StringEncoding,
        minimum: usize,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        self.flush_terminated(encoding, minimum, false, mode, output);
    }

    // Accept natural text boundaries only for a coherent multibyte run.
    // A binary delimiter or truncated UTF-8 sequence is not such a boundary.
    fn coherent_utf8(&self) -> bool {
        self.contains_non_ascii
            && self
                .value
                .chars()
                .filter(|c| !c.is_ascii() && c.is_alphabetic())
                .take(2)
                .count()
                == 2
    }

    fn flush_terminated(
        &mut self,
        encoding: StringEncoding,
        minimum: usize,
        nul_terminated: bool,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        let punctuation_heavy =
            self.characters >= 4 && self.meaningful_characters.saturating_mul(5) < self.characters;
        if self.characters >= minimum
            && self.meaningful_characters > 0
            && !punctuation_heavy
            && (!self.contains_non_ascii || nul_terminated)
            && (mode == StringExtractionMode::Raw || self.plausible_encoding(encoding))
            && let Some(offset) = self.start
        {
            let kind = classify_string(&self.value);
            if mode == StringExtractionMode::StaticAnalysis
                && kind == StringKind::Generic
                && !self.credible_generic_text(encoding, nul_terminated)
            {
                self.reset();
                return;
            }
            output.push(ExtractedString {
                offset,
                byte_length: self.end.saturating_sub(offset),
                character_count: self.characters,
                encoding,
                value: std::mem::take(&mut self.value),
                region: None,
                kind,
            });
        }
        self.reset();
    }

    fn flush_utf16(
        &mut self,
        encoding: StringEncoding,
        minimum: usize,
        nul_terminated: bool,
        mode: StringExtractionMode,
        output: &mut Vec<ExtractedString>,
    ) {
        // Random binary data decodes into plausible UTF-16 code points very
        // easily. Preserve the familiar alternating-byte ASCII form without
        // requiring a terminator, but require a NUL terminator for non-ASCII
        // wide text (including CJK) to keep executable scans useful.
        if !self.contains_non_ascii || nul_terminated {
            self.flush_terminated(encoding, minimum, nul_terminated, mode, output);
        } else {
            self.reset();
        }
    }

    fn plausible_encoding(&self, encoding: StringEncoding) -> bool {
        // Kana and Han routinely alternate in Japanese UI strings.
        let japanese = self.script_mask & (1 << 4) != 0 && self.script_mask & !0b11001 == 0;
        if !japanese
            && (self.script_mask.count_ones() > 2
                || self.script_transitions > self.characters.saturating_div(3).max(2))
        {
            return false;
        }
        if encoding != StringEncoding::Utf8
            && self.contains_non_ascii
            && (self.suspicious_utf16_units.saturating_mul(3) >= self.characters.saturating_mul(2)
                || utf16_resembles_narrow_text(&self.value, encoding))
        {
            return false;
        }
        if encoding == StringEncoding::Utf8
            && self.value.is_ascii()
            && self.characters >= 6
            && self.characters <= MAX_CAPTURED_STRING_CHARACTERS
            && (longest_character_sequence(&self.value) >= self.characters.saturating_sub(1).max(6)
                || self
                    .value
                    .as_bytes()
                    .iter()
                    .all(|&c| c == self.value.as_bytes()[0]))
        {
            return false;
        }
        true
    }

    fn credible_generic_text(&self, encoding: StringEncoding, nul_terminated: bool) -> bool {
        if encoding != StringEncoding::Utf8
            && !self.contains_non_ascii
            && !credible_wide_ascii(&self.value)
        {
            return false;
        }
        if encoding != StringEncoding::Utf8
            && self.contains_non_ascii
            && !credible_wide_unicode(&self.value)
        {
            return false;
        }
        let text_heavy = self.meaningful_characters.saturating_mul(2) >= self.characters;
        if !text_heavy {
            return false;
        }
        if nul_terminated {
            return true;
        }
        // Length-prefixed language runtimes do not always NUL-terminate their
        // literals. Keep long, sentence-like candidates while rejecting the
        // short printable runs that occur frequently in binary structures.
        self.characters >= 12
            && (self.whitespace_characters > 0 || self.meaningful_characters >= 10)
    }

    fn reset(&mut self) {
        self.start = None;
        self.end = 0;
        self.value.clear();
        self.characters = 0;
        self.meaningful_characters = 0;
        self.whitespace_characters = 0;
        self.suspicious_utf16_units = 0;
        self.contains_non_ascii = false;
        self.script_mask = 0;
        self.script_transitions = 0;
        self.last_script = None;
    }
}

fn textual_ascii_byte(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_graphic()
}

fn utf16_resembles_narrow_text(value: &str, encoding: StringEncoding) -> bool {
    let mut bytes = Vec::with_capacity(value.len().saturating_mul(2));
    for unit in value.encode_utf16() {
        let pair = match encoding {
            StringEncoding::Utf16Le => unit.to_le_bytes(),
            StringEncoding::Utf16Be => unit.to_be_bytes(),
            StringEncoding::Utf8 => unreachable!(),
        };
        bytes.extend_from_slice(&pair);
    }
    let narrow_bytes = bytes
        .iter()
        .filter(|byte| textual_ascii_byte(**byte))
        .count();
    if narrow_bytes.saturating_mul(3) >= bytes.len().saturating_mul(2) {
        return true;
    }
    std::str::from_utf8(&bytes).is_ok_and(|text| {
        !text.is_ascii()
            && text
                .chars()
                .all(|character| character == '\0' || printable(character))
    })
}

fn credible_wide_ascii(value: &str) -> bool {
    let value = value.trim();
    if !value.is_ascii() || value.is_empty() || longest_character_sequence(value) >= 6 {
        return false;
    }
    let letters = value
        .bytes()
        .filter(|byte| byte.is_ascii_alphabetic())
        .count();
    let vowels = value
        .bytes()
        .filter(|byte| matches!(byte.to_ascii_lowercase(), b'a' | b'e' | b'i' | b'o' | b'u'))
        .count();
    let characters = value.chars().count();
    let punctuation = value
        .chars()
        .filter(|character| !character.is_alphanumeric() && *character != ' ')
        .count();
    let has_spaces = value.contains(' ');
    if !has_spaces && !value.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    let mut seen_letters = [false; 26];
    let mut uppercase = 0_usize;
    for byte in value.bytes().filter(|byte| byte.is_ascii_alphabetic()) {
        seen_letters[(byte.to_ascii_lowercase() - b'a') as usize] = true;
        uppercase += usize::from(byte.is_ascii_uppercase());
    }
    let unique_letters = seen_letters.into_iter().filter(|seen| *seen).count();
    letters.saturating_mul(2) >= characters
        && vowels >= 2
        && punctuation.saturating_mul(4) <= characters
        && unique_letters >= 3
        && (has_spaces || uppercase.saturating_mul(2) <= letters || characters <= 8)
        && (characters >= 5 || has_spaces)
}

fn credible_wide_unicode(value: &str) -> bool {
    let value = value.trim();
    let characters = value.chars().count();
    if characters == 0 || longest_character_sequence(value) >= 6 {
        return false;
    }
    let punctuation = value
        .chars()
        .filter(|character| !character.is_alphanumeric() && *character != ' ')
        .count();
    if punctuation.saturating_mul(4) > characters {
        return false;
    }
    let ascii_letters = value
        .chars()
        .filter(|character| character.is_ascii_alphabetic())
        .count();
    let extended_latin = value
        .chars()
        .filter(|character| (0x00C0..=0x024F).contains(&(*character as u32)))
        .count();
    value.contains(' ') || extended_latin <= ascii_letters.saturating_div(2).max(2)
}

fn longest_character_sequence(value: &str) -> usize {
    let mut longest = 0_usize;
    let mut current = 0_usize;
    let mut previous = None;
    for codepoint in value.chars().map(|character| character as u32) {
        if previous.is_some_and(|previous| codepoint == previous + 1) {
            current += 1;
        } else {
            current = 1;
        }
        longest = longest.max(current);
        previous = Some(codepoint);
    }
    longest
}

fn character_script(character: char) -> Option<u8> {
    if character.is_ascii_alphabetic() || (0x00C0..=0x024F).contains(&(character as u32)) {
        Some(0)
    } else {
        match character as u32 {
            0x0370..=0x03FF => Some(1),
            0x0400..=0x052F => Some(2),
            0x2E80..=0x2FFF | 0x3400..=0x9FFF | 0xF900..=0xFAFF => Some(3),
            0x3040..=0x30FF => Some(4),
            0x3100..=0x312F => Some(5),
            0xAC00..=0xD7AF => Some(6),
            _ => None,
        }
    }
}

fn printable(character: char) -> bool {
    if character == ' ' || character.is_ascii_alphanumeric() || character.is_ascii_punctuation() {
        return true;
    }
    if character.is_control() || character.is_whitespace() || character == '\u{FFFD}' {
        return false;
    }
    let code = character as u32;
    let private_use = (0xE000..=0xF8FF).contains(&code)
        || (0xF0000..=0xFFFFD).contains(&code)
        || (0x100000..=0x10FFFD).contains(&code);
    let noncharacter = (0xFDD0..=0xFDEF).contains(&code) || (code & 0xFFFF) >= 0xFFFE;
    if private_use || noncharacter {
        return false;
    }
    let supported_letter = character.is_alphanumeric()
        && matches!(
            code,
            0x00C0..=0x024F // Latin extensions.
                | 0x0370..=0x052F // Greek and Cyrillic.
                | 0x2E80..=0x2FFF // CJK radicals.
                | 0x3040..=0x30FF // Hiragana and Katakana.
                | 0x3100..=0x312F // Bopomofo.
                | 0x3400..=0x4DBF // CJK Extension A.
                | 0x4E00..=0x9FFF // Common CJK unified ideographs.
                | 0xAC00..=0xD7AF // Hangul syllables.
                | 0xF900..=0xFAFF // CJK compatibility ideographs.
                | 0x20000..=0x2FA1F // Supplementary CJK ideographs.
        );
    supported_letter
        || matches!(
            code,
            0x2010..=0x2027 | 0x2030..=0x205E // Exclude invisible directional controls.
                | 0x1F300..=0x1FAFF // Supplementary pictographs in UI text.
                | 0x3000..=0x303F // CJK punctuation.
                | 0xFF01..=0xFF65 // Full-width punctuation and forms.
        )
}

pub fn classify_string(value: &str) -> StringKind {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp://")
    {
        return StringKind::Url;
    }
    if lower.starts_with("hklm\\")
        || lower.starts_with("hkcu\\")
        || lower.starts_with("hkcr\\")
        || lower.starts_with("hkey_")
    {
        return StringKind::RegistryKey;
    }
    if is_email(value) {
        return StringKind::Email;
    }
    if is_ipv4(value) {
        return StringKind::Ipv4;
    }
    if is_guid(value) {
        return StringKind::Guid;
    }
    if is_hash(value) {
        return StringKind::Hash;
    }
    if is_command_line(&lower) {
        return StringKind::CommandLine;
    }
    if is_file_path(value) {
        return StringKind::FilePath;
    }
    if is_domain(value) {
        return StringKind::Domain;
    }
    StringKind::Generic
}

fn is_file_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    let windows_drive = bytes.get(1) == Some(&b':')
        && bytes.first().is_some_and(|byte| byte.is_ascii_alphabetic())
        && bytes
            .get(2)
            .is_some_and(|byte| *byte == b'\\' || *byte == b'/');
    let unc = value.starts_with("\\\\") && value[2..].contains('\\');
    let unix = value.starts_with('/') && value[1..].contains('/');
    let extension = value
        .rsplit(['/', '\\'])
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let known_file_name = !value.chars().any(char::is_whitespace)
        && extension.as_deref().is_some_and(|extension| {
            matches!(
                extension,
                "exe"
                    | "dll"
                    | "sys"
                    | "drv"
                    | "ocx"
                    | "scr"
                    | "bat"
                    | "cmd"
                    | "ps1"
                    | "vbs"
                    | "js"
                    | "jar"
                    | "so"
                    | "dylib"
                    | "bin"
                    | "dat"
                    | "tmp"
                    | "ini"
                    | "cfg"
                    | "conf"
                    | "json"
                    | "xml"
                    | "pdb"
            )
        });
    windows_drive || unc || unix || known_file_name
}

fn is_domain(value: &str) -> bool {
    if !value.is_ascii()
        || value.len() > 253
        || value.chars().any(char::is_whitespace)
        || value.contains(['/', '\\', '@'])
    {
        return false;
    }
    let labels = value.split('.').collect::<Vec<_>>();
    let Some(top_level) = labels.last() else {
        return false;
    };
    labels.len() >= 2
        && (2..=24).contains(&top_level.len())
        && top_level.bytes().all(|byte| byte.is_ascii_alphabetic())
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn is_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-'))
        && local
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && local
            .bytes()
            .next_back()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && is_domain(domain)
}

fn is_guid(value: &str) -> bool {
    let value = value
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(value);
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn is_hash(value: &str) -> bool {
    matches!(value.len(), 32 | 40 | 64)
        && value.bytes().any(|byte| byte.is_ascii_alphabetic())
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_command_line(lower: &str) -> bool {
    [
        "cmd.exe ",
        "cmd /",
        "powershell ",
        "powershell.exe ",
        "pwsh ",
        "/bin/sh ",
        "/bin/bash ",
        "sh -",
        "bash -",
        "rundll32 ",
        "rundll32.exe ",
        "regsvr32 ",
        "regsvr32.exe ",
        "wscript ",
        "cscript ",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

fn is_ipv4(value: &str) -> bool {
    if !(7..=15).contains(&value.len()) {
        return false;
    }
    let parts = value.split('.').collect::<Vec<_>>();
    parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 3
                && part.chars().all(|character| character.is_ascii_digit())
                && part.parse::<u8>().is_ok()
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{Document, MemorySource};

    use super::*;

    fn extract(bytes: Vec<u8>, minimum: usize) -> Vec<ExtractedString> {
        let document = Document::new(Arc::new(MemorySource::new(bytes)));
        extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: minimum,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap()
        .strings
    }

    #[test]
    fn extracts_utf8_and_preserves_offsets() {
        let output = extract(b"\0hello world\0\xFF\0".to_vec(), 4);
        assert!(output.iter().any(|item| {
            item.offset == 1 && item.encoding == StringEncoding::Utf8 && item.value == "hello world"
        }));
    }

    #[test]
    fn extracts_chinese_utf8_and_utf16() {
        let mut bytes = "中文测试".as_bytes().to_vec();
        bytes.push(0);
        let utf16_offset = bytes.len() as u64;
        for unit in "宽字符".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        let output = extract(bytes, 3);
        assert!(output.iter().any(|item| item.value == "中文测试"));
        assert!(output.iter().any(|item| {
            item.offset == utf16_offset
                && item.encoding == StringEncoding::Utf16Le
                && item.value == "宽字符"
        }));
    }

    #[test]
    fn static_analysis_uses_section_alignment_for_utf16() {
        let mut bytes = Vec::new();
        for unit in "HELLO".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        let document = Document::new(Arc::new(MemorySource::new(bytes)));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf8: false,
                include_utf16_big_endian: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert_eq!(output.strings.len(), 1);
        assert_eq!(output.strings[0].offset, 0);
        assert_eq!(output.strings[0].value, "HELLO");
        assert_eq!(output.strings[0].encoding, StringEncoding::Utf16Le);
    }

    #[test]
    fn static_analysis_rejects_ascii_bytes_misdecoded_as_utf16() {
        let document = Document::new(Arc::new(MemorySource::new(b"ABCDEFGH\0\0".to_vec())));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf8: false,
                include_utf16_big_endian: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert!(output.strings.is_empty());
    }

    #[test]
    fn static_analysis_rejects_odd_ascii_as_reversed_utf16_lanes() {
        let document = Document::new(Arc::new(MemorySource::new(
            b"\0Languageenglishsimplified_chinese\0\0".to_vec(),
        )));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf8: false,
                include_utf16_big_endian: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert!(output.strings.is_empty());
    }

    #[test]
    fn static_analysis_rejects_ascii_reassembly_with_a_binary_prefix() {
        let document = Document::new(Arc::new(MemorySource::new(
            b"\0\x02__title_click\0\0".to_vec(),
        )));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf8: false,
                include_utf16_big_endian: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert!(output.strings.is_empty());
    }

    #[test]
    fn static_analysis_rejects_short_unterminated_printable_runs() {
        let document = Document::new(Arc::new(MemorySource::new(
            b"ABCD\xFFa human readable diagnostic message".to_vec(),
        )));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf16: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert!(!output.strings.iter().any(|item| item.value == "ABCD"));
        assert!(
            output
                .strings
                .iter()
                .any(|item| item.value == "a human readable diagnostic message")
        );
    }

    #[test]
    fn static_analysis_distinguishes_wide_words_from_character_tables() {
        let mut bytes = Vec::new();
        let unicode_table = (0x0223..=0x0231)
            .filter_map(char::from_u32)
            .collect::<String>();
        for value in [
            "SeDebugPrivilege",
            "KLMNOPQRSTUVWXYZ",
            "DCBnopqr",
            "(%`]_^\\a&likjhm'fcedbg",
            unicode_table.as_str(),
        ] {
            for unit in value.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            bytes.extend_from_slice(&[0, 0]);
        }
        let document = Document::new(Arc::new(MemorySource::new(bytes)));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf8: false,
                include_utf16_big_endian: false,
                mode: StringExtractionMode::StaticAnalysis,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();

        assert!(
            output
                .strings
                .iter()
                .any(|item| item.value == "SeDebugPrivilege")
        );
        assert!(!output.strings.iter().any(|item| {
            matches!(
                item.value.as_str(),
                "KLMNOPQRSTUVWXYZ" | "DCBnopqr" | "(%`]_^\\a&likjhm'fcedbg"
            ) || item.value == unicode_table
        }));
    }

    #[test]
    fn ignores_unterminated_non_ascii_utf16_noise() {
        let bytes = [0x00, 0x4E, 0x01, 0x4E, 0x02, 0x4E, 0x03, 0x4E];
        let output = extract(bytes.to_vec(), 3);
        assert!(!output.iter().any(|item| {
            matches!(
                item.encoding,
                StringEncoding::Utf16Le | StringEncoding::Utf16Be
            )
        }));
    }

    #[test]
    fn ignores_punctuation_only_binary_noise() {
        let output = extract(b"----____....////\0".to_vec(), 4);
        assert!(output.is_empty());
    }

    #[test]
    fn keeps_mixed_text_with_punctuation() {
        let output = extract(b"path/to/file.dll\0".to_vec(), 4);
        assert!(output.iter().any(|item| item.value == "path/to/file.dll"));
    }

    #[test]
    fn classifies_common_static_analysis_string_kinds() {
        assert_eq!(classify_string("https://example.com/a"), StringKind::Url);
        assert_eq!(classify_string("analyst@example.com"), StringKind::Email);
        assert_eq!(
            classify_string("+,-./0123456789:;<=>?@ABCDEFGHIJ"),
            StringKind::Generic
        );
        assert_eq!(classify_string("192.168.1.10"), StringKind::Ipv4);
        assert_eq!(
            classify_string("C:\\Windows\\System32"),
            StringKind::FilePath
        );
        assert_eq!(
            classify_string("HKLM\\Software\\FreeOrBit"),
            StringKind::RegistryKey
        );
        assert_eq!(classify_string("普通文本"), StringKind::Generic);
        assert_eq!(classify_string("example.com"), StringKind::Domain);
        assert_eq!(classify_string("sample.dll"), StringKind::FilePath);
        assert_eq!(
            classify_string("powershell -NoProfile -Command whoami"),
            StringKind::CommandLine
        );
        assert_eq!(
            classify_string("550e8400-e29b-41d4-a716-446655440000"),
            StringKind::Guid
        );
        assert_eq!(
            classify_string("d41d8cd98f00b204e9800998ecf8427e"),
            StringKind::Hash
        );
    }

    #[test]
    fn scans_only_explicit_static_ranges() {
        let bytes = b"ignored\0VISIBLE_DATA\0also ignored\0".to_vec();
        let document = Document::new(Arc::new(MemorySource::new(bytes)));
        let output = extract_strings(
            &document,
            StringExtractionOptions {
                minimum_characters: 4,
                include_utf16: false,
                ranges: vec![StringExtractionRange {
                    start: 8,
                    end: 20,
                    label: None,
                }],
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();
        assert!(
            output
                .strings
                .iter()
                .any(|item| item.value == "VISIBLE_DATA")
        );
        assert!(!output.strings.iter().any(|item| item.value == "ignored"));
        assert_eq!(output.scanned_bytes, 12);
        assert_eq!(output.scanned_regions, 1);
    }

    #[test]
    fn truncates_at_the_requested_result_limit() {
        let output = extract_strings(
            &Document::new(Arc::new(MemorySource::new(b"one\0two\0three\0".to_vec()))),
            StringExtractionOptions {
                minimum_characters: 3,
                maximum_results: 2,
                include_utf16: false,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();
        assert_eq!(output.strings.len(), 2);
        assert!(output.truncated);
        assert_eq!(output.scanned_bytes, 8);
    }
}
