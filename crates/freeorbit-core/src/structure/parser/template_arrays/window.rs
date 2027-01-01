//! Availability-aware read fence; source and document identities remain exact.
use super::*;
pub(super) struct Window<'a> {
    pub view: &'a dyn ByteView,
    pub start: u64,
    pub end: u64,
}
impl ByteView for Window<'_> {
    fn len(&self) -> u64 {
        self.view.len()
    }
    fn revision(&self) -> u64 {
        self.view.revision()
    }
    fn source_id(&self) -> crate::SourceId {
        self.view.source_id()
    }
    fn source_generation(&self) -> u64 {
        self.view.source_generation()
    }
    fn source_is_current(&self) -> bool {
        self.view.source_is_current()
    }
    fn document_instance_id(&self) -> Option<u64> {
        self.view.document_instance_id()
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, crate::DocumentError> {
        if offset < self.start
            || offset
                .checked_add(output.len() as u64)
                .is_none_or(|end| end > self.end)
        {
            return Err(crate::DocumentError::OutOfBounds);
        }
        let (bytes, available) = self.view.read_with_availability(offset, output.len())?;
        if bytes.len() > output.len()
            || available.len() != bytes.len()
            || available.iter().any(|flag| !*flag)
        {
            return Err(crate::DocumentError::OutOfBounds);
        }
        output[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}
