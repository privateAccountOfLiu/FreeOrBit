use std::cmp::Ordering as CmpOrdering;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

use crate::{ByteView, DocumentError};

const NUMERIC_SEARCH_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}

impl NumericType {
    pub const ALL: [Self; 10] = [
        Self::I8,
        Self::U8,
        Self::I16,
        Self::U16,
        Self::I32,
        Self::U32,
        Self::I64,
        Self::U64,
        Self::F32,
        Self::F64,
    ];

    pub const fn width(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
        }
    }

    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::U8 => "u8",
            Self::I16 => "i16",
            Self::U16 => "u16",
            Self::I32 => "i32",
            Self::U32 => "u32",
            Self::I64 => "i64",
            Self::U64 => "u64",
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }

    const fn is_signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumericBound {
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

impl NumericBound {
    fn display(self) -> String {
        match self {
            Self::Signed(value) => value.to_string(),
            Self::Unsigned(value) => value.to_string(),
            Self::Float(value) => value.to_string(),
        }
    }

    fn partial_cmp_same_variant(self, other: Self) -> Option<CmpOrdering> {
        match (self, other) {
            (Self::Signed(left), Self::Signed(right)) => Some(left.cmp(&right)),
            (Self::Unsigned(left), Self::Unsigned(right)) => Some(left.cmp(&right)),
            (Self::Float(left), Self::Float(right)) => left.partial_cmp(&right),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumericSearchOptions {
    pub range: Range<u64>,
    pub minimum: Option<NumericBound>,
    pub maximum: Option<NumericBound>,
    pub max_results: Option<usize>,
}

impl Default for NumericSearchOptions {
    fn default() -> Self {
        Self {
            range: 0..0,
            minimum: None,
            maximum: None,
            max_results: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumericMatch {
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub value: NumericBound,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumericSearchResult {
    pub matches: Vec<NumericMatch>,
    pub truncated: bool,
    pub cancelled: bool,
}

#[derive(Debug, Error)]
pub enum NumericSearchError {
    #[error("numeric search range is outside the document")]
    InvalidRange,
    #[error("{bound} bound has the wrong variant for {numeric_type}")]
    InvalidBoundVariant {
        bound: &'static str,
        numeric_type: &'static str,
    },
    #[error("{bound} bound is outside the range of {numeric_type}")]
    BoundOutOfRange {
        bound: &'static str,
        numeric_type: &'static str,
    },
    #[error("{bound} floating-point bound must be finite")]
    NonFiniteBound { bound: &'static str },
    #[error("minimum bound exceeds maximum bound")]
    MinimumExceedsMaximum,
    #[error(transparent)]
    Document(#[from] DocumentError),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum NumericParseError {
    #[error("numeric bound is empty")]
    Empty,
    #[error("invalid {numeric_type} bound")]
    Invalid { numeric_type: &'static str },
    #[error("bound is outside the range of {numeric_type}")]
    OutOfRange { numeric_type: &'static str },
    #[error("floating-point bound must be finite")]
    NonFinite,
}

pub fn parse_numeric_bound(
    text: &str,
    numeric_type: NumericType,
) -> Result<NumericBound, NumericParseError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(NumericParseError::Empty);
    }
    if numeric_type.is_float() {
        let value = text
            .parse::<f64>()
            .map_err(|_| NumericParseError::Invalid {
                numeric_type: numeric_type.name(),
            })?;
        if !value.is_finite() {
            return Err(NumericParseError::NonFinite);
        }
        validate_integer_parse_range(numeric_type, NumericBound::Float(value))?;
        return Ok(NumericBound::Float(value));
    }

    let (negative, digits) = match text.as_bytes().first() {
        Some(b'+') => (false, &text[1..]),
        Some(b'-') => (true, &text[1..]),
        _ => (false, text),
    };
    let (radix, digits) = if let Some(rest) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        (16, rest)
    } else if let Some(rest) = digits
        .strip_prefix("0o")
        .or_else(|| digits.strip_prefix("0O"))
    {
        (8, rest)
    } else if let Some(rest) = digits
        .strip_prefix("0b")
        .or_else(|| digits.strip_prefix("0B"))
    {
        (2, rest)
    } else {
        (10, digits)
    };
    if digits.is_empty() {
        return Err(NumericParseError::Invalid {
            numeric_type: numeric_type.name(),
        });
    }
    let magnitude = u64::from_str_radix(digits, radix).map_err(|error| {
        if matches!(error.kind(), std::num::IntErrorKind::PosOverflow) {
            NumericParseError::OutOfRange {
                numeric_type: numeric_type.name(),
            }
        } else {
            NumericParseError::Invalid {
                numeric_type: numeric_type.name(),
            }
        }
    })?;

    if numeric_type.is_signed() {
        let value = if negative {
            if magnitude == i64::MAX as u64 + 1 {
                i64::MIN
            } else {
                -(i64::try_from(magnitude).map_err(|_| NumericParseError::OutOfRange {
                    numeric_type: numeric_type.name(),
                })?)
            }
        } else {
            i64::try_from(magnitude).map_err(|_| NumericParseError::OutOfRange {
                numeric_type: numeric_type.name(),
            })?
        };
        validate_integer_parse_range(numeric_type, NumericBound::Signed(value))?;
        Ok(NumericBound::Signed(value))
    } else {
        if negative {
            return Err(NumericParseError::OutOfRange {
                numeric_type: numeric_type.name(),
            });
        }
        validate_integer_parse_range(numeric_type, NumericBound::Unsigned(magnitude))?;
        Ok(NumericBound::Unsigned(magnitude))
    }
}

pub fn scan_numeric_document(
    document: &impl ByteView,
    numeric_type: NumericType,
    byte_order: ByteOrder,
    options: &NumericSearchOptions,
    cancellation: Option<&AtomicBool>,
) -> Result<NumericSearchResult, NumericSearchError> {
    scan_numeric_with_progress(
        document,
        numeric_type,
        byte_order,
        options,
        cancellation,
        |_, _| {},
    )
}

pub fn scan_numeric_with_progress(
    document: &impl ByteView,
    numeric_type: NumericType,
    byte_order: ByteOrder,
    options: &NumericSearchOptions,
    cancellation: Option<&AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> Result<NumericSearchResult, NumericSearchError> {
    validate_options(document, numeric_type, options)?;

    let width = numeric_type.width();
    let mut matches = Vec::new();
    let mut chunk = vec![0_u8; NUMERIC_SEARCH_CHUNK_SIZE];
    let mut overlap = Vec::new();
    let mut offset = options.range.start;
    let total = options.range.end - options.range.start;
    progress(0, total);

    while offset < options.range.end {
        if is_cancelled(cancellation) {
            return Ok(finished(matches, false, true));
        }
        let requested = (options.range.end - offset).min(NUMERIC_SEARCH_CHUNK_SIZE as u64) as usize;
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
                    return Ok(finished(matches, false, true));
                }
                let bytes = &window[start..start + width];
                let Some(value) = decode(numeric_type, byte_order, bytes) else {
                    continue;
                };
                if !within_bounds(value, options.minimum, options.maximum) {
                    continue;
                }
                if options
                    .max_results
                    .is_some_and(|maximum| matches.len() >= maximum)
                {
                    progress(absolute - options.range.start, total);
                    return Ok(finished(matches, true, false));
                }
                matches.push(NumericMatch {
                    offset: absolute,
                    bytes: bytes.to_vec(),
                    display: value.display(),
                    value,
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

fn validate_options(
    document: &impl ByteView,
    numeric_type: NumericType,
    options: &NumericSearchOptions,
) -> Result<(), NumericSearchError> {
    if options.range.start > options.range.end || options.range.end > document.len() {
        return Err(NumericSearchError::InvalidRange);
    }
    if let Some(minimum) = options.minimum {
        validate_bound(numeric_type, minimum, "minimum")?;
    }
    if let Some(maximum) = options.maximum {
        validate_bound(numeric_type, maximum, "maximum")?;
    }
    if let (Some(minimum), Some(maximum)) = (options.minimum, options.maximum)
        && minimum.partial_cmp_same_variant(maximum) == Some(CmpOrdering::Greater)
    {
        return Err(NumericSearchError::MinimumExceedsMaximum);
    }
    Ok(())
}

fn validate_bound(
    numeric_type: NumericType,
    bound: NumericBound,
    name: &'static str,
) -> Result<(), NumericSearchError> {
    let valid_variant = matches!(
        (numeric_type, bound),
        (
            NumericType::I8 | NumericType::I16 | NumericType::I32 | NumericType::I64,
            NumericBound::Signed(_)
        ) | (
            NumericType::U8 | NumericType::U16 | NumericType::U32 | NumericType::U64,
            NumericBound::Unsigned(_)
        ) | (NumericType::F32 | NumericType::F64, NumericBound::Float(_))
    );
    if !valid_variant {
        return Err(NumericSearchError::InvalidBoundVariant {
            bound: name,
            numeric_type: numeric_type.name(),
        });
    }
    if matches!(bound, NumericBound::Float(value) if !value.is_finite()) {
        return Err(NumericSearchError::NonFiniteBound { bound: name });
    }
    if !integer_bound_in_range(numeric_type, bound) {
        return Err(NumericSearchError::BoundOutOfRange {
            bound: name,
            numeric_type: numeric_type.name(),
        });
    }
    Ok(())
}

fn validate_integer_parse_range(
    numeric_type: NumericType,
    bound: NumericBound,
) -> Result<(), NumericParseError> {
    if integer_bound_in_range(numeric_type, bound) {
        Ok(())
    } else {
        Err(NumericParseError::OutOfRange {
            numeric_type: numeric_type.name(),
        })
    }
}

fn integer_bound_in_range(numeric_type: NumericType, bound: NumericBound) -> bool {
    match (numeric_type, bound) {
        (NumericType::I8, NumericBound::Signed(value)) => i8::try_from(value).is_ok(),
        (NumericType::I16, NumericBound::Signed(value)) => i16::try_from(value).is_ok(),
        (NumericType::I32, NumericBound::Signed(value)) => i32::try_from(value).is_ok(),
        (NumericType::I64, NumericBound::Signed(_)) => true,
        (NumericType::U8, NumericBound::Unsigned(value)) => u8::try_from(value).is_ok(),
        (NumericType::U16, NumericBound::Unsigned(value)) => u16::try_from(value).is_ok(),
        (NumericType::U32, NumericBound::Unsigned(value)) => u32::try_from(value).is_ok(),
        (NumericType::U64, NumericBound::Unsigned(_)) => true,
        (NumericType::F32, NumericBound::Float(value)) => value.abs() <= f32::MAX as f64,
        (NumericType::F64, NumericBound::Float(_)) => true,
        _ => false,
    }
}

fn decode(kind: NumericType, byte_order: ByteOrder, bytes: &[u8]) -> Option<NumericBound> {
    macro_rules! integer {
        ($type:ty, $variant:ident) => {{
            let array = bytes.try_into().expect("numeric width validated");
            let value = match byte_order {
                ByteOrder::Little => <$type>::from_le_bytes(array),
                ByteOrder::Big => <$type>::from_be_bytes(array),
            };
            Some(NumericBound::$variant(value as _))
        }};
    }
    match kind {
        NumericType::I8 => Some(NumericBound::Signed(bytes[0] as i8 as i64)),
        NumericType::U8 => Some(NumericBound::Unsigned(bytes[0] as u64)),
        NumericType::I16 => integer!(i16, Signed),
        NumericType::U16 => integer!(u16, Unsigned),
        NumericType::I32 => integer!(i32, Signed),
        NumericType::U32 => integer!(u32, Unsigned),
        NumericType::I64 => integer!(i64, Signed),
        NumericType::U64 => integer!(u64, Unsigned),
        NumericType::F32 => {
            let array = bytes.try_into().expect("numeric width validated");
            let value = match byte_order {
                ByteOrder::Little => f32::from_le_bytes(array),
                ByteOrder::Big => f32::from_be_bytes(array),
            } as f64;
            value.is_finite().then_some(NumericBound::Float(value))
        }
        NumericType::F64 => {
            let array = bytes.try_into().expect("numeric width validated");
            let value = match byte_order {
                ByteOrder::Little => f64::from_le_bytes(array),
                ByteOrder::Big => f64::from_be_bytes(array),
            };
            value.is_finite().then_some(NumericBound::Float(value))
        }
    }
}

fn within_bounds(
    value: NumericBound,
    minimum: Option<NumericBound>,
    maximum: Option<NumericBound>,
) -> bool {
    !minimum.is_some_and(|bound| value.partial_cmp_same_variant(bound) == Some(CmpOrdering::Less))
        && !maximum.is_some_and(|bound| {
            value.partial_cmp_same_variant(bound) == Some(CmpOrdering::Greater)
        })
}

fn finished(matches: Vec<NumericMatch>, truncated: bool, cancelled: bool) -> NumericSearchResult {
    NumericSearchResult {
        matches,
        truncated,
        cancelled,
    }
}

fn is_cancelled(cancellation: Option<&AtomicBool>) -> bool {
    cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed))
}
