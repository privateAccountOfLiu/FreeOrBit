use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use crate::source::{
    ByteSource, RegionState, SourceCapabilities, SourceError, SourceId, SourceRegion, write_all_at,
};

static NEXT_DOCUMENT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Original { offset: u64, len: u64 },
    Added { offset: u64, len: u64 },
}

impl Piece {
    fn len(&self) -> u64 {
        match self {
            Self::Original { len, .. } | Self::Added { len, .. } => *len,
        }
    }

    fn slice(&self, offset: u64, len: u64) -> Self {
        match self {
            Self::Original { offset: base, .. } => Self::Original {
                offset: base + offset,
                len,
            },
            Self::Added { offset: base, .. } => Self::Added {
                offset: base + offset,
                len,
            },
        }
    }
}

#[derive(Debug, Clone)]
struct Edit {
    offset: u64,
    removed: Vec<u8>,
    inserted: Vec<u8>,
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    edits: Vec<Edit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEdit {
    pub offset: u64,
    pub expected: Vec<u8>,
    pub replacement: Vec<u8>,
}

#[derive(Debug, Error)]
pub enum DocumentError {
    #[error("byte range is outside the document")]
    OutOfBounds,
    #[error("document is too large for this operation")]
    TooLarge,
    #[error("this source has a fixed length")]
    FixedLength,
    #[error("operation was cancelled")]
    Cancelled,
    #[error("overlay exceeds the requested range or byte limit")]
    OverlayLimit,
    #[error("recovery patch does not match the current baseline bytes")]
    RecoveryMismatch,
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub struct Document {
    instance_id: u64,
    source: Arc<dyn ByteSource>,
    pieces: Vec<Piece>,
    len: u64,
    added: Arc<Vec<u8>>,
    history: Vec<HistoryEntry>,
    history_cursor: usize,
    clean_cursor: Option<usize>,
    revision: u64,
    path: Option<PathBuf>,
}

impl Document {
    pub fn new(source: Arc<dyn ByteSource>) -> Self {
        let len = source.len();
        let pieces = if len == 0 {
            Vec::new()
        } else {
            vec![Piece::Original { offset: 0, len }]
        };
        Self {
            instance_id: NEXT_DOCUMENT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
            source,
            pieces,
            len,
            added: Arc::new(Vec::new()),
            history: Vec::new(),
            history_cursor: 0,
            clean_cursor: Some(0),
            revision: 0,
            path: None,
        }
    }

    pub fn with_path(source: Arc<dyn ByteSource>, path: PathBuf) -> Self {
        let mut document = Self::new(source);
        document.path = Some(path);
        document
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_dirty(&self) -> bool {
        self.clean_cursor != Some(self.history_cursor)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Process-local identity of this document instance, preserved by snapshots.
    pub fn instance_id(&self) -> u64 {
        self.instance_id
    }

    pub fn source_id(&self) -> SourceId {
        self.source.id()
    }

    pub fn source_generation(&self) -> u64 {
        self.source.generation()
    }

    pub fn source_capabilities(&self) -> SourceCapabilities {
        self.source.capabilities()
    }

    pub fn snapshot(&self) -> DocumentSnapshot {
        DocumentSnapshot {
            instance_id: self.instance_id,
            source: Arc::clone(&self.source),
            pieces: self.pieces.clone(),
            len: self.len,
            added: Arc::clone(&self.added),
            revision: self.revision,
            source_id: self.source.id(),
            source_generation: self.source.generation(),
        }
    }

    pub fn overlay_ranges(
        &self,
        max_ranges: usize,
        max_bytes: u64,
    ) -> Result<Vec<std::ops::Range<u64>>, DocumentError> {
        if self.source.capabilities().resizable {
            return Err(DocumentError::FixedLength);
        }
        let mut candidates = Vec::new();
        for entry in &self.history[..self.history_cursor] {
            for edit in &entry.edits {
                let length = edit.removed.len().max(edit.inserted.len()) as u64;
                if length > 0 {
                    let end = edit
                        .offset
                        .checked_add(length)
                        .ok_or(DocumentError::TooLarge)?;
                    candidates.push(edit.offset..end);
                }
            }
        }
        candidates.sort_unstable_by_key(|range| range.start);
        let mut ranges: Vec<std::ops::Range<u64>> = Vec::new();
        for candidate in candidates {
            if let Some(previous) = ranges.last_mut()
                && candidate.start <= previous.end
            {
                previous.end = previous.end.max(candidate.end);
            } else {
                if ranges.len() >= max_ranges {
                    return Err(DocumentError::OverlayLimit);
                }
                ranges.push(candidate);
            }
        }
        let total = ranges.iter().try_fold(0_u64, |total, range| {
            total
                .checked_add(range.end - range.start)
                .ok_or(DocumentError::TooLarge)
        })?;
        if total > max_bytes {
            return Err(DocumentError::OverlayLimit);
        }
        Ok(ranges)
    }

    pub fn recovery_edits(
        &self,
        max_edits: usize,
        max_bytes: u64,
    ) -> Result<Vec<RecoveryEdit>, DocumentError> {
        let clean = self.clean_cursor.ok_or(DocumentError::RecoveryMismatch)?;
        let mut output = Vec::new();
        if clean <= self.history_cursor {
            for entry in &self.history[clean..self.history_cursor] {
                for edit in entry.edits.iter().rev() {
                    output.push(RecoveryEdit {
                        offset: edit.offset,
                        expected: edit.removed.clone(),
                        replacement: edit.inserted.clone(),
                    });
                }
            }
        } else {
            for entry in self.history[self.history_cursor..clean].iter().rev() {
                for edit in &entry.edits {
                    output.push(RecoveryEdit {
                        offset: edit.offset,
                        expected: edit.inserted.clone(),
                        replacement: edit.removed.clone(),
                    });
                }
            }
        }
        if output.len() > max_edits {
            return Err(DocumentError::OverlayLimit);
        }
        let total = output.iter().try_fold(0_u64, |total, edit| {
            total
                .checked_add(edit.expected.len() as u64)
                .and_then(|total| total.checked_add(edit.replacement.len() as u64))
                .ok_or(DocumentError::TooLarge)
        })?;
        if total > max_bytes {
            return Err(DocumentError::OverlayLimit);
        }
        Ok(output)
    }

    pub fn apply_recovery_edits(&mut self, edits: &[RecoveryEdit]) -> Result<(), DocumentError> {
        let pieces = self.pieces.clone();
        let len = self.len;
        let added = Arc::clone(&self.added);
        let history = self.history.clone();
        let history_cursor = self.history_cursor;
        let clean_cursor = self.clean_cursor;
        let revision = self.revision;
        let result = (|| {
            for edit in edits {
                let current = self.read(edit.offset, edit.expected.len())?;
                if current != edit.expected {
                    return Err(DocumentError::RecoveryMismatch);
                }
                self.commit_overwrite(
                    edit.offset,
                    edit.expected.clone(),
                    edit.replacement.clone(),
                )?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.pieces = pieces;
            self.len = len;
            self.added = added;
            self.history = history;
            self.history_cursor = history_cursor;
            self.clean_cursor = clean_cursor;
            self.revision = revision;
        }
        result
    }

    pub fn can_undo(&self) -> bool {
        self.history_cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_cursor < self.history.len()
    }

    pub fn read(&self, offset: u64, length: usize) -> Result<Vec<u8>, DocumentError> {
        if offset > self.len() {
            return Err(DocumentError::OutOfBounds);
        }
        let available = (self.len() - offset).min(length as u64) as usize;
        let mut output = vec![0_u8; available];
        let actual = self.read_into(offset, &mut output)?;
        output.truncate(actual);
        Ok(output)
    }

    pub fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        if offset > self.len() {
            return Err(DocumentError::OutOfBounds);
        }
        let target = (self.len() - offset).min(output.len() as u64) as usize;
        let mut logical = 0_u64;
        let mut written = 0_usize;
        for piece in &self.pieces {
            let piece_end = logical + piece.len();
            if offset + written as u64 >= piece_end {
                logical = piece_end;
                continue;
            }
            let in_piece = (offset + written as u64).saturating_sub(logical);
            let count = ((piece.len() - in_piece) as usize).min(target - written);
            match piece {
                Piece::Original { offset: base, .. } => {
                    let read = self
                        .source
                        .read_at(base + in_piece, &mut output[written..written + count])?;
                    if read != count {
                        return Err(DocumentError::OutOfBounds);
                    }
                }
                Piece::Added { offset: base, .. } => {
                    let start =
                        usize::try_from(base + in_piece).map_err(|_| DocumentError::TooLarge)?;
                    output[written..written + count]
                        .copy_from_slice(&self.added[start..start + count]);
                }
            }
            written += count;
            logical = piece_end;
            if written == target {
                break;
            }
        }
        Ok(written)
    }

    pub fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        read_pieces_with_availability(
            self.source.as_ref(),
            &self.pieces,
            &self.added,
            self.len(),
            offset,
            length,
        )
    }

    pub fn replace(
        &mut self,
        offset: u64,
        remove_len: u64,
        data: &[u8],
    ) -> Result<(), DocumentError> {
        if offset > self.len() || remove_len > self.len() - offset {
            return Err(DocumentError::OutOfBounds);
        }
        if remove_len != data.len() as u64 && !self.source.capabilities().resizable {
            return Err(DocumentError::FixedLength);
        }
        let old_len = usize::try_from(remove_len).map_err(|_| DocumentError::TooLarge)?;
        let removed = self.read(offset, old_len)?;
        if removed == data {
            return Ok(());
        }
        self.commit_overwrite(offset, removed, data.to_vec())
    }

    pub fn overwrite(&mut self, offset: u64, data: &[u8]) -> Result<(), DocumentError> {
        self.replace(offset, data.len() as u64, data)
    }

    pub fn insert(&mut self, offset: u64, data: &[u8]) -> Result<(), DocumentError> {
        self.replace(offset, 0, data)
    }

    pub fn delete(&mut self, offset: u64, len: u64) -> Result<(), DocumentError> {
        self.replace(offset, len, &[])
    }

    pub(crate) fn commit_overwrite(
        &mut self,
        offset: u64,
        removed: Vec<u8>,
        inserted: Vec<u8>,
    ) -> Result<(), DocumentError> {
        if removed == inserted {
            return Ok(());
        }
        if self.history_cursor < self.history.len() {
            self.history.truncate(self.history_cursor);
            if self
                .clean_cursor
                .is_some_and(|clean| clean > self.history_cursor)
            {
                self.clean_cursor = None;
            }
        }
        self.apply_replace(offset, removed.len() as u64, &inserted)?;
        self.history.push(HistoryEntry {
            edits: vec![Edit {
                offset,
                removed,
                inserted,
            }],
        });
        self.history_cursor += 1;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub(crate) fn commit_batch_overwrites(
        &mut self,
        edits: Vec<(u64, Vec<u8>, Vec<u8>)>,
    ) -> Result<(), DocumentError> {
        let edits: Vec<Edit> = edits
            .into_iter()
            .filter(|(_, removed, inserted)| removed != inserted)
            .map(|(offset, removed, inserted)| Edit {
                offset,
                removed,
                inserted,
            })
            .collect();
        if edits.is_empty() {
            return Ok(());
        }

        let mut previous_end = 0_u64;
        let mut simulated_len = self.len;
        for edit in &edits {
            let removed_len = edit.removed.len() as u64;
            if edit.offset < previous_end
                || edit.offset > self.len
                || removed_len > self.len - edit.offset
            {
                return Err(DocumentError::OutOfBounds);
            }
            previous_end = edit.offset + removed_len;
        }
        for edit in edits.iter().rev() {
            simulated_len = simulated_len
                .checked_sub(edit.removed.len() as u64)
                .and_then(|len| len.checked_add(edit.inserted.len() as u64))
                .ok_or(DocumentError::TooLarge)?;
        }

        for edit in edits.iter().rev() {
            self.apply_replace(edit.offset, edit.removed.len() as u64, &edit.inserted)?;
        }
        debug_assert_eq!(self.len, simulated_len);

        if self.history_cursor < self.history.len() {
            self.history.truncate(self.history_cursor);
            if self
                .clean_cursor
                .is_some_and(|clean| clean > self.history_cursor)
            {
                self.clean_cursor = None;
            }
        }
        self.history.push(HistoryEntry { edits });
        self.history_cursor += 1;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub fn undo(&mut self) -> Result<bool, DocumentError> {
        if !self.can_undo() {
            return Ok(false);
        }
        let entry = self.history[self.history_cursor - 1].clone();
        for edit in &entry.edits {
            self.apply_replace(edit.offset, edit.inserted.len() as u64, &edit.removed)?;
        }
        self.history_cursor -= 1;
        self.revision = self.revision.wrapping_add(1);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, DocumentError> {
        if !self.can_redo() {
            return Ok(false);
        }
        let entry = self.history[self.history_cursor].clone();
        for edit in entry.edits.iter().rev() {
            self.apply_replace(edit.offset, edit.removed.len() as u64, &edit.inserted)?;
        }
        self.history_cursor += 1;
        self.revision = self.revision.wrapping_add(1);
        Ok(true)
    }

    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<(), DocumentError> {
        let path = path.as_ref();
        self.export_copy(path)?;
        self.path = Some(path.to_path_buf());
        self.clean_cursor = Some(self.history_cursor);
        Ok(())
    }

    pub fn export_copy(&self, path: impl AsRef<Path>) -> Result<(), DocumentError> {
        let path = path.as_ref();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("freeorbit.bin");
        let temporary = parent.join(format!(".{file_name}.freeorbit.tmp"));
        let backup = parent.join(format!(".{file_name}.freeorbit.bak"));
        let result = (|| {
            let mut output = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&temporary)?;
            self.write_to(&mut output)?;
            output.sync_all()?;
            if path.exists() {
                let _ = std::fs::remove_file(&backup);
                std::fs::rename(path, &backup)?;
                if let Err(error) = std::fs::rename(&temporary, path) {
                    let _ = std::fs::rename(&backup, path);
                    return Err(error.into());
                }
                std::fs::remove_file(&backup)?;
            } else {
                std::fs::rename(&temporary, path)?;
            }
            Ok::<(), DocumentError>(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    fn write_to(&self, output: &mut File) -> Result<(), DocumentError> {
        for piece in &self.pieces {
            match piece {
                Piece::Original { offset, len } => {
                    write_all_at(output, self.source.as_ref(), *offset, *len)?;
                }
                Piece::Added { offset, len } => {
                    let start = usize::try_from(*offset).map_err(|_| DocumentError::TooLarge)?;
                    let count = usize::try_from(*len).map_err(|_| DocumentError::TooLarge)?;
                    output.write_all(&self.added[start..start + count])?;
                }
            }
        }
        Ok(())
    }

    fn apply_replace(
        &mut self,
        offset: u64,
        remove_len: u64,
        data: &[u8],
    ) -> Result<(), DocumentError> {
        if offset > self.len() || remove_len > self.len() - offset {
            return Err(DocumentError::OutOfBounds);
        }
        let inserted_len = u64::try_from(data.len()).map_err(|_| DocumentError::TooLarge)?;
        let new_len = self
            .len
            .checked_sub(remove_len)
            .and_then(|len| len.checked_add(inserted_len))
            .ok_or(DocumentError::TooLarge)?;
        let start = offset;
        let end = offset + remove_len;
        let mut logical = 0_u64;
        let mut next = Vec::with_capacity(self.pieces.len() + 2);
        let mut inserted = false;
        for piece in &self.pieces {
            let piece_start = logical;
            let piece_end = logical + piece.len();
            if piece_end <= start {
                Self::push_piece(&mut next, piece.clone());
            } else if piece_start >= end {
                if !inserted {
                    Self::push_added(&mut next, Arc::make_mut(&mut self.added), data);
                    inserted = true;
                }
                Self::push_piece(&mut next, piece.clone());
            } else {
                if start > piece_start {
                    Self::push_piece(&mut next, piece.slice(0, start - piece_start));
                }
                if !inserted {
                    Self::push_added(&mut next, Arc::make_mut(&mut self.added), data);
                    inserted = true;
                }
                if end < piece_end {
                    Self::push_piece(&mut next, piece.slice(end - piece_start, piece_end - end));
                }
            }
            logical = piece_end;
        }
        if !inserted {
            Self::push_added(&mut next, Arc::make_mut(&mut self.added), data);
        }
        self.pieces = next;
        self.len = new_len;
        Ok(())
    }

    fn push_added(pieces: &mut Vec<Piece>, added: &mut Vec<u8>, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let offset = added.len() as u64;
        added.extend_from_slice(data);
        Self::push_piece(
            pieces,
            Piece::Added {
                offset,
                len: data.len() as u64,
            },
        );
    }

    fn push_piece(pieces: &mut Vec<Piece>, piece: Piece) {
        if piece.len() == 0 {
            return;
        }
        if let Some(previous) = pieces.last_mut() {
            match (previous, &piece) {
                (
                    Piece::Original {
                        offset: previous_offset,
                        len: previous_len,
                    },
                    Piece::Original { offset, len },
                ) if *previous_offset + *previous_len == *offset => {
                    *previous_len += *len;
                    return;
                }
                (
                    Piece::Added {
                        offset: previous_offset,
                        len: previous_len,
                    },
                    Piece::Added { offset, len },
                ) if *previous_offset + *previous_len == *offset => {
                    *previous_len += *len;
                    return;
                }
                _ => {}
            }
        }
        pieces.push(piece);
    }
}

pub trait ByteView: Send + Sync {
    fn len(&self) -> u64;
    fn revision(&self) -> u64;
    fn source_id(&self) -> SourceId;
    fn source_generation(&self) -> u64;

    /// A snapshot keeps its captured generation for result ownership, but can
    /// still report that its backing source has changed. Ordinary live views
    /// expose their current generation directly and use this default.
    fn source_is_current(&self) -> bool {
        true
    }
    /// Generic views have no commit-capable document owner unless they opt in.
    fn document_instance_id(&self) -> Option<u64> {
        None
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError>;

    /// Read source bytes alongside their availability. Dense views may use the
    /// default; sparse views should override it to distinguish holes from zero.
    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        if offset > self.len() {
            return Err(DocumentError::OutOfBounds);
        }
        let target = (self.len() - offset).min(length as u64) as usize;
        if target == 0 {
            return Ok((Vec::new(), Vec::new()));
        }
        let mut output = vec![0_u8; target];
        let actual = self.read_into(offset, &mut output)?;
        output.truncate(actual);
        Ok((output, vec![true; actual.min(target)]))
    }

    /// A bounded caller may inspect these offsets relative to this view.
    /// Generic views default to one dense readable region.
    fn regions(&self) -> Vec<SourceRegion> {
        dense_region(self.len())
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Return only bytes actually read. A partial read must not expose the
    /// zero-initialized remainder of the allocation as source data.
    fn read(&self, offset: u64, length: usize) -> Result<Vec<u8>, DocumentError> {
        if offset > self.len() {
            return Err(DocumentError::OutOfBounds);
        }
        let available = (self.len() - offset).min(length as u64) as usize;
        let mut output = vec![0_u8; available];
        let actual = self.read_into(offset, &mut output)?;
        output.truncate(actual);
        Ok(output)
    }
}

impl ByteView for Document {
    fn len(&self) -> u64 {
        Document::len(self)
    }

    fn revision(&self) -> u64 {
        Document::revision(self)
    }

    fn source_id(&self) -> SourceId {
        Document::source_id(self)
    }

    fn source_generation(&self) -> u64 {
        Document::source_generation(self)
    }

    fn document_instance_id(&self) -> Option<u64> {
        Some(self.instance_id)
    }

    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        Document::read_into(self, offset, output)
    }

    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        Document::read_with_availability(self, offset, length)
    }

    fn regions(&self) -> Vec<SourceRegion> {
        document_regions(self.len, self.source.as_ref())
    }
}

pub struct DocumentSnapshot {
    instance_id: u64,
    source: Arc<dyn ByteSource>,
    pieces: Vec<Piece>,
    len: u64,
    added: Arc<Vec<u8>>,
    revision: u64,
    source_id: SourceId,
    source_generation: u64,
}

impl ByteView for DocumentSnapshot {
    fn len(&self) -> u64 {
        self.len
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn source_id(&self) -> SourceId {
        self.source_id
    }

    fn source_generation(&self) -> u64 {
        self.source_generation
    }

    fn source_is_current(&self) -> bool {
        self.source.id() == self.source_id && self.source.generation() == self.source_generation
    }

    fn document_instance_id(&self) -> Option<u64> {
        Some(self.instance_id)
    }

    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        read_pieces(
            self.source.as_ref(),
            &self.pieces,
            &self.added,
            self.len,
            offset,
            output,
        )
    }

    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        read_pieces_with_availability(
            self.source.as_ref(),
            &self.pieces,
            &self.added,
            self.len,
            offset,
            length,
        )
    }

    fn regions(&self) -> Vec<SourceRegion> {
        document_regions(self.len, self.source.as_ref())
    }
}

fn document_regions(length: u64, source: &dyn ByteSource) -> Vec<SourceRegion> {
    if length == source.len() {
        source.regions()
    } else {
        // Resized piece tables no longer share the source's coordinate map.
        dense_region(length)
    }
}

fn dense_region(length: u64) -> Vec<SourceRegion> {
    if length == 0 {
        Vec::new()
    } else {
        vec![SourceRegion {
            start: 0,
            len: length,
            state: RegionState::Available,
            name: None,
        }]
    }
}

fn read_pieces(
    source: &dyn ByteSource,
    pieces: &[Piece],
    added: &[u8],
    len: u64,
    offset: u64,
    output: &mut [u8],
) -> Result<usize, DocumentError> {
    if offset > len {
        return Err(DocumentError::OutOfBounds);
    }
    let target = (len - offset).min(output.len() as u64) as usize;
    let mut logical = 0_u64;
    let mut written = 0_usize;
    for piece in pieces {
        let piece_end = logical + piece.len();
        if offset + written as u64 >= piece_end {
            logical = piece_end;
            continue;
        }
        let in_piece = (offset + written as u64).saturating_sub(logical);
        let count = ((piece.len() - in_piece) as usize).min(target - written);
        match piece {
            Piece::Original { offset: base, .. } => {
                let read =
                    source.read_at(base + in_piece, &mut output[written..written + count])?;
                if read != count {
                    return Err(DocumentError::OutOfBounds);
                }
            }
            Piece::Added { offset: base, .. } => {
                let start =
                    usize::try_from(base + in_piece).map_err(|_| DocumentError::TooLarge)?;
                output[written..written + count].copy_from_slice(&added[start..start + count]);
            }
        }
        written += count;
        logical = piece_end;
        if written == target {
            break;
        }
    }
    Ok(written)
}

fn read_pieces_with_availability(
    source: &dyn ByteSource,
    pieces: &[Piece],
    added: &[u8],
    len: u64,
    offset: u64,
    length: usize,
) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
    if offset > len {
        return Err(DocumentError::OutOfBounds);
    }
    let target = (len - offset).min(length as u64) as usize;
    let mut output = vec![0_u8; target];
    let mut available = vec![false; target];
    let mut logical = 0_u64;
    let mut written = 0_usize;
    for piece in pieces {
        let piece_end = logical + piece.len();
        if offset + written as u64 >= piece_end {
            logical = piece_end;
            continue;
        }
        let in_piece = (offset + written as u64).saturating_sub(logical);
        let count = ((piece.len() - in_piece) as usize).min(target - written);
        match piece {
            Piece::Original { offset: base, .. } => {
                let read = source.read_at_masked(
                    base + in_piece,
                    &mut output[written..written + count],
                    &mut available[written..written + count],
                )?;
                if read != count {
                    return Err(DocumentError::OutOfBounds);
                }
            }
            Piece::Added { offset: base, .. } => {
                let start =
                    usize::try_from(base + in_piece).map_err(|_| DocumentError::TooLarge)?;
                output[written..written + count].copy_from_slice(&added[start..start + count]);
                available[written..written + count].fill(true);
            }
        }
        written += count;
        logical = piece_end;
        if written == target {
            break;
        }
    }
    Ok((output, available))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemorySource;

    #[test]
    fn byte_view_read_returns_only_the_bytes_reported_by_read_into() {
        struct PartialView(SourceId);
        impl ByteView for PartialView {
            fn len(&self) -> u64 {
                8
            }
            fn revision(&self) -> u64 {
                0
            }
            fn source_id(&self) -> SourceId {
                self.0
            }
            fn source_generation(&self) -> u64 {
                0
            }
            fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
                if offset >= self.len() || output.is_empty() {
                    return Ok(0);
                }
                output[0] = 0xAB;
                Ok(1)
            }
        }
        let view = PartialView(SourceId::new());
        assert_eq!(view.read(0, 4).unwrap(), [0xAB]);
        assert!(view.read(8, 4).unwrap().is_empty());
        assert!(matches!(view.read(9, 1), Err(DocumentError::OutOfBounds)));
    }

    #[test]
    fn sequential_overwrites_coalesce_pieces() {
        let source = Arc::new(MemorySource::new(vec![0_u8; 4096]));
        let mut document = Document::new(source);

        for offset in 512..3584 {
            document.overwrite(offset, &[0xAA]).unwrap();
        }

        assert_eq!(document.len(), 4096);
        assert_eq!(document.pieces.len(), 3);
        assert!(
            document
                .read(512, 3072)
                .unwrap()
                .iter()
                .all(|byte| *byte == 0xAA)
        );
    }

    #[test]
    fn sequential_appends_coalesce_pieces() {
        let source = Arc::new(MemorySource::default());
        let mut document = Document::new(source);

        for value in 0..=255_u8 {
            document.insert(document.len(), &[value]).unwrap();
        }

        assert_eq!(document.len(), 256);
        assert_eq!(document.pieces.len(), 1);
        assert_eq!(
            document.read(0, 256).unwrap(),
            (0..=255_u8).collect::<Vec<_>>()
        );
    }

    #[test]
    fn reverse_insertions_do_not_merge_non_contiguous_added_data() {
        let source = Arc::new(MemorySource::default());
        let mut document = Document::new(source);

        document.insert(0, b"A").unwrap();
        document.insert(0, b"B").unwrap();
        document.insert(0, b"C").unwrap();

        assert_eq!(document.read(0, 3).unwrap(), b"CBA");
        assert_eq!(document.pieces.len(), 3);
    }
}
