/// Decodes a single UTF-8 character at the start of `bytes`, if one fits.
pub(super) fn utf8_char_at(bytes: &[u8]) -> Option<char> {
    let width = match bytes.first()? {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let slice = bytes.get(..width)?;
    std::str::from_utf8(slice).ok()?.chars().next()
}

/// Renders a Unix timestamp (seconds) as UTC text when it falls inside the
/// plausible range 2000-01-01..2100-01-01.
pub(super) fn unix_timestamp_text(seconds: u64) -> Option<String> {
    const MIN: u64 = 946_684_800; // 2000-01-01T00:00:00Z
    const MAX: u64 = 4_102_444_800; // 2100-01-01T00:00:00Z
    if !(MIN..MAX).contains(&seconds) {
        return None;
    }
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    // Howard Hinnant's civil-from-days algorithm.
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = (year_of_era as i64) + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    if month <= 2 {
        year += 1;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        time / 3_600,
        (time / 60) % 60,
        time % 60
    ))
}

/// Length, Shannon entropy (bits/byte) and distinct-byte count of a buffer.
pub(super) fn selection_stats(bytes: &[u8]) -> (usize, f64, usize) {
    let mut counts = [0u64; 256];
    for &byte in bytes {
        counts[byte as usize] += 1;
    }
    let length = bytes.len();
    let unique = counts.iter().filter(|count| **count > 0).count();
    let entropy = if length == 0 {
        0.0
    } else {
        counts
            .iter()
            .filter(|count| **count > 0)
            .map(|count| {
                let probability = *count as f64 / length as f64;
                -probability * probability.log2()
            })
            .sum()
    };
    (length, entropy, unique)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_char_at_decodes_multibyte_and_rejects_garbage() {
        assert_eq!(utf8_char_at(b"A9"), Some('A'));
        assert_eq!(utf8_char_at("é".as_bytes()), Some('é'));
        assert_eq!(utf8_char_at("中".as_bytes()), Some('中'));
        assert_eq!(utf8_char_at(&[0xFF, 0x00]), None);
        assert_eq!(utf8_char_at(&[0xC3]), None);
        assert_eq!(utf8_char_at(&[]), None);
    }

    #[test]
    fn unix_timestamp_text_formats_plausible_range_only() {
        assert_eq!(
            unix_timestamp_text(1_735_689_600).as_deref(),
            Some("2025-01-01 00:00:00 UTC")
        );
        assert_eq!(
            unix_timestamp_text(946_684_800).as_deref(),
            Some("2000-01-01 00:00:00 UTC")
        );
        assert!(unix_timestamp_text(0).is_none());
        assert!(unix_timestamp_text(u64::MAX).is_none());
    }

    #[test]
    fn selection_stats_measure_entropy_and_unique_bytes() {
        let (length, entropy, unique) = selection_stats(&[0u8; 64]);
        assert_eq!((length, unique), (64, 1));
        assert!(entropy.abs() < 1e-9);
        let uniform: Vec<u8> = (0..=255).collect();
        let (length, entropy, unique) = selection_stats(&uniform);
        assert_eq!((length, unique), (256, 256));
        assert!((entropy - 8.0).abs() < 1e-9);
        assert_eq!(selection_stats(&[]), (0, 0.0, 0));
    }
}
