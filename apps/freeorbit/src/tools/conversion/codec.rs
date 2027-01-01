#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversionType {
    Utf8,
    Ascii,
    Utf16LittleEndian,
    Utf16BigEndian,
    I8,
    U8,
    I16LittleEndian,
    I16BigEndian,
    U16LittleEndian,
    U16BigEndian,
    I32LittleEndian,
    I32BigEndian,
    U32LittleEndian,
    U32BigEndian,
    I64LittleEndian,
    I64BigEndian,
    U64LittleEndian,
    U64BigEndian,
    F16LittleEndian,
    F16BigEndian,
    F32LittleEndian,
    F32BigEndian,
    F64LittleEndian,
    F64BigEndian,
}

pub(crate) const CONVERSION_TYPES: &[(ConversionType, &str)] = &[
    (ConversionType::Utf8, "UTF-8 text"),
    (ConversionType::Ascii, "ASCII text"),
    (ConversionType::Utf16LittleEndian, "UTF-16 LE text"),
    (ConversionType::Utf16BigEndian, "UTF-16 BE text"),
    (ConversionType::I8, "int8 (signed)"),
    (ConversionType::U8, "uint8"),
    (ConversionType::I16LittleEndian, "int16 little-endian"),
    (ConversionType::I16BigEndian, "int16 big-endian"),
    (ConversionType::U16LittleEndian, "uint16 little-endian"),
    (ConversionType::U16BigEndian, "uint16 big-endian"),
    (ConversionType::I32LittleEndian, "int32 little-endian"),
    (ConversionType::I32BigEndian, "int32 big-endian"),
    (ConversionType::U32LittleEndian, "uint32 little-endian"),
    (ConversionType::U32BigEndian, "uint32 big-endian"),
    (ConversionType::I64LittleEndian, "int64 little-endian"),
    (ConversionType::I64BigEndian, "int64 big-endian"),
    (ConversionType::U64LittleEndian, "uint64 little-endian"),
    (ConversionType::U64BigEndian, "uint64 big-endian"),
    (ConversionType::F16LittleEndian, "float16 little-endian"),
    (ConversionType::F16BigEndian, "float16 big-endian"),
    (ConversionType::F32LittleEndian, "float32 little-endian"),
    (ConversionType::F32BigEndian, "float32 big-endian"),
    (ConversionType::F64LittleEndian, "float64 little-endian"),
    (ConversionType::F64BigEndian, "float64 big-endian"),
];

pub(crate) fn conversion_name(kind: ConversionType) -> &'static str {
    CONVERSION_TYPES
        .iter()
        .find_map(|(candidate, name)| (*candidate == kind).then_some(*name))
        .unwrap_or("Unknown")
}

pub(crate) fn convert(data: &[u8], kind: ConversionType) -> String {
    match kind {
        ConversionType::Utf8 => String::from_utf8_lossy(data).into_owned(),
        ConversionType::Ascii => data
            .iter()
            .map(|byte| {
                if byte.is_ascii() {
                    char::from(*byte)
                } else {
                    '\u{FFFD}'
                }
            })
            .collect(),
        ConversionType::Utf16LittleEndian => decode_utf16(data, u16::from_le_bytes),
        ConversionType::Utf16BigEndian => decode_utf16(data, u16::from_be_bytes),
        ConversionType::I8 => values(data, 1, |chunk| i8::from_ne_bytes([chunk[0]]).to_string()),
        ConversionType::U8 => values(data, 1, |chunk| chunk[0].to_string()),
        ConversionType::I16LittleEndian => values(data, 2, |chunk| {
            i16::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::I16BigEndian => values(data, 2, |chunk| {
            i16::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U16LittleEndian => values(data, 2, |chunk| {
            u16::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U16BigEndian => values(data, 2, |chunk| {
            u16::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::I32LittleEndian => values(data, 4, |chunk| {
            i32::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::I32BigEndian => values(data, 4, |chunk| {
            i32::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U32LittleEndian => values(data, 4, |chunk| {
            u32::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U32BigEndian => values(data, 4, |chunk| {
            u32::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::I64LittleEndian => values(data, 8, |chunk| {
            i64::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::I64BigEndian => values(data, 8, |chunk| {
            i64::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U64LittleEndian => values(data, 8, |chunk| {
            u64::from_le_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::U64BigEndian => values(data, 8, |chunk| {
            u64::from_be_bytes(chunk.try_into().unwrap()).to_string()
        }),
        ConversionType::F16LittleEndian => values(data, 2, |chunk| {
            half::f16::from_bits(u16::from_le_bytes(chunk.try_into().unwrap()))
                .to_f32()
                .to_string()
        }),
        ConversionType::F16BigEndian => values(data, 2, |chunk| {
            half::f16::from_bits(u16::from_be_bytes(chunk.try_into().unwrap()))
                .to_f32()
                .to_string()
        }),
        ConversionType::F32LittleEndian => values(data, 4, |chunk| {
            format!("{:?}", f32::from_le_bytes(chunk.try_into().unwrap()))
        }),
        ConversionType::F32BigEndian => values(data, 4, |chunk| {
            format!("{:?}", f32::from_be_bytes(chunk.try_into().unwrap()))
        }),
        ConversionType::F64LittleEndian => values(data, 8, |chunk| {
            format!("{:?}", f64::from_le_bytes(chunk.try_into().unwrap()))
        }),
        ConversionType::F64BigEndian => values(data, 8, |chunk| {
            format!("{:?}", f64::from_be_bytes(chunk.try_into().unwrap()))
        }),
    }
}

fn decode_utf16(data: &[u8], decode: fn([u8; 2]) -> u16) -> String {
    let units = data
        .chunks_exact(2)
        .map(|chunk| decode([chunk[0], chunk[1]]));
    let mut result = char::decode_utf16(units)
        .map(|item| item.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<String>();
    if !data.len().is_multiple_of(2) {
        result.push(char::REPLACEMENT_CHARACTER);
    }
    result
}

fn values(data: &[u8], size: usize, render: impl Fn(&[u8]) -> String) -> String {
    let mut lines = Vec::new();
    if !data.len().is_multiple_of(size) {
        lines.push(format!(
            "Selection length {} is not a multiple of {size}; {} trailing byte(s) ignored.",
            data.len(),
            data.len() % size
        ));
        lines.push(String::new());
    }
    lines.extend(data.chunks_exact(size).enumerate().map(|(index, chunk)| {
        let offset = index * size;
        format!("Offset +0x{offset:X} ({offset}): {}", render(chunk))
    }));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_conversion_reports_offsets_and_trailing_bytes() {
        let output = convert(&[0x34, 0x12, 0x78], ConversionType::U16LittleEndian);
        assert!(output.contains("1 trailing byte(s) ignored"));
        assert!(output.contains("Offset +0x0 (0): 4660"));
    }

    #[test]
    fn text_conversions_replace_invalid_input() {
        assert_eq!(convert(&[b'A', 0xFF], ConversionType::Ascii), "A\u{FFFD}");
        assert_eq!(
            convert(&[b'A', 0, 0xFF], ConversionType::Utf16LittleEndian),
            "A\u{FFFD}"
        );
    }

    #[test]
    fn big_endian_float_conversion_matches_value() {
        assert!(convert(&1.5_f32.to_be_bytes(), ConversionType::F32BigEndian).ends_with("1.5"));
    }

    #[test]
    fn float16_conversion_supports_both_byte_orders() {
        assert!(convert(&[0x00, 0x3E], ConversionType::F16LittleEndian).ends_with("1.5"));
        assert!(convert(&[0x3E, 0x00], ConversionType::F16BigEndian).ends_with("1.5"));
    }
}
