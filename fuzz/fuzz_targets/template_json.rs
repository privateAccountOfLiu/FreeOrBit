#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() <= 1024 * 1024 && let Ok(json) = std::str::from_utf8(data) {
        let _ = freeorbit_core::load_template_json(json);
    }
});
