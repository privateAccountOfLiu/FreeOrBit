//! Host-private extent evidence. Neither an offset nor a serialized page can
//! resume a parser: only a successfully indexed declaration can supply its end.
use super::*;
use crate::{LayoutArrayDeclaration, LayoutArrayError, LayoutArrayView};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub(crate) fn extent_key(
    declaration: &LayoutArrayDeclaration,
) -> Result<[u8; 32], serde_json::Error> {
    Ok(Sha256::digest(serde_json::to_vec(declaration)?).into())
}

#[derive(Clone, Default)]
pub struct TemplateExtents {
    binding: Option<AnalysisDocumentBinding>,
    verified: Arc<BTreeMap<[u8; 32], u64>>,
}

impl TemplateExtents {
    /// Retains only a small, source-bound proof, never a record tree or index.
    /// Returns false for an unfinished index, or an already recorded extent.
    pub fn record(&mut self, index: &LayoutArrayView) -> Result<bool, LayoutArrayError> {
        let Some((key, binding, byte_len)) = index.template_extent() else {
            return Ok(false);
        };
        if self.binding.is_some_and(|previous| previous != binding) {
            return Err(LayoutArrayError::Stale);
        }
        if self.verified.get(&key) == Some(&byte_len) {
            return Ok(false);
        }
        if self.verified.len() as u64 >= ParseLimits::default().max_nodes {
            return Err(LayoutArrayError::InvalidRequest(
                "too many verified template extents".into(),
            ));
        }
        self.binding = Some(binding);
        Arc::make_mut(&mut self.verified).insert(key, byte_len);
        Ok(true)
    }

    pub(super) fn byte_len(&self, declaration: &LayoutArrayDeclaration) -> Option<u64> {
        if self.binding != Some(declaration.binding) {
            return None;
        }
        self.verified.get(&extent_key(declaration).ok()?).copied()
    }
}

/// Replays bounded metadata parsing using host-verified ends. Record bodies
/// are not decoded again. The same cancellation, binding and output limits
/// apply as for the ordinary transport-neutral template parse request.
pub fn continue_document_template(
    view: &dyn ByteView,
    template: &CompiledTemplate,
    limits: ParseLimits,
    extents: &TemplateExtents,
    cancellation: Option<&AtomicBool>,
) -> Result<StructureAnalysis, TemplateError> {
    let control = ParseControl {
        binding: AnalysisDocumentBinding::capture(view),
        cancellation,
        debugger: None,
    };
    if extents
        .binding
        .is_some_and(|binding| binding != control.binding)
    {
        return Err(TemplateError::StaleDocument);
    }
    parse_controlled(view, template, limits, control, Some(extents))
}
