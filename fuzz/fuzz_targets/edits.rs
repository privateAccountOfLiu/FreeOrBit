#![no_main]
use std::sync::Arc;

use freeorbit_core::{Document, MemorySource};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let seed_len = data.first().copied().unwrap_or(0) as usize;
    let seed_len = seed_len.min(data.len().saturating_sub(1));
    let seed = data.get(1..1 + seed_len).unwrap_or_default().to_vec();
    let commands = data.get(1 + seed_len..).unwrap_or_default();
    let mut document = Document::new(Arc::new(MemorySource::new(seed)));
    for command in commands.chunks(4).take(4096) {
        if command.len() < 4 {
            break;
        }
        let offset = u64::from(command[1]) % document.len().saturating_add(1);
        match command[0] % 5 {
            0 => {
                let _ = document.insert(offset, &command[2..]);
            }
            1 if offset < document.len() => {
                let length = u64::from(command[2]).min(document.len() - offset);
                let _ = document.delete(offset, length);
            }
            2 if offset < document.len() => {
                let count = command[2..].len().min((document.len() - offset) as usize);
                let _ = document.overwrite(offset, &command[2..2 + count]);
            }
            3 => {
                let _ = document.undo();
            }
            _ => {
                let _ = document.redo();
            }
        }
    }
    let _ = document.read(0, document.len().min(1024) as usize);
});
