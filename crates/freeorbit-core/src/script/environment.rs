use crate::{ByteView, SessionMetadata, SourceRegion};

use super::{ScriptDocumentBinding, ScriptError};

/// Granted by the host, never by a script request. Edits remain planned until
/// the host separately commits the returned execution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScriptPermissions {
    pub read_bytes: bool,
    pub inspect_session: bool,
    pub inspect_regions: bool,
    pub edit_overlay: bool,
}

impl ScriptPermissions {
    /// Safe default for structured analysis clients: inspect the selected
    /// snapshot and metadata, but never plan overlay changes.
    pub const READ_ONLY: Self = Self {
        read_bytes: true,
        inspect_session: true,
        inspect_regions: true,
        edit_overlay: false,
    };

    pub const DESKTOP: Self = Self {
        read_bytes: true,
        inspect_session: true,
        inspect_regions: true,
        edit_overlay: true,
    };
}

pub(super) const MAX_SCRIPT_REGIONS: usize = 4_096;
pub(super) const MAX_SCRIPT_LABEL_CHARS: usize = 256;

/// Host-owned, snapshot-bound context for desktop and future MCP adapters.
/// It contains display metadata and relative region offsets, never handles.
#[derive(Debug, Clone)]
pub struct ScriptEnvironment {
    pub(super) session: SessionMetadata,
    pub(super) regions: Vec<SourceRegion>,
    pub(super) regions_truncated: bool,
    pub(super) permissions: ScriptPermissions,
    binding: ScriptDocumentBinding,
}

impl ScriptEnvironment {
    pub fn capture(
        view: &impl ByteView,
        mut session: SessionMetadata,
        permissions: ScriptPermissions,
    ) -> Self {
        session.source_generation = view.source_generation();
        session.display_name = session
            .display_name
            .chars()
            .take(MAX_SCRIPT_LABEL_CHARS)
            .collect();
        let mut regions = if permissions.inspect_regions {
            view.regions()
        } else {
            Vec::new()
        };
        regions.retain(|region| region.len > 0 && region.start < view.len());
        for region in &mut regions {
            region.len = region.len.min(view.len() - region.start);
            if let Some(name) = &mut region.name {
                *name = name.chars().take(MAX_SCRIPT_LABEL_CHARS).collect();
            }
        }
        regions.sort_by_key(|region| region.start);
        let regions_truncated = regions.len() > MAX_SCRIPT_REGIONS;
        regions.truncate(MAX_SCRIPT_REGIONS);
        Self {
            session,
            regions,
            regions_truncated,
            permissions,
            binding: ScriptDocumentBinding::capture(view),
        }
    }

    pub(super) fn validate(&self, view: &impl ByteView) -> Result<(), ScriptError> {
        if !self.binding.matches(view) {
            return Err(ScriptError::StaleDocument);
        }
        Ok(())
    }
}
