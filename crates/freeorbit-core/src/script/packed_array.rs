//! On-demand fixed-layout arrays. A view owns compiled metadata, not source bytes
//! or native handles. Its fingerprint rejects stale pages, never grants IO rights.
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;
mod fields;
pub use fields::{PackedArrayFieldPage, read_packed_array_field_page};

use super::{ScriptValue, type_codec};
use crate::{
    AnalysisDocumentBinding, ByteView, DocumentError, NamedTypeDefinition, NamedTypeError,
    NamedTypeRegistry,
};

pub const MAX_PACKED_ARRAY_PAGE_ITEMS: usize = 128;
pub const MAX_PACKED_ARRAY_PAGE_NODES: u64 = 256;
pub const MAX_PACKED_ARRAY_PAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedArrayLayout {
    #[serde(default)]
    pub types: BTreeMap<String, NamedTypeDefinition>,
    pub element: String,
    pub offset: u64,
    /// Count is independent of owned-value/static-type array limits. Only the
    /// requested page is materialized, and all full-range arithmetic is checked.
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedArrayPageRequest {
    pub binding: AnalysisDocumentBinding,
    pub layout: PackedArrayLayout,
    pub start: u64,
    pub page_size: usize,
}

impl PackedArrayPageRequest {
    pub fn validate(&self) -> Result<(), PackedArrayError> {
        let array = PackedArrayView::prepare(self.binding, &self.layout)?;
        array.page_extent(self.start, self.page_size)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedArrayDescriptor {
    pub binding: AnalysisDocumentBinding,
    pub element: String,
    pub offset: u64,
    pub count: u64,
    pub stride: u64,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedArrayPage {
    pub array: PackedArrayDescriptor,
    pub start: u64,
    /// Each value's index is start + its position. Its byte offset is
    /// array.offset + index * array.stride, and its byte size is array.stride.
    pub values: Vec<ScriptValue>,
    pub next_start: Option<u64>,
    pub bytes_read: u64,
}

#[derive(Debug, Error)]
pub enum PackedArrayError {
    #[error("invalid packed array request: {0}")]
    InvalidRequest(String),
    #[error(transparent)]
    Type(#[from] NamedTypeError),
    #[error("invalid packed array value: {0}")]
    Value(String),
    #[error("packed array source changed; open a new view")]
    Stale,
    #[error("packed array read was cancelled")]
    Cancelled,
    #[error("packed array requires the host's read capability")]
    ReadDenied,
    #[error("incomplete packed array read at {offset:#x}: expected {expected}, received {actual}")]
    IncompleteRead {
        offset: u64,
        expected: usize,
        actual: usize,
    },
    #[error("packed array page contains unavailable bytes at {offset:#x}")]
    Unavailable { offset: u64 },
    #[error(transparent)]
    Document(#[from] DocumentError),
}

/// Host-owned compiled view for repeated pages. Not deserializable or commit
/// capable. Callers supply an already-authorized ByteView for every read.
#[derive(Debug)]
pub struct PackedArrayView {
    descriptor: PackedArrayDescriptor,
    types: NamedTypeRegistry,
}

impl PackedArrayView {
    /// Compiles bounded metadata and checks the entire range without reading or
    /// allocating array elements, including for very large logical sources.
    pub fn open(
        view: &impl ByteView,
        layout: &PackedArrayLayout,
    ) -> Result<Self, PackedArrayError> {
        let binding = AnalysisDocumentBinding::capture(view);
        if !binding.is_current(view) {
            return Err(PackedArrayError::Stale);
        }
        Self::prepare(binding, layout)
    }

    fn prepare(
        binding: AnalysisDocumentBinding,
        layout: &PackedArrayLayout,
    ) -> Result<Self, PackedArrayError> {
        if layout.element.len() > 2304 {
            return invalid("element reference exceeds 2304 bytes");
        }
        let types = NamedTypeRegistry::compile(&layout.types)?;
        let stride = types.byte_size(&layout.element)?;
        let byte_len = stride
            .checked_mul(layout.count)
            .ok_or_else(|| PackedArrayError::InvalidRequest("array extent overflow".into()))?;
        if layout
            .offset
            .checked_add(byte_len)
            .is_none_or(|end| end > binding.length)
        {
            return invalid("array range is outside the bound view");
        }
        Ok(Self {
            descriptor: PackedArrayDescriptor {
                binding,
                element: layout.element.clone(),
                offset: layout.offset,
                count: layout.count,
                stride,
                byte_len,
            },
            types,
        })
    }

    pub fn descriptor(&self) -> &PackedArrayDescriptor {
        &self.descriptor
    }

    fn page_extent(&self, start: u64, page_size: usize) -> Result<usize, PackedArrayError> {
        if page_size == 0 || page_size > MAX_PACKED_ARRAY_PAGE_ITEMS {
            return invalid("page_size must be in 1..=128");
        }
        if start > self.descriptor.count {
            return invalid("page start exceeds the array count");
        }
        let count = (self.descriptor.count - start).min(page_size as u64) as usize;
        let nodes = self.types.expanded_nodes(&self.descriptor.element)?;
        if nodes
            .checked_mul(count as u64)
            .and_then(|n| n.checked_add(1))
            .is_none_or(|n| n > MAX_PACKED_ARRAY_PAGE_NODES)
        {
            return invalid("page exceeds 256 value nodes; request fewer items");
        }
        let bytes = self.descriptor.stride.checked_mul(count as u64);
        if bytes.is_none_or(|bytes| bytes > MAX_PACKED_ARRAY_PAGE_BYTES as u64) {
            return invalid("page exceeds 64 KiB of source bytes; request fewer items");
        }
        Ok(count)
    }

    pub fn read_page(
        &self,
        view: &impl ByteView,
        start: u64,
        page_size: usize,
        cancellation: Option<&AtomicBool>,
    ) -> Result<PackedArrayPage, PackedArrayError> {
        self.check(view, cancellation)?;
        let count = self.page_extent(start, page_size)?;
        let offset = self.descriptor.offset + start * self.descriptor.stride;
        let size = count * self.descriptor.stride as usize;
        let bytes = if size == 0 {
            Vec::new()
        } else {
            let (bytes, available) = view.read_with_availability(offset, size)?;
            self.check(view, cancellation)?;
            if bytes.len() != size || available.len() != size {
                return Err(PackedArrayError::IncompleteRead {
                    offset,
                    expected: size,
                    actual: bytes.len().min(available.len()),
                });
            }
            if let Some(index) = available.iter().position(|available| !available) {
                return Err(PackedArrayError::Unavailable {
                    offset: offset + index as u64,
                });
            }
            bytes
        };
        let ScriptValue::Array { values } =
            type_codec::decode_array(&self.types, &self.descriptor.element, count, &bytes)
                .map_err(PackedArrayError::Value)?
        else {
            unreachable!("array decoder returns an array")
        };
        self.check(view, cancellation)?;
        let end = start + count as u64;
        Ok(PackedArrayPage {
            array: self.descriptor.clone(),
            start,
            values,
            next_start: (end < self.descriptor.count).then_some(end),
            bytes_read: size as u64,
        })
    }

    fn check(
        &self,
        view: &impl ByteView,
        cancellation: Option<&AtomicBool>,
    ) -> Result<(), PackedArrayError> {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(PackedArrayError::Cancelled);
        }
        if !self.descriptor.binding.is_current(view) {
            return Err(PackedArrayError::Stale);
        }
        Ok(())
    }
}

/// Stateless, fingerprint-bound counterpart for structured clients. It compiles
/// the same metadata as a host-owned view, without accepting native source IDs
/// as authority to select a source or mutate it.
pub fn read_packed_array_page(
    view: &impl ByteView,
    request: &PackedArrayPageRequest,
    cancellation: Option<&AtomicBool>,
) -> Result<PackedArrayPage, PackedArrayError> {
    if !request.binding.is_current(view) {
        return Err(PackedArrayError::Stale);
    }
    let array = PackedArrayView::prepare(request.binding, &request.layout)?;
    array.read_page(view, request.start, request.page_size, cancellation)
}

fn invalid<T>(message: &str) -> Result<T, PackedArrayError> {
    Err(PackedArrayError::InvalidRequest(message.into()))
}
