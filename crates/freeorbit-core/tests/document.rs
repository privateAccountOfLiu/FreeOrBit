use std::sync::Arc;

use freeorbit_core::{
    ByteSource, ByteView, Document, DocumentError, FileSource, MemorySource, ReplaceAllOptions,
    SearchPattern, SourceCapabilities, SourceError, SourceId, replace_all,
};

struct FixedSource {
    id: SourceId,
    data: Vec<u8>,
}

struct SparseSource {
    id: SourceId,
}

impl ByteSource for SparseSource {
    fn id(&self) -> SourceId {
        self.id
    }

    fn len(&self) -> u64 {
        8
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities::READ_ONLY
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        if offset >= 4 {
            return Err(SourceError::Unreadable);
        }
        let count = output.len().min((4 - offset) as usize);
        output[..count].copy_from_slice(&[0x10, 0x20, 0x30, 0x40][offset as usize..][..count]);
        Ok(count)
    }

    fn read_at_masked(
        &self,
        offset: u64,
        output: &mut [u8],
        available: &mut [bool],
    ) -> Result<usize, SourceError> {
        if output.len() != available.len() || offset > self.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min((self.len() - offset) as usize);
        output[..count].fill(0);
        available[..count].fill(false);
        for index in 0..count {
            let position = offset + index as u64;
            if position < 4 {
                output[index] = [0x10, 0x20, 0x30, 0x40][position as usize];
                available[index] = true;
            }
        }
        Ok(count)
    }
}

impl FixedSource {
    fn new(data: Vec<u8>) -> Self {
        Self {
            id: MemorySource::new(Vec::new()).id(),
            data,
        }
    }
}

impl ByteSource for FixedSource {
    fn id(&self) -> SourceId {
        self.id
    }

    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities::READ_ONLY
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        let start = usize::try_from(offset).map_err(|_| SourceError::OutOfBounds)?;
        if start > self.data.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min(self.data.len() - start);
        output[..count].copy_from_slice(&self.data[start..start + count]);
        Ok(count)
    }
}

#[test]
fn saves_repeatedly_to_the_current_path() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("current.bin");
    std::fs::write(&path, [0x10, 0x20, 0x30]).unwrap();

    let source = FileSource::open(&path).unwrap();
    let mut document = Document::with_path(Arc::new(source), path.clone());
    document.overwrite(1, &[0xAA]).unwrap();
    document.save_as(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), [0x10, 0xAA, 0x30]);
    assert!(!document.is_dirty());

    document.insert(3, &[0x40]).unwrap();
    document.save_as(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), [0x10, 0xAA, 0x30, 0x40]);
    assert!(!document.is_dirty());
}

#[test]
fn masked_reads_preserve_sparse_holes_without_inventing_zero_bytes() {
    let source = Arc::new(SparseSource {
        id: SourceId::new(),
    });
    let document = Document::new(source);

    let (bytes, available) = document.read_with_availability(2, 6).unwrap();
    assert_eq!(bytes, [0x30, 0x40, 0, 0, 0, 0]);
    assert_eq!(available, [true, true, false, false, false, false]);
    assert!(matches!(
        document.read(4, 1),
        Err(DocumentError::Source(SourceError::Unreadable))
    ));
}

#[test]
fn export_copy_preserves_document_identity_and_dirty_state() {
    let directory = tempfile::tempdir().unwrap();
    let original = directory.path().join("original.bin");
    let exported = directory.path().join("exported.bin");
    std::fs::write(&original, b"ABCD").unwrap();
    let source = FileSource::open(&original).unwrap();
    let mut document = Document::with_path(Arc::new(source), original.clone());
    document.overwrite(1, b"Z").unwrap();

    document.export_copy(&exported).unwrap();

    assert_eq!(document.path(), Some(original.as_path()));
    assert!(document.is_dirty());
    assert_eq!(std::fs::read(exported).unwrap(), b"AZCD");
}

#[test]
fn edits_across_piece_boundaries() {
    let source = Arc::new(MemorySource::new(b"0123456789".to_vec()));
    let mut document = Document::new(source);

    document.replace(3, 4, b"AB").unwrap();
    document.insert(5, b"xyz").unwrap();
    document.delete(1, 2).unwrap();

    assert_eq!(document.read(0, 64).unwrap(), b"0ABxyz789");
}

#[test]
fn undo_redo_tracks_clean_revision() {
    let source = Arc::new(MemorySource::new(b"abcdef".to_vec()));
    let mut document = Document::new(source);

    assert_eq!(document.revision(), 0);
    document.overwrite(2, b"XY").unwrap();
    assert_eq!(document.revision(), 1);
    document.overwrite(2, b"XY").unwrap();
    assert_eq!(document.revision(), 1);
    assert!(document.is_dirty());
    assert!(document.undo().unwrap());
    assert_eq!(document.revision(), 2);
    assert_eq!(document.read(0, 10).unwrap(), b"abcdef");
    assert!(!document.is_dirty());
    assert!(!document.undo().unwrap());
    assert_eq!(document.revision(), 2);
    assert!(document.redo().unwrap());
    assert_eq!(document.revision(), 3);
    assert_eq!(document.read(0, 10).unwrap(), b"abXYef");
    assert!(!document.redo().unwrap());
    assert_eq!(document.revision(), 3);
}

#[test]
fn batch_edit_and_noop_update_revision_once() {
    let source = Arc::new(MemorySource::new(b"one one".to_vec()));
    let mut document = Document::new(source);

    replace_all(
        &mut document,
        &SearchPattern::ascii("one").unwrap(),
        b"one",
        ReplaceAllOptions {
            range: 0..7,
            max_replacements: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(document.revision(), 0);

    replace_all(
        &mut document,
        &SearchPattern::ascii("one").unwrap(),
        b"two",
        ReplaceAllOptions {
            range: 0..7,
            max_replacements: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(document.read(0, 7).unwrap(), b"two two");
    assert_eq!(document.revision(), 1);
}

#[test]
fn save_streams_the_logical_document() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("output.bin");
    let source = Arc::new(MemorySource::new(b"header-body-tail".to_vec()));
    let mut document = Document::new(source);

    document.replace(7, 4, b"payload").unwrap();
    let revision = document.revision();
    document.save_as(&path).unwrap();

    assert_eq!(std::fs::read(path).unwrap(), b"header-payload-tail");
    assert!(!document.is_dirty());
    assert_eq!(document.revision(), revision);
}

#[test]
fn snapshot_preserves_revision_and_bytes_after_more_edits() {
    let mut document = Document::new(Arc::new(MemorySource::new(b"abcdef".to_vec())));
    document.replace(1, 2, b"XYZ").unwrap();
    let snapshot = document.snapshot();
    let snapshot_revision = snapshot.revision();
    let source_id = snapshot.source_id();

    document.replace(0, 4, b"later").unwrap();

    assert_eq!(snapshot.read(0, 32).unwrap(), b"aXYZdef");
    assert_eq!(snapshot.revision(), snapshot_revision);
    assert_eq!(snapshot.source_id(), source_id);
    assert_ne!(document.revision(), snapshot.revision());
    assert_ne!(document.read(0, 32).unwrap(), snapshot.read(0, 32).unwrap());
}

#[test]
fn fixed_length_source_allows_overwrite_but_rejects_resize() {
    let source = Arc::new(FixedSource::new(b"fixed".to_vec()));
    let mut document = Document::new(source);

    document.overwrite(1, b"IX").unwrap();
    assert_eq!(document.read(0, 16).unwrap(), b"fIXed");
    assert!(matches!(
        document.insert(0, b"!"),
        Err(DocumentError::FixedLength)
    ));
    assert!(matches!(
        document.delete(0, 1),
        Err(DocumentError::FixedLength)
    ));
    assert_eq!(document.read(0, 16).unwrap(), b"fIXed");
}

#[test]
fn overlay_ranges_merge_adjacent_added_pieces_and_enforce_limits() {
    let mut document = Document::new(Arc::new(FixedSource::new(vec![0_u8; 32])));
    document.overwrite(2, &[1, 2]).unwrap();
    document.overwrite(4, &[3, 4]).unwrap();
    document.overwrite(12, &[5]).unwrap();
    assert_eq!(document.overlay_ranges(8, 32).unwrap(), [2..6, 12..13]);
    assert!(matches!(
        document.overlay_ranges(1, 32),
        Err(DocumentError::OverlayLimit)
    ));
    assert!(matches!(
        document.overlay_ranges(8, 4),
        Err(DocumentError::OverlayLimit)
    ));
    document.undo().unwrap();
    assert_eq!(document.overlay_ranges(8, 32).unwrap(), vec![2..6]);
    document.redo().unwrap();
    assert_eq!(document.overlay_ranges(8, 32).unwrap(), [2..6, 12..13]);
}

#[test]
fn recovery_patch_round_trips_and_rejects_changed_baseline_atomically() {
    let baseline = b"abcdef".to_vec();
    let mut edited = Document::new(Arc::new(MemorySource::new(baseline.clone())));
    edited.replace(1, 2, b"XYZ").unwrap();
    edited.overwrite(5, b"!").unwrap();
    let expected = edited.read(0, 32).unwrap();
    let patch = edited.recovery_edits(16, 1024).unwrap();

    let mut restored = Document::new(Arc::new(MemorySource::new(baseline)));
    restored.apply_recovery_edits(&patch).unwrap();
    assert_eq!(restored.read(0, 32).unwrap(), expected);
    assert!(restored.is_dirty());

    let mut changed = Document::new(Arc::new(MemorySource::new(b"aQcdef".to_vec())));
    let before = changed.read(0, 32).unwrap();
    assert!(matches!(
        changed.apply_recovery_edits(&patch),
        Err(DocumentError::RecoveryMismatch)
    ));
    assert_eq!(changed.read(0, 32).unwrap(), before);
    assert!(!changed.is_dirty());
}

#[test]
fn deterministic_edit_sequences_match_vec_model_with_undo_redo() {
    let initial: Vec<u8> = (0..64).collect();
    let mut document = Document::new(Arc::new(MemorySource::new(initial.clone())));
    let mut model = initial;
    let mut states = vec![model.clone()];
    let mut seed = 0xD1B5_4A32_D192_ED03_u64;

    for step in 0..2_000_u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let offset = (seed as usize) % (model.len() + 1);
        let removable = model.len() - offset;
        let remove_len = ((seed >> 16) as usize % 9).min(removable);
        let insert_len = (seed >> 32) as usize % 9;
        let inserted: Vec<u8> = (0..insert_len)
            .map(|index| seed.wrapping_add(step).wrapping_add(index as u64) as u8)
            .collect();
        let before = model.clone();

        document
            .replace(offset as u64, remove_len as u64, &inserted)
            .unwrap();
        model.splice(offset..offset + remove_len, inserted);
        if model != before {
            states.push(model.clone());
        }
        assert_eq!(document.read(0, model.len() + 1).unwrap(), model);
        assert_eq!(document.len(), model.len() as u64);
    }

    for expected in states.iter().rev().skip(1) {
        assert!(document.undo().unwrap());
        assert_eq!(document.read(0, expected.len() + 1).unwrap(), *expected);
    }
    assert!(!document.undo().unwrap());
    for expected in states.iter().skip(1) {
        assert!(document.redo().unwrap());
        assert_eq!(document.read(0, expected.len() + 1).unwrap(), *expected);
    }
    assert!(!document.redo().unwrap());
}

#[test]
fn export_cannot_clobber_sibling_files_or_replace_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.bin");
    let tmp = dir.path().join(".data.bin.freeorbit.tmp");
    let bak = dir.path().join(".data.bin.freeorbit.bak");
    std::fs::write(&file, b"old").unwrap();
    std::fs::write(&tmp, b"existing").unwrap();
    std::fs::write(&bak, b"backup").unwrap();
    let doc = Document::new(Arc::new(MemorySource::new(b"new".to_vec())));
    doc.export_copy(&file).unwrap();
    assert_eq!(std::fs::read(&tmp).unwrap(), b"existing");
    assert_eq!(std::fs::read(&bak).unwrap(), b"backup");
    assert_eq!(std::fs::read(&file).unwrap(), b"new");
    let directory = dir.path().join("folder");
    std::fs::create_dir(&directory).unwrap();
    assert!(doc.export_copy(&directory).is_err());
    assert!(directory.is_dir());
}

#[test]
fn recovery_limits_include_both_sides_of_an_edit_after_undo() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = Document::new(Arc::new(MemorySource::new(b"abcd".to_vec())));
    doc.replace(0, 2, b"hello").unwrap();
    assert!(matches!(
        doc.recovery_edits(0, 7),
        Err(DocumentError::OverlayLimit)
    ));
    assert!(matches!(
        doc.recovery_edits(1, 6),
        Err(DocumentError::OverlayLimit)
    ));
    assert_eq!(doc.recovery_edits(1, 7).unwrap().len(), 1);
    doc.save_as(dir.path().join("test.bin")).unwrap();
    doc.undo().unwrap();
    assert!(matches!(
        doc.recovery_edits(1, 6),
        Err(DocumentError::OverlayLimit)
    ));
    let inverse = doc.recovery_edits(1, 7).unwrap();
    assert_eq!(inverse[0].expected, b"hello");
    assert_eq!(inverse[0].replacement, b"ab");
}
