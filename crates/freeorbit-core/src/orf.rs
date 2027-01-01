use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

use crate::{ByteView, DocumentError};

const ORF_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrfScalarType {
    I8,
    U8,
    I16Le,
    U16Le,
    I32Le,
    U32Le,
    I64Le,
    U64Le,
    F32Le,
    F64Le,
}

impl OrfScalarType {
    pub const ALL: [Self; 10] = [
        Self::I8,
        Self::U8,
        Self::I16Le,
        Self::U16Le,
        Self::I32Le,
        Self::U32Le,
        Self::I64Le,
        Self::U64Le,
        Self::F32Le,
        Self::F64Le,
    ];

    pub const fn width(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16Le | Self::U16Le => 2,
            Self::I32Le | Self::U32Le | Self::F32Le => 4,
            Self::I64Le | Self::U64Le | Self::F64Le => 8,
        }
    }

    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32Le | Self::F64Le)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OrfValue {
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrfMatch {
    pub phase: usize,
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub hex: String,
    pub value: OrfValue,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrfOptions {
    pub scalar_type: OrfScalarType,
    pub range: Range<u64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub exclude_ranges: Vec<(f64, f64)>,
    pub decimal_places: Option<RangeInclusiveUsize>,
    pub value_search: String,
    pub whole_word: bool,
    pub max_results: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeInclusiveUsize {
    pub minimum: usize,
    pub maximum: usize,
}

impl Default for OrfOptions {
    fn default() -> Self {
        Self {
            scalar_type: OrfScalarType::U8,
            range: 0..0,
            minimum: None,
            maximum: None,
            exclude_ranges: Vec::new(),
            decimal_places: None,
            value_search: String::new(),
            whole_word: false,
            max_results: Some(50_000),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrfResult {
    pub matches: Vec<OrfMatch>,
    pub truncated: bool,
    pub cancelled: bool,
}

#[derive(Debug, Error)]
pub enum OrfError {
    #[error("ORF range is outside the document")]
    InvalidRange,
    #[error("decimal-place minimum exceeds maximum")]
    InvalidDecimalRange,
    #[error(transparent)]
    Document(#[from] DocumentError),
}

pub fn scan_orf_document(
    document: &impl ByteView,
    options: &OrfOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<OrfResult, OrfError> {
    scan_orf_with_progress(document, options, cancellation, |_, _| {})
}

/// Chunk-bounded reads work on immutable snapshots without copying the range.
/// Progress is relative to the requested range, not the document's origin.
pub fn scan_orf_with_progress(
    document: &impl ByteView,
    options: &OrfOptions,
    cancellation: Option<&AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> Result<OrfResult, OrfError> {
    if options.range.start > options.range.end || options.range.end > document.len() {
        return Err(OrfError::InvalidRange);
    }
    if options
        .decimal_places
        .is_some_and(|range| range.minimum > range.maximum)
    {
        return Err(OrfError::InvalidDecimalRange);
    }

    let width = options.scalar_type.width();
    let mut matches = Vec::new();
    let mut chunk = vec![0_u8; ORF_CHUNK_SIZE];
    let mut overlap = Vec::new();
    let mut offset = options.range.start;
    let total = options.range.end - options.range.start;
    progress(0, total);

    while offset < options.range.end {
        if is_cancelled(cancellation) {
            return Ok(finished(matches, false, true));
        }
        let requested = (options.range.end - offset).min(ORF_CHUNK_SIZE as u64) as usize;
        let read = document.read_into(offset, &mut chunk[..requested])?;
        if read != requested {
            return Err(DocumentError::OutOfBounds.into());
        }

        let base = offset - overlap.len() as u64;
        let mut window = Vec::with_capacity(overlap.len() + read);
        window.extend_from_slice(&overlap);
        window.extend_from_slice(&chunk[..read]);

        if window.len() >= width {
            for start in 0..=window.len() - width {
                let absolute = base + start as u64;
                if absolute + width as u64 <= offset || absolute + width as u64 > options.range.end
                {
                    continue;
                }
                if is_cancelled(cancellation) {
                    progress(absolute - options.range.start, total);
                    return Ok(finished(matches, false, true));
                }
                let bytes = &window[start..start + width];
                let Some((value, numeric, display)) = decode(options.scalar_type, bytes) else {
                    continue;
                };
                if !matches_filters(options, numeric, &display) {
                    continue;
                }
                if options
                    .max_results
                    .is_some_and(|maximum| matches.len() >= maximum)
                {
                    progress(absolute - options.range.start, total);
                    return Ok(finished(matches, true, false));
                }
                matches.push(OrfMatch {
                    phase: absolute as usize % width,
                    offset: absolute,
                    bytes: bytes.to_vec(),
                    hex: bytes.iter().map(|byte| format!("{byte:02X}")).collect(),
                    value,
                    display,
                });
            }
        }

        let overlap_len = (width - 1).min(window.len());
        overlap.clear();
        overlap.extend_from_slice(&window[window.len() - overlap_len..]);
        offset += read as u64;
        progress(offset - options.range.start, total);
    }

    Ok(finished(matches, false, false))
}

fn finished(matches: Vec<OrfMatch>, truncated: bool, cancelled: bool) -> OrfResult {
    OrfResult {
        matches,
        truncated,
        cancelled,
    }
}

fn decode(kind: OrfScalarType, bytes: &[u8]) -> Option<(OrfValue, f64, String)> {
    macro_rules! integer {
        ($value:expr, $variant:ident) => {{
            let value = $value;
            Some((OrfValue::$variant(value), value as f64, value.to_string()))
        }};
    }
    match kind {
        OrfScalarType::I8 => integer!(bytes[0] as i8 as i64, Signed),
        OrfScalarType::U8 => integer!(bytes[0] as u64, Unsigned),
        OrfScalarType::I16Le => {
            integer!(i16::from_le_bytes(bytes.try_into().unwrap()) as i64, Signed)
        }
        OrfScalarType::U16Le => integer!(
            u16::from_le_bytes(bytes.try_into().unwrap()) as u64,
            Unsigned
        ),
        OrfScalarType::I32Le => {
            integer!(i32::from_le_bytes(bytes.try_into().unwrap()) as i64, Signed)
        }
        OrfScalarType::U32Le => integer!(
            u32::from_le_bytes(bytes.try_into().unwrap()) as u64,
            Unsigned
        ),
        OrfScalarType::I64Le => integer!(i64::from_le_bytes(bytes.try_into().unwrap()), Signed),
        OrfScalarType::U64Le => integer!(u64::from_le_bytes(bytes.try_into().unwrap()), Unsigned),
        OrfScalarType::F32Le => float_value(f32::from_le_bytes(bytes.try_into().unwrap()) as f64),
        OrfScalarType::F64Le => float_value(f64::from_le_bytes(bytes.try_into().unwrap())),
    }
}

fn float_value(value: f64) -> Option<(OrfValue, f64, String)> {
    value
        .is_finite()
        .then(|| (OrfValue::Float(value), value, python_float_repr(value)))
}

fn matches_filters(options: &OrfOptions, value: f64, display: &str) -> bool {
    if options.minimum.is_some_and(|minimum| value < minimum)
        || options.maximum.is_some_and(|maximum| value > maximum)
    {
        return false;
    }
    if options.exclude_ranges.iter().any(|&(low, high)| {
        if options.scalar_type.is_float() {
            low <= value && value <= high
        } else {
            low.trunc() <= value && value <= high.trunc()
        }
    }) {
        return false;
    }
    if options.scalar_type.is_float()
        && options.decimal_places.is_some_and(|range| {
            let places = decimal_places(display);
            places < range.minimum || places > range.maximum
        })
    {
        return false;
    }
    value_search_matches(display, &options.value_search, options.whole_word)
}

fn decimal_places(repr: &str) -> usize {
    let (mantissa, exponent) = repr
        .split_once(['e', 'E'])
        .map_or((repr, 0), |(m, e)| (m, e.parse::<i32>().unwrap_or(0)));
    let fractional = mantissa.split_once('.').map_or(0, |(_, f)| f.len() as i32);
    let trailing_zeroes = mantissa
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'0')
        .count() as i32;
    (fractional - exponent - trailing_zeroes).max(0) as usize
}

fn value_search_matches(value: &str, expression: &str, whole_word: bool) -> bool {
    let expression = expression.trim();
    if expression.is_empty() {
        return true;
    }
    let value = value.to_lowercase();
    expression
        .split('|')
        .filter_map(|part| {
            let terms = part.split_whitespace().collect::<Vec<_>>();
            (!terms.is_empty()).then_some(terms)
        })
        .any(|terms| {
            terms.into_iter().all(|term| {
                let term = term.to_lowercase();
                if !whole_word {
                    return value.contains(&term);
                }
                value.match_indices(&term).any(|(start, found)| {
                    let before = value[..start].chars().next_back();
                    let after = value[start + found.len()..].chars().next();
                    !before.is_some_and(is_word_character) && !after.is_some_and(is_word_character)
                })
            })
        })
}

fn is_word_character(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

fn python_float_repr(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_owned();
    }
    let negative = value.is_sign_negative();
    let raw = value.abs().to_string();
    let (mantissa, explicit_exponent) = raw
        .split_once(['e', 'E'])
        .map_or((raw.as_str(), 0_i32), |(m, e)| (m, e.parse().unwrap()));
    let point = mantissa.find('.').unwrap_or(mantissa.len()) as i32;
    let all_digits = mantissa.chars().filter(|c| *c != '.').collect::<String>();
    let leading = all_digits.bytes().take_while(|b| *b == b'0').count();
    let mut digits = all_digits[leading..].trim_end_matches('0').to_owned();
    if digits.is_empty() {
        digits.push('0');
    }
    let exponent = explicit_exponent + point - leading as i32 - 1;
    let sign = if negative { "-" } else { "" };

    if !(-4..16).contains(&exponent) {
        let fraction = if digits.len() > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        let exponent_sign = if exponent >= 0 { '+' } else { '-' };
        return format!(
            "{sign}{}{fraction}e{exponent_sign}{:02}",
            &digits[..1],
            exponent.unsigned_abs()
        );
    }

    let decimal_position = exponent + 1;
    let fixed = if decimal_position <= 0 {
        format!("0.{}{}", "0".repeat((-decimal_position) as usize), digits)
    } else if decimal_position as usize >= digits.len() {
        format!(
            "{}{}.0",
            digits,
            "0".repeat(decimal_position as usize - digits.len())
        )
    } else {
        let position = decimal_position as usize;
        format!("{}.{}", &digits[..position], &digits[position..])
    };
    format!("{sign}{fixed}")
}

fn is_cancelled(cancellation: Option<&AtomicBool>) -> bool {
    cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_repr_and_decimal_places_follow_python_thresholds() {
        assert_eq!(python_float_repr(1.0), "1.0");
        assert_eq!(python_float_repr(-0.0), "-0.0");
        assert_eq!(python_float_repr(0.00001), "1e-05");
        assert_eq!(python_float_repr(1e16), "1e+16");
        assert_eq!(decimal_places("1.25"), 2);
        assert_eq!(decimal_places("1.0"), 0);
        assert_eq!(decimal_places("1000.0"), 0);
        assert_eq!(decimal_places("1e-05"), 5);
        assert_eq!(decimal_places("1.25e-05"), 7);
    }

    #[test]
    fn search_expression_is_or_of_ands_with_word_boundaries() {
        assert!(value_search_matches("123.45", "123 45 | no", false));
        assert!(value_search_matches("123.45", "123", true));
        assert!(!value_search_matches("123.45", "23", true));
    }
}
