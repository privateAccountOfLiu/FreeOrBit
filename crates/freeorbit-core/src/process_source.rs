use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use freeorbit_windows::{MemoryRegion, ModuleInfo, ReadOnlyProcess};
use parking_lot::RwLock;

use crate::{ByteSource, RegionState, SourceCapabilities, SourceError, SourceId, SourceRegion};

const PAGE_SIZE: u64 = 4096;
const MAX_CACHE_PAGES: usize = 1024;

pub struct ProcessMemorySource {
    id: SourceId,
    process: Arc<ReadOnlyProcess>,
    base: u64,
    len: u64,
    all_regions: RwLock<Vec<MemoryRegion>>,
    readable_regions: RwLock<Vec<MemoryRegion>>,
    generation: AtomicU64,
    cache: RwLock<HashMap<u64, Arc<Vec<u8>>>>,
}

impl std::fmt::Debug for ProcessMemorySource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProcessMemorySource")
            .field("pid", &self.process.pid())
            .field("base", &self.base)
            .field("len", &self.len)
            .field("generation", &self.generation.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl ProcessMemorySource {
    pub fn open(pid: u32, base: Option<u64>) -> Result<Self, String> {
        let process = Arc::new(ReadOnlyProcess::open(pid).map_err(|error| error.to_string())?);
        let regions = process.regions().map_err(|error| error.to_string())?;
        let readable: Vec<_> = regions
            .iter()
            .filter(|region| region.readable())
            .cloned()
            .collect();
        let first = readable
            .first()
            .ok_or_else(|| "process has no readable committed memory".to_owned())?;
        let base = base.unwrap_or(first.start);
        let end = readable
            .iter()
            .map(MemoryRegion::end)
            .max()
            .ok_or_else(|| "process has no readable committed memory".to_owned())?;
        if base >= end {
            return Err("start address is outside readable process memory".to_owned());
        }
        Ok(Self {
            id: SourceId::new(),
            process,
            base,
            len: end - base,
            all_regions: RwLock::new(regions),
            readable_regions: RwLock::new(readable),
            generation: AtomicU64::new(0),
            cache: RwLock::new(HashMap::new()),
        })
    }

    pub fn pid(&self) -> u32 {
        self.process.pid()
    }

    pub fn base_address(&self) -> u64 {
        self.base
    }

    pub fn memory_regions(&self) -> Vec<MemoryRegion> {
        self.all_regions.read().clone()
    }

    pub fn modules(&self) -> Result<Vec<ModuleInfo>, String> {
        self.process.modules().map_err(|error| error.to_string())
    }

    pub fn refresh(&self) -> Result<(), String> {
        let regions = self.process.regions().map_err(|error| error.to_string())?;
        let readable = regions
            .iter()
            .filter(|region| region.readable())
            .cloned()
            .collect();
        *self.all_regions.write() = regions;
        *self.readable_regions.write() = readable;
        self.cache.write().clear();
        self.generation.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn capture_region(
        &self,
        start: u64,
        length: u64,
        cancellation: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Vec<u8>, SourceError> {
        let offset = start
            .checked_sub(self.base)
            .ok_or(SourceError::OutOfBounds)?;
        if length > self.len.saturating_sub(offset) {
            return Err(SourceError::OutOfBounds);
        }
        let length = usize::try_from(length).map_err(|_| SourceError::OutOfBounds)?;
        let mut output = vec![0_u8; length];
        let mut captured = 0_usize;
        while captured < length {
            if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(SourceError::External("capture cancelled".to_owned()));
            }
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

    fn readable_count(&self, address: u64, requested: usize) -> usize {
        let regions = self.readable_regions.read();
        let Some(region) = regions
            .iter()
            .find(|region| region.start <= address && address < region.end())
        else {
            return 0;
        };
        requested.min((region.end() - address) as usize)
    }

    fn page(&self, page_address: u64) -> Result<Arc<Vec<u8>>, SourceError> {
        if let Some(page) = self.cache.read().get(&page_address).cloned() {
            return Ok(page);
        }
        let count = self.readable_count(page_address, PAGE_SIZE as usize);
        if count == 0 {
            return Err(SourceError::Unreadable);
        }
        let mut bytes = vec![0_u8; count];
        let result = self
            .process
            .read_at(page_address, &mut bytes)
            .map_err(|error| SourceError::External(error.to_string()))?;
        bytes.truncate(result.bytes_read);
        if bytes.is_empty() {
            return Err(SourceError::Unreadable);
        }
        let page = Arc::new(bytes);
        let mut cache = self.cache.write();
        if cache.len() >= MAX_CACHE_PAGES {
            cache.clear();
        }
        cache.insert(page_address, Arc::clone(&page));
        Ok(page)
    }
}

impl ByteSource for ProcessMemorySource {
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
        if output.is_empty() || offset == self.len {
            return Ok(0);
        }
        let address = self
            .base
            .checked_add(offset)
            .ok_or(SourceError::OutOfBounds)?;
        let target = output.len().min((self.len - offset) as usize);
        let readable = self.readable_count(address, target);
        if readable == 0 {
            return Err(SourceError::Unreadable);
        }
        let mut written = 0_usize;
        while written < readable {
            let current = address + written as u64;
            let page_address = current / PAGE_SIZE * PAGE_SIZE;
            let page = self.page(page_address)?;
            let in_page = (current - page_address) as usize;
            if in_page >= page.len() {
                break;
            }
            let count = (readable - written).min(page.len() - in_page);
            output[written..written + count].copy_from_slice(&page[in_page..in_page + count]);
            written += count;
        }
        Ok(written)
    }

    fn read_at_masked(
        &self,
        offset: u64,
        output: &mut [u8],
        available: &mut [bool],
    ) -> Result<usize, SourceError> {
        if output.len() != available.len() || offset > self.len {
            return Err(SourceError::OutOfBounds);
        }
        let target = output.len().min((self.len - offset) as usize);
        output[..target].fill(0);
        available[..target].fill(false);
        let address = self
            .base
            .checked_add(offset)
            .ok_or(SourceError::OutOfBounds)?;
        let end = address.saturating_add(target as u64);
        let regions = self.readable_regions.read().clone();
        for region in regions {
            let start = address.max(region.start);
            let region_end = end.min(region.end());
            if start >= region_end {
                continue;
            }
            let mut current = start;
            while current < region_end {
                let page_address = current / PAGE_SIZE * PAGE_SIZE;
                let page_end = (page_address + PAGE_SIZE).min(region_end);
                let count = (page_end - current) as usize;
                let output_start = (current - address) as usize;
                if let Ok(page) = self.page(page_address) {
                    let in_page = (current - page_address) as usize;
                    let readable = count.min(page.len().saturating_sub(in_page));
                    if readable > 0 {
                        output[output_start..output_start + readable]
                            .copy_from_slice(&page[in_page..in_page + readable]);
                        available[output_start..output_start + readable].fill(true);
                    }
                }
                current = page_end;
            }
        }
        Ok(target)
    }

    fn regions(&self) -> Vec<SourceRegion> {
        self.all_regions
            .read()
            .iter()
            .filter_map(|region| {
                let start = region.start.max(self.base);
                let end = region.end().min(self.base.saturating_add(self.len));
                (start < end).then(|| SourceRegion {
                    start: start.saturating_sub(self.base),
                    len: end.saturating_sub(start),
                    state: if region.readable() {
                        RegionState::Available
                    } else {
                        RegionState::Unreadable
                    },
                    name: Some(format!("VA 0x{start:016X}")),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_process_using_virtual_address_relative_source() {
        let value = 0x1122_3344_5566_7788_u64;
        let address = (&value as *const u64) as usize as u64;
        let source = ProcessMemorySource::open(std::process::id(), Some(address)).unwrap();
        let mut bytes = [0_u8; 8];
        assert_eq!(source.read_at(0, &mut bytes).unwrap(), 8);
        assert_eq!(bytes, value.to_ne_bytes());
        assert_eq!(
            source.capture_region(address, 8, None).unwrap(),
            value.to_ne_bytes()
        );
        assert!(!source.regions().is_empty());
        source.refresh().unwrap();
        assert_eq!(source.generation(), 1);
    }
}
