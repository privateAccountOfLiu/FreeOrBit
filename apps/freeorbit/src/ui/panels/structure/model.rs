use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use freeorbit_core::{
    BitSliceRange, BytesDisplay, CompiledTemplate, Document, FieldStatus, ParseLimits, ScalarType,
    StructureAnalysis, StructureField, deepest_field_at, load_template_json, match_template,
    parse_document_structure, parse_document_with_template,
};

use crate::ui::controls::tree_grid::ColumnSort;

use super::library::{MAX_TEMPLATE_BYTES, TemplateLibraryEntry, read_template_file};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    PauseArrayPage {
        destination: crate::tools::structure_pages::PageDestination,
        generation: u64,
    },
    LoadArrayPage {
        destination: crate::tools::structure_pages::PageDestination,
        path: String,
        generation: u64,
        binding: freeorbit_core::AnalysisDocumentBinding,
        start: u64,
        page_size: usize,
    },
    LoadTemplate,
    SaveTemplateText(String),
    PreviewTemplate(String),
    DebugTemplate(String),
    AddTemplateDirectory,
    LoadLibraryTemplate(PathBuf),
    Clear,
    NavigateRange {
        path: String,
        offset: u64,
        size: u64,
    },
    NavigatePreviewRange {
        offset: u64,
        size: u64,
        version: PreviewDocumentVersion,
    },
    FocusField,
    EditScalar(FieldInfo),
    WriteScalar {
        path: String,
        offset: u64,
        dtype: ScalarType,
        value: String,
    },
    WriteBitSlice {
        path: String,
        offset: u64,
        range: BitSliceRange,
        value: String,
    },
    WriteBytes {
        path: String,
        offset: u64,
        size: u64,
        display: BytesDisplay,
        value: String,
    },
}

#[derive(Default)]
pub(crate) struct StructurePanelState {
    pub(super) page_destination: crate::tools::structure_pages::PageDestination,
    pub(super) pages: super::paging::PageState,
    pub(super) cached_binding: Option<freeorbit_core::AnalysisDocumentBinding>,
    pub(super) template: Option<std::sync::Arc<CompiledTemplate>>,
    pub(super) template_path: Option<PathBuf>,
    pub(super) template_name: Option<String>,
    pub(super) template_warning: Option<String>,
    pub(super) template_generation: u64,
    pub(super) cached_revision: Option<u64>,
    pub(super) cached_generation: u64,
    pub(super) analysis: Option<StructureAnalysis>,
    pub(super) script_analysis: Option<StructureAnalysis>,
    pub(super) script_version: Option<PreviewDocumentVersion>,
    pub(super) show_script_results: bool,
    pub(crate) selected_path: Option<String>,
    pub(super) filter: String,
    pub(super) scalar_edit: Option<ScalarEditState>,
    pub(super) collapsed: HashSet<String>,
    pub(super) column_widths: Vec<f32>,
    pub(super) sort: Option<ColumnSort>,
    pub(super) inline_edit: Option<InlineEditState>,
    pub(super) scroll_to_path: Option<String>,
    pub(super) reveal_frames: u8,
    pub(super) template_editor: Option<TemplateEditorState>,
}

pub(super) struct TemplateEditorState {
    pub(super) source: String,
    pub(super) error: Option<String>,
    pub(super) message: Option<String>,
    pub(super) preview: Option<Box<StructurePanelState>>,
    pub(super) preview_source: Option<String>,
    pub(super) preview_version: Option<PreviewDocumentVersion>,
    pub(super) preview_pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PreviewDocumentVersion {
    instance_id: u64,
    revision: u64,
    source_generation: u64,
    length: u64,
}

impl PreviewDocumentVersion {
    pub(crate) fn capture(document: &Document) -> Self {
        Self {
            instance_id: document.instance_id(),
            revision: document.revision(),
            source_generation: document.source_generation(),
            length: document.len(),
        }
    }

    pub(crate) fn matches(self, document: &Document) -> bool {
        self == Self::capture(document)
    }

    pub(crate) fn available_range(self, offset: u64, size: u64) -> Option<(u64, u64)> {
        let available = self.length.checked_sub(offset)?;
        let size = size.min(available);
        (size > 0).then_some((offset, size))
    }
}

impl TemplateEditorState {
    pub(super) fn invalidate_stale_preview(&mut self, document: &Document) -> bool {
        let stale = self
            .preview_version
            .is_some_and(|version| version != PreviewDocumentVersion::capture(document))
            || self
                .preview_source
                .as_ref()
                .is_some_and(|source| source != &self.source);
        if stale {
            self.preview = None;
            self.preview_source = None;
            self.preview_version = None;
            self.message = None;
        }
        stale
    }
}

const NEW_TEMPLATE_JSON: &str = r#"{
  "schema_version": 1,
  "id": "custom.template",
  "name": "New template",
  "fields": [
    {
      "id": "header",
      "name": "Header byte",
      "at": 0,
      "kind": { "type": "scalar", "dtype": "u8" }
    }
  ]
}"#;

#[derive(Debug, Clone)]
pub(super) struct ScalarEditState {
    pub(super) field: FieldInfo,
    pub(super) value: String,
    pub(super) error: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct InlineEditState {
    pub(super) field: FieldInfo,
    pub(super) value: String,
    pub(super) error: Option<String>,
    pub(super) focus: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FieldInfo {
    pub(crate) name: String,
    pub(crate) r#type: String,
    pub(crate) value: String,
    pub(crate) offset: u64,
    pub(crate) size: u64,
    pub(crate) path: String,
    pub(crate) status: FieldStatus,
    pub(crate) dtype: Option<ScalarType>,
    pub(crate) display: Option<BytesDisplay>,
    pub(crate) bit_slice: Option<BitSliceRange>,
}

impl From<&StructureField> for FieldInfo {
    fn from(field: &StructureField) -> Self {
        Self {
            name: field.name.clone(),
            r#type: field.r#type.clone(),
            value: field.value.clone(),
            offset: field.offset,
            size: field.size,
            path: field.path.clone(),
            status: field.status,
            dtype: field.dtype,
            display: field.display,
            bit_slice: field.bit_slice,
        }
    }
}

impl FieldInfo {
    fn edit_value(&self) -> String {
        let dtype = self
            .dtype
            .or_else(|| self.bit_slice.map(|range| range.storage));
        if let Some(dtype) = dtype
            && let Some((number, _)) = self.value.split_once(" (")
            && freeorbit_core::encode_scalar_value(dtype, number).is_ok()
        {
            number.into()
        } else {
            self.value.clone()
        }
    }
}

impl StructurePanelState {
    pub(crate) fn template_draft_source(&self) -> Option<&str> {
        self.template_editor
            .as_ref()
            .map(|editor| editor.source.as_str())
    }

    pub(crate) fn template_preview_pending(&mut self) {
        if let Some(editor) = &mut self.template_editor {
            editor.error = None;
            editor.message = None;
            editor.preview_pending = true;
            editor.preview = None;
            editor.preview_source = None;
            editor.preview_version = None;
        }
    }

    pub(crate) fn accept_template_preview(
        &mut self,
        source: &str,
        document: &Document,
        result: Result<crate::tools::template_workspace::TemplatePreview, String>,
    ) {
        if self.template_draft_source() != Some(source) {
            return;
        }
        match result {
            Ok(preview) => {
                if let Some(editor) = &mut self.template_editor {
                    editor.error = None;
                    editor.message = None;
                    editor.preview_pending = false;
                    editor.preview = Some(Box::new(super::template_editor::preview_state(
                        preview, document,
                    )));
                    editor.preview_source = Some(source.into());
                    editor.preview_version = Some(PreviewDocumentVersion::capture(document));
                }
            }
            Err(error) => self.template_editor_failed(error),
        }
    }

    pub(crate) fn begin_template_edit(&mut self) {
        let source = self.template.as_ref().map_or_else(
            || NEW_TEMPLATE_JSON.to_owned(),
            |template| {
                let pretty = serde_json::to_string_pretty(template.document())
                    .expect("compiled template is JSON serializable");
                if pretty.len() as u64 <= MAX_TEMPLATE_BYTES {
                    pretty
                } else {
                    serde_json::to_string(template.document())
                        .expect("compiled template is JSON serializable")
                }
            },
        );
        self.begin_template_draft(source);
    }

    pub(crate) fn begin_template_draft(&mut self, source: String) {
        self.scalar_edit = None;
        self.inline_edit = None;
        self.template_editor = Some(TemplateEditorState {
            source,
            error: None,
            message: None,
            preview: None,
            preview_source: None,
            preview_version: None,
            preview_pending: false,
        });
    }

    pub(crate) fn template_editor_failed(&mut self, error: String) {
        if let Some(editor) = &mut self.template_editor {
            editor.error = Some(error);
            editor.preview_pending = false;
            editor.message = None;
            editor.preview = None;
            editor.preview_source = None;
            editor.preview_version = None;
        }
    }

    pub(crate) fn save_json_text(
        &mut self,
        path: &Path,
        json: &str,
        document: &Document,
    ) -> Result<(), String> {
        if !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        {
            return Err("Only .json JSON safe templates are supported.".to_owned());
        }
        let template = load_template_json(json).map_err(|error| error.to_string())?;
        let parent = path
            .parent()
            .ok_or("Template destination has no parent directory")?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .map_err(|error| format!("Failed to save JSON template: {error}"))?;
        temporary
            .write_all(json.as_bytes())
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|error| format!("Failed to save JSON template: {error}"))?;
        temporary
            .persist(path)
            .map_err(|error| format!("Failed to save JSON template: {}", error.error))?;
        self.install_template(template, document, Some(path.to_path_buf()));
        Ok(())
    }

    pub(crate) fn enable_scalar_edit_preview(&mut self) {
        self.scalar_edit = Some(ScalarEditState {
            field: FieldInfo {
                name: "image_base".to_owned(),
                r#type: "u64le".to_owned(),
                value: "5368709120".to_owned(),
                offset: 0xB0,
                size: 8,
                path: "pe.optional_header.image_base".to_owned(),
                status: FieldStatus::Complete,
                dtype: Some(ScalarType::U64le),
                display: None,
                bit_slice: None,
            },
            value: "0x140000000".to_owned(),
            error: None,
        });
    }

    pub(crate) fn load_json_file(
        &mut self,
        path: &Path,
        document: &Document,
    ) -> Result<(), String> {
        if !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        {
            return Err("Only .json JSON safe templates are supported.".to_owned());
        }
        let json = read_template_file(path)
            .map_err(|error| format!("Failed to read JSON safe template: {error}"))?;
        let template = load_template_json(&json).map_err(|error| error.to_string())?;
        self.install_template(template, document, Some(path.to_path_buf()));
        Ok(())
    }

    pub(crate) fn load_json_text(&mut self, json: &str, document: &Document) -> Result<(), String> {
        if json.len() as u64 > MAX_TEMPLATE_BYTES {
            return Err("JSON safe template exceeds the 1 MiB limit.".to_owned());
        }
        let template = load_template_json(json).map_err(|error| error.to_string())?;
        self.install_template(template, document, None);
        Ok(())
    }

    pub(super) fn install_template(
        &mut self,
        template: CompiledTemplate,
        document: &Document,
        path: Option<PathBuf>,
    ) {
        let has_matchers = !template.document().matchers.is_empty();
        let warning =
            (has_matchers && !match_template(document, document.path(), &template)).then(|| {
                "Template matchers do not match this document. Manual override is active."
                    .to_owned()
            });

        self.template_name = Some(template.document().name.clone());
        self.template_path = path;
        self.template = Some(std::sync::Arc::new(template));
        self.template_editor = None;
        self.template_warning = warning;
        self.invalidate();
    }

    pub(crate) fn auto_load_matching(
        &mut self,
        library: &[TemplateLibraryEntry],
        document: &Document,
    ) -> Option<PathBuf> {
        for entry in library {
            let Ok(json) = read_template_file(&entry.path) else {
                continue;
            };
            let Ok(template) = load_template_json(&json) else {
                continue;
            };
            if template.document().matchers.is_empty()
                || !match_template(document, document.path(), &template)
            {
                continue;
            }
            self.install_template(template, document, Some(entry.path.clone()));
            return Some(entry.path.clone());
        }
        None
    }

    pub(crate) fn clear(&mut self) {
        self.template = None;
        self.template_path = None;
        self.template_name = None;
        self.template_warning = None;
        self.template_editor = None;
        self.selected_path = None;
        self.filter.clear();
        self.scalar_edit = None;
        self.inline_edit = None;
        self.collapsed.clear();
        self.scroll_to_path = None;
        self.invalidate();
    }

    pub(crate) fn clear_script_results(&mut self) {
        self.script_analysis = None;
        self.script_version = None;
        self.switch_to_script_results(false);
    }

    pub(super) fn switch_to_script_results(&mut self, show: bool) {
        if self.show_script_results == show {
            return;
        }
        self.show_script_results = show;
        self.selected_path = None;
        self.scalar_edit = None;
        self.inline_edit = None;
        self.collapsed.clear();
        self.scroll_to_path = None;
    }

    pub(crate) fn ensure_analysis(
        &mut self,
        document: &Document,
    ) -> Result<&StructureAnalysis, String> {
        if self
            .script_version
            .is_some_and(|version| version != PreviewDocumentVersion::capture(document))
        {
            self.clear_script_results();
        }
        let revision = document.revision();
        let binding = freeorbit_core::AnalysisDocumentBinding::capture(document);
        if self.cached_revision != Some(revision)
            || self.cached_generation != self.template_generation
            || self.cached_binding
                != Some(freeorbit_core::AnalysisDocumentBinding::capture(document))
        {
            let analysis = if let Some(template) = &self.template {
                parse_document_with_template(document, template, ParseLimits::default())
            } else {
                parse_document_structure(document).map_err(|error| error.to_string())?
            };
            if !binding.is_current(document) {
                return Err("Source changed during structure analysis; retry after refresh".into());
            }
            self.reset_array_pages(&analysis);
            self.analysis = Some(analysis);
            self.cached_binding = Some(binding);
            self.cached_revision = Some(revision);
            self.cached_generation = self.template_generation;
        }
        Ok(self.analysis().expect("analysis cache was populated"))
    }

    pub(crate) fn analysis(&self) -> Option<&StructureAnalysis> {
        if self.show_script_results {
            self.script_analysis.as_ref()
        } else {
            self.analysis.as_ref()
        }
    }

    pub(crate) fn deepest_at(&self, offset: u64) -> Option<(&StructureField, &str)> {
        deepest_field_at(&self.analysis()?.fields, offset)
    }

    pub(crate) fn field_info_at(&self, offset: u64) -> Option<FieldInfo> {
        self.deepest_at(offset).map(|(field, _)| field.into())
    }

    pub(crate) fn current_field_info(
        &mut self,
        document: &Document,
        path: &str,
    ) -> Result<Option<FieldInfo>, String> {
        let analysis = self.ensure_analysis(document)?;
        Ok(find_by_path(&analysis.fields, path).map(Into::into))
    }

    pub(crate) fn active_field_info(&self, document: &Document, cursor: u64) -> Option<FieldInfo> {
        if self.show_script_results
            && self.script_version != Some(PreviewDocumentVersion::capture(document))
        {
            return None;
        }
        self.selected_path
            .as_deref()
            .and_then(|path| find_by_path(&self.analysis()?.fields, path))
            .or_else(|| self.deepest_at(cursor).map(|(field, _)| field))
            .map(Into::into)
    }

    pub(crate) fn document_reloaded(&mut self) {
        self.clear_script_results();
        self.selected_path = None;
        self.scalar_edit = None;
        self.inline_edit = None;
        self.collapsed.clear();
        self.scroll_to_path = None;
        self.invalidate();
    }

    pub(crate) fn begin_inline_edit(&mut self, field: FieldInfo) {
        self.inline_edit = Some(InlineEditState {
            value: field.edit_value(),
            field,
            error: None,
            focus: true,
        });
    }

    /// Expands every ancestor of `path` and requests a scroll to it.
    pub(crate) fn reveal_path(&mut self, path: &str) {
        self.collapsed.retain(|ancestor| {
            !path
                .strip_prefix(ancestor.as_str())
                .is_some_and(|suffix| suffix.starts_with('.') || suffix.starts_with('['))
        });
        self.scroll_to_path = Some(path.to_owned());
        self.reveal_frames = 3;
    }

    pub(crate) fn begin_scalar_edit(&mut self, field: FieldInfo) {
        self.scalar_edit = Some(ScalarEditState {
            value: field.edit_value(),
            field,
            error: None,
        });
    }

    pub(crate) fn scalar_edit_failed(&mut self, error: String) {
        if let Some(edit) = &mut self.inline_edit {
            edit.error = Some(error.clone());
        }
        if let Some(edit) = &mut self.scalar_edit {
            edit.error = Some(error);
        }
    }

    pub(crate) fn scalar_edit_succeeded(&mut self, path: String) {
        self.selected_path = Some(path);
        self.scalar_edit = None;
        self.inline_edit = None;
        // Bytes changed, not the template. Retain page anchors/expanded paths
        // so the next analysis reloads the same page under a fresh binding.
        self.cached_revision = None;
        self.cached_binding = None;
    }

    fn invalidate(&mut self) {
        self.pages = Default::default();
        self.cached_binding = None;
        self.template_generation = self.template_generation.wrapping_add(1);
        self.cached_revision = None;
        self.analysis = None;
    }
}

pub(super) fn find_by_path<'a>(
    fields: &'a [StructureField],
    path: &str,
) -> Option<&'a StructureField> {
    fields.iter().find_map(|field| {
        (field.path == path)
            .then_some(field)
            .or_else(|| find_by_path(&field.children, path))
    })
}
