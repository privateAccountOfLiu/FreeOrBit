use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use thiserror::Error;

static NEXT_SOURCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceId(u64);

impl SourceId {
    fn next() -> Self {
        Self(NEXT_SOURCE_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    pub fn new() -> Self {
        Self::next()
    }
}

impl Default for SourceId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionState {
    Available,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRegion {
    pub start: u64,
    pub len: u64,
    pub state: RegionState,
    pub name: Option<String>,
}

#[derive(Debug)]
pub struct SnapshotSource {
    id: SourceId,
    data: std::sync::Arc<Vec<u8>>,
}

impl SnapshotSource {
    pub fn new(data: Vec<u8>) -> Self {
        Self::from_shared(std::sync::Arc::new(data))
    }

    pub fn from_shared(data: std::sync::Arc<Vec<u8>>) -> Self {
        Self {
            id: SourceId::new(),
            data,
        }
    }
}

#[cfg(not(any(windows, unix)))]
use std::io::{Read, Seek, SeekFrom};
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCapabilities {
    pub writable: bool,
    pub resizable: bool,
    pub refreshable: bool,
}

impl SourceCapabilities {
    pub const READ_ONLY: Self = Self {
        writable: false,
        resizable: false,
        refreshable: false,
    };
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("byte range is outside the source")]
    OutOfBounds,
    #[error("source is read-only")]
    ReadOnly,
    #[error("source bytes are unreadable at this address")]
    Unreadable,
    #[error("external source error: {0}")]
    External(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub trait ByteSource: Send + Sync {
    fn id(&self) -> SourceId;
    fn len(&self) -> u64;
    fn generation(&self) -> u64 {
        0
    }
    fn capabilities(&self) -> SourceCapabilities;
    /// Reads from an absolute source offset without changing shared cursor state.
    ///
    /// Implementations return a short read when the requested buffer crosses EOF,
    /// return zero at EOF, and return `OutOfBounds` only when `offset > len()`.
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError>;

    /// Reads bytes while reporting which positions are currently available.
    ///
    /// Dense sources use the regular read contract and mark every returned byte
    /// available. Sparse sources can override this to preserve address-space
    /// layout without inventing values for unreadable regions.
    fn read_at_masked(
        &self,
        offset: u64,
        output: &mut [u8],
        available: &mut [bool],
    ) -> Result<usize, SourceError> {
        if output.len() != available.len() {
            return Err(SourceError::OutOfBounds);
        }
        let read = self.read_at(offset, output)?;
        available[..read].fill(true);
        available[read..].fill(false);
        Ok(read)
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn regions(&self) -> Vec<SourceRegion> {
        let len = self.len();
        if len == 0 {
            Vec::new()
        } else {
            vec![SourceRegion {
                start: 0,
                len,
                state: RegionState::Available,
                name: None,
            }]
        }
    }
}

impl ByteSource for SnapshotSource {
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

#[derive(Debug)]
pub struct MemorySource {
    id: SourceId,
    data: RwLock<Vec<u8>>,
}

impl MemorySource {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            id: SourceId::next(),
            data: RwLock::new(data),
        }
    }
}

impl Default for MemorySource {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl ByteSource for MemorySource {
    fn id(&self) -> SourceId {
        self.id
    }

    fn len(&self) -> u64 {
        self.data.read().len() as u64
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            writable: true,
            resizable: true,
            refreshable: false,
        }
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        let data = self.data.read();
        let start = usize::try_from(offset).map_err(|_| SourceError::OutOfBounds)?;
        if start > data.len() {
            return Err(SourceError::OutOfBounds);
        }
        let count = output.len().min(data.len() - start);
        output[..count].copy_from_slice(&data[start..start + count]);
        Ok(count)
    }
}

#[derive(Debug)]
pub struct FileSource {
    id: SourceId,
    path: PathBuf,
    #[cfg(any(windows, unix))]
    file: File,
    #[cfg(not(any(windows, unix)))]
    file: RwLock<File>,
    len: u64,
    writable: bool,
}

impl FileSource {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SourceError> {
        let path = path.as_ref().to_path_buf();
        let (file, writable) = match File::options().read(true).write(true).open(&path) {
            Ok(file) => (file, true),
            Err(_) => (File::open(&path)?, false),
        };
        let len = file.metadata()?.len();
        Ok(Self {
            id: SourceId::next(),
            path,
            #[cfg(any(windows, unix))]
            file,
            #[cfg(not(any(windows, unix)))]
            file: RwLock::new(file),
            len,
            writable,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ByteSource for FileSource {
    fn id(&self) -> SourceId {
        self.id
    }

    fn len(&self) -> u64 {
        self.len
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            writable: self.writable,
            resizable: self.writable,
            refreshable: true,
        }
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        if offset > self.len {
            return Err(SourceError::OutOfBounds);
        }
        #[cfg(windows)]
        {
            Ok(self.file.seek_read(output, offset)?)
        }
        #[cfg(unix)]
        {
            return Ok(self.file.read_at(output, offset)?);
        }
        #[cfg(not(any(windows, unix)))]
        {
            let mut file = self.file.write();
            file.seek(SeekFrom::Start(offset))?;
            Ok(file.read(output)?)
        }
    }
}

pub(crate) fn write_all_at(
    output: &mut File,
    source: &dyn ByteSource,
    mut offset: u64,
    mut remaining: u64,
) -> Result<(), SourceError> {
    let mut buffer = vec![0_u8; 1024 * 1024];
    while remaining > 0 {
        let requested = remaining.min(buffer.len() as u64) as usize;
        let count = source.read_at(offset, &mut buffer[..requested])?;
        if count == 0 {
            return Err(SourceError::OutOfBounds);
        }
        output.write_all(&buffer[..count])?;
        offset += count as u64;
        remaining -= count as u64;
    }
    Ok(())
}
