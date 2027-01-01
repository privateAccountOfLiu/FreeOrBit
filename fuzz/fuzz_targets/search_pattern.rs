#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() <= 64 * 1024 && let Ok(text) = std::str::from_utf8(data) {
        let _ = freeorbit_core::SearchPattern::ascii(text);
        let _ = freeorbit_core::SearchPattern::hex(text);
    }
});
