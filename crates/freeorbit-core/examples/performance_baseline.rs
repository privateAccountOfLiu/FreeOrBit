use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use freeorbit_core::{
    ByteOrder, CompareOptions, Document, MemorySource, NumericBound, NumericSearchOptions,
    NumericType, OrfOptions, OrfScalarType, ScriptLimits, SearchOptions, SearchPattern,
    compare_documents, compare_with_progress, execute_script, scan_numeric_document,
    scan_numeric_with_progress, scan_orf_document, scan_orf_with_progress, search_document,
};

fn measured(name: &str, bytes: u64, operation: impl FnOnce()) {
    let started = Instant::now();
    operation();
    let elapsed = started.elapsed().max(Duration::from_nanos(1));
    let mib = bytes as f64 / (1024.0 * 1024.0);
    let throughput = mib / elapsed.as_secs_f64();
    println!("{name:24} {elapsed:>10.3?} {throughput:>10.1} MiB/s");
}

fn orf_baseline(document: &Document) {
    let bytes = document.len();
    // Reject all values in this deterministic dataset: both paths must scan
    // the complete range so throughput is not inflated by early result limits.
    let options = OrfOptions {
        scalar_type: OrfScalarType::U32Le,
        range: 0..bytes,
        minimum: Some(0.0),
        maximum: Some(0.0),
        max_results: None,
        ..Default::default()
    };
    measured("ORF copied-range path", bytes, || {
        let copied = document.read(0, usize::try_from(bytes).unwrap()).unwrap();
        let local = Document::new(Arc::new(MemorySource::new(copied)));
        black_box(scan_orf_document(&local, &options, None).unwrap());
    });
    measured("ORF snapshot streaming", bytes, || {
        let mut completed = 0;
        let result = scan_orf_with_progress(&document.snapshot(), &options, None, |done, total| {
            completed = done;
            assert_eq!(total, bytes);
        })
        .unwrap();
        assert_eq!(completed, bytes);
        black_box(result);
    });
}

fn compare_baseline(document: &Document) {
    let bytes = document.len();
    // Identical inputs force both paths to visit every chunk rather than
    // ending early at a difference-range bound. Throughput counts paired offsets.
    measured("compare copied snapshot", bytes, || {
        let copied = document.read(0, usize::try_from(bytes).unwrap()).unwrap();
        let local = Document::new(Arc::new(MemorySource::new(copied)));
        let result = compare_documents(&local, document, CompareOptions::default(), None).unwrap();
        assert!(!result.truncated);
        black_box(result);
    });
    measured("compare snapshot stream", bytes, || {
        let mut completed = 0;
        let result = compare_with_progress(
            &document.snapshot(),
            &document.snapshot(),
            CompareOptions::default(),
            None,
            |done, total| {
                completed = done;
                assert_eq!(total, bytes);
            },
        )
        .unwrap();
        assert_eq!(completed, bytes);
        assert!(!result.truncated);
        black_box(result);
    });
}

fn numeric_baseline(document: &Document) {
    let bytes = document.len();
    let options = NumericSearchOptions {
        range: 0..bytes,
        minimum: Some(NumericBound::Unsigned(0)),
        maximum: Some(NumericBound::Unsigned(0)),
        max_results: None,
    };
    measured("numeric copied-range", bytes, || {
        let copied = document.read(0, usize::try_from(bytes).unwrap()).unwrap();
        let local = Document::new(Arc::new(MemorySource::new(copied)));
        let result =
            scan_numeric_document(&local, NumericType::U32, ByteOrder::Little, &options, None)
                .unwrap();
        assert!(result.matches.is_empty());
        black_box(result);
    });
    measured("numeric snapshot stream", bytes, || {
        let mut completed = 0;
        let result = scan_numeric_with_progress(
            &document.snapshot(),
            NumericType::U32,
            ByteOrder::Little,
            &options,
            None,
            |done, total| {
                completed = done;
                assert_eq!(total, bytes);
            },
        )
        .unwrap();
        assert_eq!(completed, bytes);
        assert!(result.matches.is_empty());
        black_box(result);
    });
}

fn script_search_baseline(document: &Document) {
    let bytes = document.len();
    let limits = ScriptLimits {
        bytes_accessed: usize::try_from(bytes).unwrap(),
        ..ScriptLimits::default()
    };
    let all = format!("find_range 0 {bytes} FF FF FF FF FF");
    measured("script full-range find", bytes, || {
        let result = execute_script(document, &all, 0, limits, None).unwrap();
        assert!(result.output.is_empty());
        black_box(result);
    });
    let first = format!("find_first_range 0 {bytes} 11 30 4F 6E");
    let started = Instant::now();
    let result = execute_script(document, &first, 0, limits, None).unwrap();
    assert_eq!(result.cursor, 0);
    println!(
        "script first match       {:>10.3?} (range {:.1} MiB)",
        started.elapsed(),
        bytes as f64 / 1_048_576.0
    );
    black_box(result);
}

fn main() {
    let size = std::env::var("FREEORBIT_BENCH_MIB")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(64)
        * 1024
        * 1024;
    let data: Vec<u8> = (0..size)
        .map(|index| ((index.wrapping_mul(31).wrapping_add(17)) & 0xFF) as u8)
        .collect();
    let document = Document::new(Arc::new(MemorySource::new(data)));
    let bytes = document.len();

    println!(
        "FreeOrBit deterministic core baseline ({:.1} MiB)",
        bytes as f64 / 1_048_576.0
    );
    if std::env::var_os("FREEORBIT_BENCH_ORF_ONLY").is_some() {
        orf_baseline(&document);
        return;
    }
    if std::env::var_os("FREEORBIT_BENCH_COMPARE_ONLY").is_some() {
        compare_baseline(&document);
        return;
    }
    if std::env::var_os("FREEORBIT_BENCH_NUMERIC_ONLY").is_some() {
        numeric_baseline(&document);
        return;
    }
    if std::env::var_os("FREEORBIT_BENCH_SCRIPT_ONLY").is_some() {
        script_search_baseline(&document);
        return;
    }
    measured("random viewport reads", bytes, || {
        let mut checksum = 0_u64;
        for index in 0..100_000_u64 {
            let offset = index.wrapping_mul(7919) % bytes.saturating_sub(4096).max(1);
            let chunk = document.read(offset, 4096).unwrap();
            checksum ^= chunk.first().copied().unwrap_or_default() as u64;
        }
        black_box(checksum);
    });
    measured("hex pattern search", bytes, || {
        black_box(
            search_document(
                &document,
                &SearchPattern::hex("11 30 4F 6E").unwrap(),
                SearchOptions {
                    max_results: Some(100_000),
                },
                None,
            )
            .unwrap(),
        );
    });
    measured("numeric u32 scan", bytes, || {
        black_box(
            scan_numeric_document(
                &document,
                NumericType::U32,
                ByteOrder::Little,
                &NumericSearchOptions {
                    range: 0..bytes,
                    minimum: Some(NumericBound::Unsigned(0x1000_0000)),
                    maximum: Some(NumericBound::Unsigned(0x1000_FFFF)),
                    max_results: Some(100_000),
                },
                None,
            )
            .unwrap(),
        );
    });
    orf_baseline(&document);
    compare_baseline(&document);
    measured("fragmented edits/read", bytes, || {
        let mut edited = Document::new(Arc::new(MemorySource::new(vec![0; 8 * 1024 * 1024])));
        for index in 0..50_000_u64 {
            let offset = index.wrapping_mul(1543) % edited.len();
            edited.overwrite(offset, &[(index & 0xFF) as u8]).unwrap();
        }
        black_box(edited.read(0, 8 * 1024 * 1024).unwrap());
    });
}
