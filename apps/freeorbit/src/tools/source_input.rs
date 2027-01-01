/// Parse a decimal byte offset or an explicitly prefixed hexadecimal address.
pub(crate) fn parse_offset(text: &str) -> Option<u64> {
    let text = text.trim();
    text.strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .map_or_else(
            || text.parse().ok(),
            |hex| u64::from_str_radix(hex, 16).ok(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offsets_are_explicit_and_bounded() {
        assert_eq!(parse_offset(" 16 "), Some(16));
        assert_eq!(parse_offset("0x10"), Some(16));
        assert_eq!(parse_offset("0X10"), Some(16));
        for value in ["", "FF", "-1", "0x", "18446744073709551616"] {
            assert_eq!(parse_offset(value), None, "{value}");
        }
    }
}
