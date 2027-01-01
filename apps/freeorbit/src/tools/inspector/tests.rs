use super::*;
use freeorbit_core::{ByteSource, SessionId, SourceCapabilities, SourceError, SourceId};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct CountedSource {
    id: SourceId,
    reads: AtomicUsize,
}
impl ByteSource for CountedSource {
    fn id(&self) -> SourceId {
        self.id
    }
    fn len(&self) -> u64 {
        8 * 1024 * 1024
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities::READ_ONLY
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let count = output.len().min(self.len().saturating_sub(offset) as usize);
        for (i, byte) in output[..count].iter_mut().enumerate() {
            *byte = (offset + i as u64) as u8;
        }
        Ok(count)
    }
}
fn view(document: &Document) -> InspectorView<'_> {
    InspectorView {
        owner: JobOwner {
            session_id: SessionId::new(),
            revision: document.revision(),
            source_generation: document.source_generation(),
        },
        document,
        cursor: 0,
        selection: Some((0, 1)),
        language: Language::English,
        byte_order: ByteOrder::Little,
        bytes_per_row: 16,
        process_pid: None,
        device: None,
        can_review_process: false,
        can_review_device: false,
    }
}

#[test]
fn selection_is_half_open_cached_and_invalidated_by_source_generation() {
    let source = Arc::new(CountedSource {
        id: SourceId::new(),
        reads: AtomicUsize::new(0),
    });
    let document = Document::new(source.clone());
    let mut view = view(&document);
    let mut inspector = Inspector::default();
    assert_eq!(
        inspector.selection_summary(&view).unwrap().unwrap(),
        (1, 1, 0.0, 1)
    );
    let reads = source.reads.load(Ordering::Relaxed);
    for _ in 0..20 {
        inspector.selection_summary(&view);
    }
    assert_eq!(source.reads.load(Ordering::Relaxed), reads);
    view.owner.source_generation += 1;
    inspector.selection_summary(&view);
    assert!(source.reads.load(Ordering::Relaxed) > reads);
    view.selection = Some((0, 8 * 1024 * 1024));
    let (length, count, entropy, unique) = inspector.selection_summary(&view).unwrap().unwrap();
    assert_eq!(
        (length, count, unique),
        (8 * 1024 * 1024, 4 * 1024 * 1024, 256)
    );
    assert!((entropy - 8.0).abs() < 1e-9);
    view.selection = None;
    assert!(inspector.selection_summary(&view).is_none());
    assert!(inspector.selection_cache.is_none());
}

#[test]
fn edit_revision_invalidates_statistics() {
    let mut document = Document::new(Arc::new(freeorbit_core::MemorySource::new(vec![0, 1])));
    let mut inspector = Inspector::default();
    let mut initial = view(&document);
    initial.selection = Some((0, 2));
    let owner = initial.owner;
    assert_eq!(inspector.selection_summary(&initial).unwrap().unwrap().3, 2);
    document.overwrite(1, &[0]).unwrap();
    let mut changed = view(&document);
    changed.selection = Some((0, 2));
    changed.owner.session_id = owner.session_id;
    assert_eq!(inspector.selection_summary(&changed).unwrap().unwrap().3, 1);
}

#[test]
#[ignore = "manual selection-cache microbenchmark"]
fn selection_cache_baseline() {
    let source = Arc::new(CountedSource {
        id: SourceId::new(),
        reads: AtomicUsize::new(0),
    });
    let document = Document::new(source);
    let mut view = view(&document);
    view.selection = Some((0, 4 * 1024 * 1024));
    let mut inspector = Inspector::default();
    let start = std::time::Instant::now();
    for _ in 0..20 {
        inspector.selection_key = None;
        std::hint::black_box(inspector.selection_summary(&view));
    }
    let cold = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..20 {
        std::hint::black_box(inspector.selection_summary(&view));
    }
    println!(
        "4 MiB selection / 20 frames: repeated={cold:?}, cached={:?}",
        start.elapsed()
    );
}
