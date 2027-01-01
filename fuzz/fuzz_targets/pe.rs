#![no_main]
use std::sync::Arc;

use freeorbit_core::{Document, MemorySource};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() <= 1024 * 1024 {
        let document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        let _ = freeorbit_core::parse_pe_image(&document);
    }
});
