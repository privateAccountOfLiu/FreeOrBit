use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use freeorbit_windows::{DeviceGeometry, ReadOnlyDevice};
use parking_lot::RwLock;

use crate::{ByteSource, RegionState, SourceCapabilities, SourceError, SourceId, SourceRegion};

#[derive(Debug)]
pub struct RawDeviceSource {
    id: SourceId,
    device: Arc<ReadOnlyDevice>,
    base: u64,
    len: u64,
    page_size: u64,
    generation: AtomicU64,
    cache: RwLock<HashMap<u64, Arc<Vec<u8>>>>,
}

impl RawDeviceSource {
    pub fn open(path: &str, base: u64, len: u64) -> Result<Self, String> {
        if len == 0 {
            return Err("device slice length must be greater than zero".to_owned());
        }
        let device = Arc::new(ReadOnlyDevice::open(path).map_err(|error| error.to_string())?);
        device
            .validate_slice(base, len)
            .map_err(|error| error.to_string())?;
        let sector_size = u64::from(device.geometry().bytes_per_sector.max(1));
        let page_size = 4096_u64.max(sector_size).div_ceil(sector_size) * sector_size;
        Ok(Self {
            id: SourceId::new(),
            device,
            base,
            len,
            page_size,
            generation: AtomicU64::new(0),
            cache: RwLock::new(HashMap::new()),
        })
    }

    pub fn path(&self) -> &str {
        self.device.path()
    }

    pub const fn base_offset(&self) -> u64 {
        self.base
    }

    pub fn geometry(&self) -> DeviceGeometry {
        self.device.geometry()
    }

    pub fn refresh(&self) {
        self.cache.write().clear();
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    pub fn capture_range(&self, offset: u64, length: u64) -> Result<Vec<u8>, SourceError> {
        if length > self.len.saturating_sub(offset) {
            return Err(SourceError::OutOfBounds);
        }
        let length = usize::try_from(length).map_err(|_| SourceError::OutOfBounds)?;
        let mut output = vec![0_u8; length];
        let mut captured = 0_usize;
        while captured < length {
            let count = (length - captured).min(64 * 1024);
            let read = self.read_at(
                offset + captured as u64,
                &mut output[captured..captured + count],
            )?;
            if read != count {
                return Err(SourceError::Unreadable);
            }
            captured += count;
        }
        Ok(output)
    }

    fn page(&self, page_offset: u64) -> Result<Arc<Vec<u8>>, SourceError> {
        if let Some(page) = self.cache.read().get(&page_offset).cloned() {
            return Ok(page);
        }
        let count = self.page_size.min(self.len - page_offset) as usize;
        let mut bytes = vec![0_u8; count];
        let read = self
            .device
            .read_at(self.base + page_offset, &mut bytes)
            .map_err(|error| SourceError::External(error.to_string()))?;
        bytes.truncate(read);
        if bytes.is_empty() {
            return Err(SourceError::Unreadable);
        }
        let page = Arc::new(bytes);
        let mut cache = self.cache.write();
        if cache.len() >= 1024 {
            cache.clear();
        }
        cache.insert(page_offset, page.clone());
        Ok(page)
    }
}

impl ByteSource for RawDeviceSource {
    fn id(&self) -> SourceId {
        self.id
    }

    fn len(&self) -> u64 {
        self.len
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            writable: false,
            resizable: false,
            refreshable: true,
        }
    }

    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        if offset > self.len {
            return Err(SourceError::OutOfBounds);
        }
        let target = output.len().min((self.len - offset) as usize);
        if target == 0 {
            return Ok(0);
        }
        let mut written = 0_usize;
        while written < target {
            let current = offset + written as u64;
            let page_offset = current / self.page_size * self.page_size;
            let page = self.page(page_offset)?;
            let in_page = (current - page_offset) as usize;
            let count = (target - written).min(page.len().saturating_sub(in_page));
            if count == 0 {
                break;
            }
            output[written..written + count].copy_from_slice(&page[in_page..in_page + count]);
            written += count;
        }
        Ok(written)
    }

    fn regions(&self) -> Vec<SourceRegion> {
        vec![SourceRegion {
            start: 0,
            len: self.len,
            state: RegionState::Available,
            name: Some(format!("{} @ 0x{:X}", self.path(), self.base)),
        }]
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn regular_file_exercises_read_only_device_slice_contract() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("device-image.bin");
        std::fs::write(&path, (0_u8..=127).collect::<Vec<_>>()).unwrap();
        let source = RawDeviceSource::open(path.to_str().unwrap(), 16, 32).unwrap();
        assert_eq!(source.geometry().length, 128);
        assert_eq!(source.geometry().bytes_per_sector, 1);
        let mut bytes = [0_u8; 8];
        assert_eq!(source.read_at(4, &mut bytes).unwrap(), 8);
        assert_eq!(bytes, [20, 21, 22, 23, 24, 25, 26, 27]);
        assert!(!source.capabilities().writable);
        assert!(!source.capabilities().resizable);
        source.refresh();
        assert_eq!(source.generation(), 1);
    }
}
