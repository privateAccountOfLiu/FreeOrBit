//! Desktop-only request ownership. No serialized checkpoint or mutex crosses APIs.
use freeorbit_core::{
    AnalysisDocumentBinding, CompiledTemplate, LayoutArrayDeclaration, LayoutArrayPosition,
    LayoutArrayView, PackedArrayDescriptor, PackedArrayPageRequest, ParseLimits, StructureAnalysis,
    StructureField, TemplateExtents,
};
use std::sync::{Arc, Mutex};

pub(crate) type LayoutIndex = Arc<Mutex<Option<LayoutArrayView>>>;

pub(crate) struct LayoutContinuation {
    pub template: Arc<CompiledTemplate>,
    pub limits: ParseLimits,
    pub extents: TemplateExtents,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageArray {
    Packed(PackedArrayDescriptor),
    Layout(LayoutArrayDeclaration),
    Record(freeorbit_core::TemplateArrayDeclaration),
}
impl PageArray {
    pub(crate) fn binding(&self) -> AnalysisDocumentBinding {
        match self {
            Self::Packed(a) => a.binding,
            Self::Layout(a) => a.binding,
            Self::Record(a) => a.descriptor.binding,
        }
    }
    pub(crate) fn count(&self) -> u64 {
        match self {
            Self::Packed(a) => a.count,
            Self::Layout(a) => a.definition.count,
            Self::Record(a) => a.descriptor.count,
        }
    }
}

pub(crate) enum PageRequest {
    Packed(PackedArrayPageRequest),
    Record {
        declaration: freeorbit_core::TemplateArrayDeclaration,
        start: u64,
        page_size: usize,
    },
    Layout {
        declaration: LayoutArrayDeclaration,
        index: LayoutIndex,
        continuation: Option<Box<LayoutContinuation>>,
        start: u64,
        page_size: usize,
    },
}
impl PageRequest {
    pub(super) fn binding(&self) -> AnalysisDocumentBinding {
        match self {
            Self::Packed(p) => p.binding,
            Self::Layout { declaration, .. } => declaration.binding,
            Self::Record { declaration, .. } => declaration.descriptor.binding,
        }
    }
    pub(super) fn position(&self) -> (u64, usize) {
        match self {
            Self::Packed(p) => (p.start, p.page_size),
            Self::Layout {
                start, page_size, ..
            } => (*start, *page_size),
            Self::Record {
                start, page_size, ..
            } => (*start, *page_size),
        }
    }
}

pub(crate) struct LoadedPage {
    pub array: PageArray,
    pub start: u64,
    pub len: usize,
    pub next: Option<u64>,
    pub fields: Vec<StructureField>,
    pub diagnostics: Vec<freeorbit_core::Diagnostic>,
    /// None for a complete/partial page; Some means no page items yet.
    pub seeking: Option<LayoutArrayPosition>,
    pub indexed_byte_len: Option<u64>,
    pub continuation: Option<(StructureAnalysis, TemplateExtents)>,
    pub children: PageChildren,
}

#[derive(Default)]
pub(crate) struct PageChildren {
    pub packed: std::collections::BTreeMap<String, PackedArrayDescriptor>,
    pub layouts: std::collections::BTreeMap<String, LayoutArrayDeclaration>,
    pub records: std::collections::BTreeMap<String, freeorbit_core::TemplateArrayDeclaration>,
}
