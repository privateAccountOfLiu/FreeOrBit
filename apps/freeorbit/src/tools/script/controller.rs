use super::{ScriptPreview, ScriptRunMode, ScriptTool, debugger};
use freeorbit_core::{
    Document, DocumentSnapshot, JobEvent, JobId, JobKind, JobManager, JobOwner, ScriptDebugCommand,
    ScriptEnvironment, ScriptExecution, ScriptLimits, ScriptRequest, ScriptResult,
    apply_script_execution, execute_script_request_with_progress,
};

struct ScriptSubmission {
    snapshot: DocumentSnapshot,
    cursor: u64,
    owner: JobOwner,
    environment: ScriptEnvironment,
}

impl ScriptTool {
    pub(crate) fn published_results(&self) -> &[ScriptResult] {
        &self.published
    }
    pub(crate) fn generated_structure(&self) -> &[freeorbit_core::StructureField] {
        &self.structure
    }

    pub(crate) fn open(&mut self) {
        self.visible = true;
    }

    pub(crate) fn set_source(&mut self, source: &str) {
        self.source_changed();
        self.source = source.into();
        self.modules.clear();
        self.source_path = None;
        self.reveal_source = false;
    }

    pub(crate) fn set_debug_configuration(&mut self, breakpoints: &str, pause_on_entry: bool) {
        self.breakpoint_source = breakpoints.into();
        self.debug_pause_on_entry = pause_on_entry;
    }

    pub(crate) fn set_source_bundle(
        &mut self,
        source: &str,
        modules: std::collections::BTreeMap<String, String>,
    ) {
        self.set_source(source);
        self.modules = modules;
    }

    pub(crate) fn set_watch_expression(&mut self, expression: &str) {
        self.watch_expression = expression.chars().take(1024).collect();
    }

    pub(crate) fn owns(&self, id: JobId) -> bool {
        self.job == Some(id)
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.owns(event.id())
            || matches!(event, JobEvent::Finished { result, .. } if result.is::<ScriptExecution>() || result.is::<super::diagnostics::TaskResult>() || result.is::<super::source_files::LoadedSource>())
    }

    pub(crate) fn cancel(&self, jobs: &JobManager) {
        if let Some(id) = self.job {
            jobs.cancel(id);
        }
    }

    pub(crate) fn preview_owner(&self) -> Option<JobOwner> {
        self.preview
            .as_ref()
            .filter(|preview| {
                preview.source == self.source
                    && preview.modules == self.modules
                    && self.job.is_none()
            })
            .map(|preview| preview.owner)
    }

    pub(crate) fn preview_matches(&self, document: &Document) -> bool {
        self.preview.as_ref().is_some_and(|preview| {
            preview.source == self.source
                && preview.modules == self.modules
                && preview.execution.is_current(document)
        })
    }

    pub(crate) fn debug_owner(&self) -> Option<JobOwner> {
        self.debug.as_ref().map(|debug| debug.owner)
    }

    pub(crate) fn debug_paused(&self) -> bool {
        self.debug
            .as_ref()
            .is_some_and(|debug| debug.state.is_some())
    }

    pub(crate) fn poll_debug(&mut self, jobs: &JobManager, document: Option<&Document>) {
        let Some(debug) = &mut self.debug else {
            return;
        };
        if self.job_source.as_deref() != Some(self.source.as_str())
            || self.job_modules.as_ref() != Some(&self.modules)
            || !document.is_some_and(|document| debug.matches(document))
        {
            self.cancel(jobs);
            self.debug = None;
            self.discard_preview("Debugging cancelled because the script or document changed.");
            return;
        }
        if let Some(state) = debug.poll() {
            self.watch_frame = None;
            self.variables = state.variables.clone();
            self.values = state.values.clone();
            self.types = state.types.clone();
            self.published = state.results.clone();
            self.structure = state.structure.clone();
            self.output = state.output.clone();
            self.reveal_debug = true;
        }
    }

    pub(crate) fn resume_debug(&mut self, command: ScriptDebugCommand) -> Result<(), String> {
        if self.job_source.as_deref() != Some(self.source.as_str())
            || self.job_modules.as_ref() != Some(&self.modules)
        {
            return Err("The script changed; start debugging again".into());
        }
        self.debug
            .as_mut()
            .ok_or("No debugger is running")?
            .resume(command)?;
        self.reveal_debug = false;
        Ok(())
    }

    pub(crate) fn pause_debug(&self) -> Result<(), String> {
        self.debug
            .as_ref()
            .ok_or("No debugger is running")?
            .request_pause();
        Ok(())
    }

    pub(super) fn source_changed(&mut self) {
        self.failure = None;
        self.reveal_failure = false;
        self.source_jump = None;
        if self.preview.is_some() {
            self.discard_preview("Preview invalidated because the script changed. Preview again.");
        }
        self.variables.clear();
        self.values.clear();
        self.types.clear();
        self.published.clear();
        self.structure.clear();
        self.published_owner = None;
    }

    pub(crate) fn load_source(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
        path: Option<std::path::PathBuf>,
    ) -> Result<(), String> {
        let reload = path.is_none();
        let path = path
            .or_else(|| self.source_path.clone())
            .ok_or("Open a script file before reloading its libraries")?;
        self.cancel(jobs);
        self.discard_preview("Loading script libraries…");
        let source_override = reload.then(|| self.source.clone());
        let id = jobs
            .submit(JobKind::Script, owner, move |context| {
                super::source_files::load(&path, source_override, context.cancellation())
            })
            .map_err(|e| format!("Script: {e}"))?;
        self.job = Some(id);
        self.loading = true;
        self.debug = None;
        self.job_source = Some(self.source.clone());
        self.job_modules = Some(self.modules.clone());
        self.progress = Some((0, 1));
        Ok(())
    }

    pub(super) fn sync_preview_owner(&mut self, is_current: bool) {
        if self.preview.is_some() && !is_current {
            self.discard_preview(
                "Preview invalidated because the document changed. Preview again.",
            );
        }
    }

    pub(crate) fn run(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        cursor: u64,
        owner: JobOwner,
        environment: ScriptEnvironment,
    ) -> Result<(), String> {
        self.submit(
            jobs,
            ScriptSubmission {
                snapshot,
                cursor,
                owner,
                environment,
            },
            ScriptRunMode::Run,
        )
    }

    pub(crate) fn preview(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        cursor: u64,
        owner: JobOwner,
        environment: ScriptEnvironment,
    ) -> Result<(), String> {
        self.submit(
            jobs,
            ScriptSubmission {
                snapshot,
                cursor,
                owner,
                environment,
            },
            ScriptRunMode::Preview,
        )
    }

    pub(crate) fn debug(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        cursor: u64,
        owner: JobOwner,
        environment: ScriptEnvironment,
    ) -> Result<(), String> {
        self.submit(
            jobs,
            ScriptSubmission {
                snapshot,
                cursor,
                owner,
                environment,
            },
            ScriptRunMode::Debug,
        )
    }

    fn submit(
        &mut self,
        jobs: &mut JobManager,
        submission: ScriptSubmission,
        mode: ScriptRunMode,
    ) -> Result<(), String> {
        if self.source.trim().is_empty() {
            return Err("Script is empty".into());
        }
        let debug_options = if mode == ScriptRunMode::Debug {
            let mut options = debugger::parse_breakpoints(&self.breakpoint_source)?;
            options.pause_on_entry = self.debug_pause_on_entry;
            Some(options)
        } else {
            None
        };
        self.cancel(jobs);
        let ScriptSubmission {
            snapshot,
            cursor,
            owner,
            environment,
        } = submission;
        let source = self.source.clone();
        let modules = self.modules.clone();
        let limits = ScriptLimits::default();
        let (id, debug) = if let Some(options) = debug_options {
            let (id, debug) = debugger::submit(
                jobs,
                snapshot,
                owner,
                environment,
                ScriptRequest {
                    source,
                    modules,
                    initial_cursor: cursor,
                    limits,
                },
                options,
            )?;
            (id, Some(debug))
        } else {
            let id = jobs
                .submit(JobKind::Script, owner, move |context| {
                    let binding = freeorbit_core::ScriptDocumentBinding::capture(&snapshot);
                    let result = execute_script_request_with_progress(
                        &snapshot,
                        &ScriptRequest {
                            source,
                            modules,
                            initial_cursor: cursor,
                            limits,
                        },
                        Some(&environment),
                        Some(context.cancellation()),
                        |completed, total| {
                            context.progress(
                                completed as u64,
                                Some(total as u64),
                                Some("Planning script".into()),
                            )
                        },
                    );
                    super::diagnostics::task_result(binding, result)
                })
                .map_err(|error| format!("Script: {error}"))?;
            (id, None)
        };
        self.job = Some(id);
        self.loading = false;
        self.debug = debug;
        self.watch_frame = None;
        self.reveal_debug = false;
        self.mode = mode;
        self.job_source = Some(self.source.clone());
        self.job_modules = Some(self.modules.clone());
        self.preview = None;
        self.reveal_preview = false;
        self.reveal_structure = false;
        self.reveal_results = false;
        self.variables.clear();
        self.values.clear();
        self.types.clear();
        self.progress = Some((0, limits.statements as u64));
        self.output = "Planning script on an immutable snapshot…".into();
        self.failure = None;
        self.reveal_failure = false;
        self.source_jump = None;
        self.published.clear();
        self.structure.clear();
        self.published_owner = Some(owner);
        Ok(())
    }

    /// The caller resolves and validates the event's session, revision and source
    /// generation. None means that the original document is no longer current.
    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        document: Option<&mut Document>,
    ) -> Result<Option<u64>, String> {
        if !self.owns(event.id()) {
            return Ok(None);
        }
        let submitted_modules = if event.is_terminal() {
            self.job_modules.take()
        } else {
            None
        };
        let submitted_source = if event.is_terminal() {
            self.job = None;
            self.progress = None;
            self.loading = false;
            self.debug = None;
            self.reveal_debug = false;
            self.watch_frame = None;
            self.job_source.take()
        } else {
            None
        };
        match event {
            JobEvent::Progress {
                completed, total, ..
            } => {
                self.progress = total.map(|total| (completed.min(total), total));
            }
            JobEvent::Cancelled { .. } => self.discard_preview("Script cancelled"),
            JobEvent::Failed { error, .. } => {
                self.discard_preview(&format!("Error: {error}"));
                return Err(format!("Background task: {error}"));
            }
            JobEvent::Finished { result, .. } => {
                if submitted_source.as_deref() != Some(self.source.as_str())
                    || submitted_modules.as_ref() != Some(&self.modules)
                {
                    self.discard_preview("Result discarded because the script or libraries changed. Run or load again.");
                    return Err("Script source bundle is stale".into());
                }
                if result.is::<super::source_files::LoadedSource>() {
                    let loaded = result
                        .downcast::<super::source_files::LoadedSource>()
                        .map_err(|_| "Unknown script source result")?;
                    self.source = loaded.source;
                    self.modules = loaded.modules;
                    self.source_path = Some(loaded.path);
                    self.reveal_source = true;
                    self.output = format!(
                        "Loaded {} libraries. Sources are immutable snapshots; reload libraries after changing files.",
                        self.modules.len()
                    );
                    return Ok(None);
                }
                let execution = if result.is::<super::diagnostics::TaskResult>() {
                    match *result
                        .downcast::<super::diagnostics::TaskResult>()
                        .map_err(|_| "Unknown script task result")?
                    {
                        Ok(execution) => Box::new(execution),
                        Err(failure) => {
                            if !document
                                .as_deref()
                                .is_some_and(|document| failure.binding.is_current(document))
                            {
                                self.discard_preview(
                                    "Failure discarded because the document changed",
                                );
                                return Err("Script result is stale".into());
                            }
                            let message = format!("Error: {}", failure.diagnostic.message);
                            self.discard_preview(&message);
                            self.failure = Some(failure.diagnostic);
                            self.reveal_failure = true;
                            return Err(message);
                        }
                    }
                } else {
                    result.downcast::<ScriptExecution>().map_err(|_| {
                        self.discard_preview("Script task returned an unknown result");
                        self.output.clone()
                    })?
                };
                let Some(document) = document else {
                    self.discard_preview("Result discarded because the session changed");
                    return Err("Script result is stale".into());
                };
                if !execution.is_current(document) {
                    self.discard_preview("Result discarded because the document changed");
                    return Err("Script result is stale".into());
                }
                if self.mode != ScriptRunMode::Run {
                    if submitted_source.as_deref() != Some(self.source.as_str()) {
                        self.discard_preview(
                            "Preview discarded because the script changed. Preview again.",
                        );
                        return Err("Script preview is stale".into());
                    }
                    let owner = self.published_owner.ok_or("Script preview has no owner")?;
                    let summary = format!(
                        "{} {} statements · {} bytes planned · {} overwrite ranges · {} results published",
                        if self.mode == ScriptRunMode::Debug {
                            "Debugged"
                        } else {
                            "Previewed"
                        },
                        execution.statements,
                        execution.bytes_changed,
                        execution.planned_edits().len(),
                        execution.results.len()
                    );
                    self.output = execution_output(&execution, &summary);
                    self.published = execution.results.clone();
                    self.structure = execution.structure.clone();
                    self.variables = execution.variables.clone();
                    self.values = execution.values.clone();
                    self.types = execution.types.clone();
                    self.preview = Some(ScriptPreview {
                        execution: *execution,
                        owner,
                        source: self.source.clone(),
                        modules: self.modules.clone(),
                    });
                    self.reveal_results = self.published.iter().any(is_composite_result);
                    self.reveal_structure = !self.reveal_results
                        && !self.structure.is_empty()
                        && self
                            .preview
                            .as_ref()
                            .is_some_and(|preview| preview.execution.planned_edits().is_empty());
                    self.reveal_preview = !self.reveal_results && !self.reveal_structure;
                    return Ok(None);
                }
                if let Err(error) = apply_script_execution(document, &execution) {
                    self.discard_preview(&format!("Commit failed: {error}"));
                    return Err(format!("Script: {error}"));
                }
                self.complete(&execution, document);
                return Ok(Some(execution.cursor));
            }
        }
        Ok(None)
    }

    pub(crate) fn apply_preview(&mut self, document: Option<&mut Document>) -> Result<u64, String> {
        if self.job.is_some() {
            return Err("A script is still running".into());
        }
        let preview = self.preview.take().ok_or("No script preview to apply")?;
        if preview.source != self.source || preview.modules != self.modules {
            self.discard_preview("Preview invalidated because the script changed. Preview again.");
            return Err("Script preview is stale".into());
        }
        let Some(document) = document else {
            self.discard_preview(
                "Preview invalidated because the document changed. Preview again.",
            );
            return Err("Script preview is stale".into());
        };
        if let Err(error) = apply_script_execution(document, &preview.execution) {
            self.discard_preview(&format!(
                "Preview could not be applied: {error}. Preview again."
            ));
            return Err(format!("Script: {error}"));
        }
        self.published_owner = Some(preview.owner);
        self.complete(&preview.execution, document);
        Ok(preview.execution.cursor)
    }

    fn complete(&mut self, execution: &ScriptExecution, document: &Document) {
        if let Some(owner) = &mut self.published_owner {
            owner.revision = document.revision();
            owner.source_generation = document.source_generation();
        }
        self.published = execution.results.clone();
        self.structure = execution.structure.clone();
        self.reveal_results = self.published.iter().any(is_composite_result);
        self.reveal_structure = !self.reveal_results && !self.structure.is_empty();
        self.variables = execution.variables.clone();
        self.values = execution.values.clone();
        self.types = execution.types.clone();
        let summary = format!(
            "Completed {} statements · {} bytes changed · {} results published",
            execution.statements,
            execution.bytes_changed,
            self.published.len()
        );
        self.output = execution_output(execution, &summary);
    }

    fn discard_preview(&mut self, message: &str) {
        self.failure = None;
        self.reveal_failure = false;
        self.source_jump = None;
        self.preview = None;
        self.reveal_preview = false;
        self.reveal_structure = false;
        self.reveal_results = false;
        self.published.clear();
        self.structure.clear();
        self.published_owner = None;
        self.variables.clear();
        self.values.clear();
        self.types.clear();
        self.output = message.into();
    }
}

fn execution_output(execution: &ScriptExecution, summary: &str) -> String {
    if execution.output.is_empty() {
        summary.into()
    } else {
        format!("{}\n\n{summary}", execution.output)
    }
}

fn is_composite_result(result: &ScriptResult) -> bool {
    matches!(
        result.value,
        freeorbit_core::ScriptResultValue::Value {
            value: freeorbit_core::ScriptValue::Array { .. }
                | freeorbit_core::ScriptValue::Record { .. }
        }
    )
}
