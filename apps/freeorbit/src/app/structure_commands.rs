use super::FreeOrBitApp;
use crate::ui::panels::structure::Action as StructureAction;
mod bt;
#[cfg(test)]
mod paging_tests;

impl FreeOrBitApp {
    pub(super) fn handle_structure_action(&mut self, action: StructureAction) {
        match action {
            StructureAction::PauseArrayPage {
                destination,
                generation,
            } => {
                let tab = self.current_mut();
                let target = tab
                    .structure
                    .page_panel_mut(destination, &tab.document)
                    .and_then(|panel| panel.pause_array_page(generation));
                if let Some(target) = target {
                    self.analysis_tools
                        .structure_pages
                        .cancel(&self.jobs, &target);
                }
            }
            StructureAction::LoadArrayPage {
                destination,
                path,
                generation,
                binding,
                start,
                page_size,
            } => {
                let request = {
                    let tab = self.current_mut();
                    tab.structure
                        .page_panel_mut(destination, &tab.document)
                        .ok_or_else(|| {
                            "Array preview closed or changed; run Preview again".to_owned()
                        })
                        .and_then(|panel| {
                            panel.array_page_request(
                                &tab.document,
                                &path,
                                generation,
                                binding,
                                start,
                                page_size,
                            )
                        })
                };
                let result = request.and_then(|(request, array)| {
                    let snapshot = self.current().document.snapshot();
                    let owner = self.current().job_owner();
                    self.analysis_tools.structure_pages.submit(
                        &mut self.jobs,
                        snapshot,
                        owner,
                        request,
                        array,
                    )
                });
                match result {
                    Ok((target, previous)) => {
                        if let Some(previous) = previous
                            && let Some(tab) = self
                                .sessions
                                .tabs
                                .iter_mut()
                                .find(|tab| tab.session_id == previous.owner.session_id)
                            && let Some(panel) = tab
                                .structure
                                .page_panel_mut(previous.destination, &tab.document)
                        {
                            panel.array_page_replaced(&previous);
                        }
                        let tab = self.current_mut();
                        if let Some(panel) =
                            tab.structure.page_panel_mut(destination, &tab.document)
                        {
                            panel.array_page_started(target);
                        }
                    }
                    Err(error) => {
                        let tab = self.current_mut();
                        if let Some(panel) =
                            tab.structure.page_panel_mut(destination, &tab.document)
                        {
                            panel.array_page_failed(error);
                        }
                    }
                }
            }
            StructureAction::PreviewTemplate(source) => self.submit_template_preview(source, false),
            StructureAction::DebugTemplate(source) => self.open_template_debugger(source),
            StructureAction::LoadTemplate => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("Templates (JSON and .bt)", &["json", "bt"])
                    .pick_file()
                else {
                    return;
                };
                if path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("bt"))
                {
                    self.error = self.open_bt_draft(&path).err();
                    return;
                }
                let tab = self.current_mut();
                match tab.structure.load_json_file(&path, &tab.document) {
                    Ok(()) => self.error = None,
                    Err(error) => self.error = Some(error),
                }
            }
            StructureAction::SaveTemplateText(source) => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON safe templates", &["json"])
                    .set_file_name("template.json")
                    .save_file()
                else {
                    return;
                };
                let tab = self.current_mut();
                let result = tab.structure.save_json_text(&path, &source, &tab.document);
                match result {
                    Ok(()) => self.error = None,
                    Err(error) => {
                        self.current_mut()
                            .structure
                            .template_editor_failed(error.clone());
                        self.error = Some(error);
                    }
                }
            }
            StructureAction::AddTemplateDirectory => {
                let Some(path) = rfd::FileDialog::new().pick_folder() else {
                    return;
                };
                if self.templates.add_directory(path) {
                    self.persistence_coordinator.mark_settings();
                }
            }
            StructureAction::LoadLibraryTemplate(path) => {
                let tab = self.current_mut();
                match tab.structure.load_json_file(&path, &tab.document) {
                    Ok(()) => self.error = None,
                    Err(error) => self.error = Some(error),
                }
            }
            StructureAction::Clear => {
                self.current_mut().structure.clear();
                self.error = None;
            }
            StructureAction::NavigateRange { path, offset, size } => {
                self.current_mut()
                    .navigate_structure_range(path, offset, size);
                self.reveal_editor();
            }
            StructureAction::NavigatePreviewRange {
                offset,
                size,
                version,
            } => {
                if !version.matches(&self.current().document) {
                    self.error = Some("Template preview is stale; run Preview again.".into());
                } else if let Some((offset, size)) = version.available_range(offset, size) {
                    self.current_mut().navigate_document_range(offset, size);
                    self.reveal_editor();
                    self.error = None;
                } else {
                    self.error = Some("Preview location has no available bytes.".into());
                }
            }
            StructureAction::FocusField => self.locate_structure_field(),
            StructureAction::EditScalar(field) => {
                self.current_mut().structure.begin_scalar_edit(field);
            }
            StructureAction::WriteScalar {
                path,
                offset,
                dtype,
                value,
            } => {
                let result = self
                    .current_mut()
                    .write_structure_scalar(&path, offset, dtype, &value);
                self.finish_structure_write(result);
            }
            StructureAction::WriteBitSlice {
                path,
                offset,
                range,
                value,
            } => {
                let result = self
                    .current_mut()
                    .write_structure_bit_slice(&path, offset, range, &value);
                self.finish_structure_write(result);
            }
            StructureAction::WriteBytes {
                path,
                offset,
                size,
                display,
                value,
            } => {
                let result = self
                    .current_mut()
                    .write_structure_bytes(&path, offset, size, display, &value);
                self.finish_structure_write(result);
            }
        }
    }

    fn finish_structure_write(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.error = None,
            Err(error) => {
                self.current_mut()
                    .structure
                    .scalar_edit_failed(error.clone());
                self.error = Some(error);
            }
        }
    }

    pub(super) fn locate_structure_field(&mut self) {
        self.error = self.current_mut().locate_structure_field().err();
        if self.error.is_none() {
            self.reveal_panel(crate::ui::dock::DockTab::Structure);
        }
    }
}
