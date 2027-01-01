use serde::{Deserialize, Serialize};

use crate::ByteView;

/// A process-local analysis fingerprint, never an authorization token. Hosts
/// retain trusted executions for commit rather than accepting serialized state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisDocumentBinding {
    pub revision: u64,
    pub source_id: u64,
    pub source_generation: u64,
    pub document_instance_id: Option<u64>,
    pub length: u64,
}

impl AnalysisDocumentBinding {
    pub fn capture(view: &(impl ByteView + ?Sized)) -> Self {
        Self {
            revision: view.revision(),
            source_id: view.source_id().get(),
            source_generation: view.source_generation(),
            document_instance_id: view.document_instance_id(),
            length: view.len(),
        }
    }

    pub fn is_current(self, view: &(impl ByteView + ?Sized)) -> bool {
        view.source_is_current() && self == Self::capture(view)
    }

    pub(crate) fn matches(self, view: &(impl ByteView + ?Sized)) -> bool {
        self.is_current(view)
    }
}
