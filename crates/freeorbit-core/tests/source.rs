use std::sync::{Arc, Barrier};

use freeorbit_core::{ByteSource, FileSource, MemorySource, SourceError};

fn assert_read_contract(source: &dyn ByteSource, expected: &[u8]) {
    assert_eq!(source.len(), expected.len() as u64);

    let mut all = vec![0; expected.len()];
    assert_eq!(source.read_at(0, &mut all).unwrap(), expected.len());
    assert_eq!(all, expected);

    let mut crossing = [0xCC; 8];
    let start = expected.len().saturating_sub(3);
    let count = source.read_at(start as u64, &mut crossing).unwrap();
    assert_eq!(count, expected.len() - start);
    assert_eq!(&crossing[..count], &expected[start..]);
    assert!(crossing[count..].iter().all(|byte| *byte == 0xCC));

    assert_eq!(source.read_at(source.len(), &mut crossing).unwrap(), 0);
    assert!(matches!(
        source.read_at(source.len() + 1, &mut crossing),
        Err(SourceError::OutOfBounds)
    ));
    assert_eq!(source.read_at(0, &mut []).unwrap(), 0);
}

#[test]
fn memory_and_file_sources_share_the_read_contract() {
    let data: Vec<u8> = (0..=255).cycle().take(4099).collect();
    let memory = MemorySource::new(data.clone());
    assert_read_contract(&memory, &data);

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.bin");
    std::fs::write(&path, &data).unwrap();
    let file = FileSource::open(path).unwrap();
    assert_read_contract(&file, &data);
}

#[test]
fn file_source_supports_concurrent_positional_random_reads() {
    let data: Vec<u8> = (0..1024 * 1024)
        .map(|index| ((index * 31 + 17) & 0xFF) as u8)
        .collect();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("concurrent.bin");
    std::fs::write(&path, &data).unwrap();
    let source = Arc::new(FileSource::open(path).unwrap());
    let expected = Arc::new(data);
    let workers = 12;
    let barrier = Arc::new(Barrier::new(workers));

    let threads: Vec<_> = (0..workers)
        .map(|worker| {
            let source = Arc::clone(&source);
            let expected = Arc::clone(&expected);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                for iteration in 0..500 {
                    let offset = (worker * 7919 + iteration * 3571) % (expected.len() - 257);
                    let length = 1 + (worker * 13 + iteration * 7) % 256;
                    let mut output = vec![0; length];
                    assert_eq!(source.read_at(offset as u64, &mut output).unwrap(), length);
                    assert_eq!(output, expected[offset..offset + length]);
                }
            })
        })
        .collect();

    for thread in threads {
        thread.join().unwrap();
    }
}
