use crate::document_tab::DocumentTab;
use crate::ui::i18n::Language;
use std::path::Path;

/// Shared between the workspace header and analysis view. Save As can
/// change the extension without changing the revision.
#[derive(Default)]
pub(in crate::app) struct SourceKindCache {
    entry: Option<SourceKindEntry>,
}

struct SourceKindEntry {
    owner: freeorbit_core::JobOwner,
    instance: u64,
    path: Option<std::path::PathBuf>,
    kind: Option<StringSourceKind>,
}

impl SourceKindCache {
    pub(in crate::app) fn get(&mut self, tab: &DocumentTab) -> Option<StringSourceKind> {
        let owner = tab.job_owner();
        let id = tab.document.instance_id();
        let path = tab.document.path();
        if let Some(entry) = &self.entry
            && entry.owner == owner
            && entry.instance == id
            && entry.path.as_deref() == path
        {
            return entry.kind;
        }
        let kind = string_source_kind(tab);
        self.entry = Some(SourceKindEntry {
            owner,
            instance: id,
            path: path.map(Path::to_path_buf),
            kind,
        });
        kind
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum StringSourceKind {
    Pe,
    Elf,
    MachO,
    Memory,
}

impl StringSourceKind {
    pub(in crate::app) const fn label(self, language: Language) -> &'static str {
        match (self, language) {
            (Self::Pe, Language::English) => "PE executable or library",
            (Self::Elf, Language::English) => "ELF executable or library",
            (Self::MachO, Language::English) => "Mach-O executable or library",
            (Self::Memory, Language::English) => "memory",
            (Self::Pe, Language::SimplifiedChinese) => "PE 可执行文件或动态库",
            (Self::Elf, Language::SimplifiedChinese) => "ELF 可执行文件或动态库",
            (Self::MachO, Language::SimplifiedChinese) => "Mach-O 可执行文件或动态库",
            (Self::Memory, Language::SimplifiedChinese) => "内存",
        }
    }
}

pub(in crate::app) fn string_source_kind(tab: &DocumentTab) -> Option<StringSourceKind> {
    if tab.process_source.is_some()
        || tab.snapshot_origin.is_some()
        || (tab.address_base.is_some() && tab.raw_device_source.is_none())
    {
        return Some(StringSourceKind::Memory);
    }
    let header = tab.document.read(0, 8).ok()?;
    let file_name = tab
        .document
        .path()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let extension = tab
        .document
        .path()
        .and_then(Path::extension)
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if header.starts_with(b"MZ") || matches!(extension.as_str(), "exe" | "dll") {
        return Some(StringSourceKind::Pe);
    }
    if header.starts_with(b"\x7FELF") || extension == "so" || file_name.contains(".so.") {
        return Some(StringSourceKind::Elf);
    }
    let mach_o = header.get(..4).is_some_and(|magic| {
        matches!(
            magic,
            [0xFE, 0xED, 0xFA, 0xCE]
                | [0xCE, 0xFA, 0xED, 0xFE]
                | [0xFE, 0xED, 0xFA, 0xCF]
                | [0xCF, 0xFA, 0xED, 0xFE]
                | [0xCA, 0xFE, 0xBA, 0xBE]
                | [0xBE, 0xBA, 0xFE, 0xCA]
        )
    });
    if mach_o || matches!(extension.as_str(), "dylib" | "bundle") {
        return Some(StringSourceKind::MachO);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;

    #[test]
    fn replacing_a_source_or_editing_its_header_invalidates_the_detected_format() {
        let mut tab = DocumentTab::untitled(1);
        let mut cache = SourceKindCache::default();
        tab.document = Document::new(Arc::new(MemorySource::new(b"MZ......".to_vec())));
        assert_eq!(cache.get(&tab), Some(StringSourceKind::Pe));
        tab.document = Document::new(Arc::new(MemorySource::new(b"\x7fELF....".to_vec())));
        assert_eq!(cache.get(&tab), Some(StringSourceKind::Elf));
        tab.document.overwrite(0, b"zero").unwrap();
        assert_eq!(cache.get(&tab), None);
    }
}
