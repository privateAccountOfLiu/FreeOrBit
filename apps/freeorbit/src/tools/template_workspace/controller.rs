use super::*;
use crate::tools::debug_transport;
use freeorbit_core::{
    CancellationPolicy, Document, DocumentSnapshot, JobEvent, JobKind, JobManager,
    MAX_TEMPLATE_BREAKPOINTS, MAX_TEMPLATE_JSON_BYTES, ParseLimits, TemplateDebugControl,
    TemplateDebugOptions, TemplateParseRequest, debug_document_with_template_request,
    load_template_json, parse_document_with_template_request_cancellable,
};

pub(crate) const PREVIEW_LIMITS: ParseLimits = ParseLimits {
    max_depth: 16,
    max_nodes: 256,
    max_field_bytes: 64 * 1024,
    max_total_read: 256 * 1024,
    max_repeat: 256,
};

impl TemplateWorkspace {
    pub(crate) fn set_debug_configuration(&mut self, breakpoints: &str, pause_on_entry: bool) {
        self.breakpoints = breakpoints.into();
        self.pause_on_entry = pause_on_entry;
    }
    pub(crate) fn owner(&self) -> Option<JobOwner> {
        self.target.as_ref().map(|target| target.owner)
    }
    pub(crate) fn source(&self) -> Option<&str> {
        self.target.as_ref().map(|target| target.source.as_str())
    }
    pub(crate) fn running(&self) -> bool {
        self.task.running()
    }
    pub(crate) fn debug_paused(&self) -> bool {
        self.running() && self.state.is_some()
    }
    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event)
    }
    pub(crate) fn matches(&self, document: &Document, source: Option<&str>) -> bool {
        self.target.as_ref().is_some_and(|target| {
            target.binding.is_current(document) && source == Some(target.source.as_str())
        })
    }

    pub(crate) fn open(
        &mut self,
        jobs: &JobManager,
        document: &dyn freeorbit_core::ByteView,
        owner: JobOwner,
        source: String,
    ) {
        self.cancel(jobs);
        self.target = Some(Target {
            owner,
            binding: AnalysisDocumentBinding::capture(document),
            source,
        });
        self.visible = true;
        self.reveal = true;
        self.message = None;
    }

    pub(crate) fn submit(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        source: String,
        debug: bool,
    ) -> Result<(), String> {
        if source.len() > MAX_TEMPLATE_JSON_BYTES {
            return Err("Template JSON exceeds 1 MiB".into());
        }
        let options = if debug {
            Some(parse_breakpoints(&self.breakpoints, self.pause_on_entry)?)
        } else {
            None
        };
        let target = Target {
            owner,
            binding: AnalysisDocumentBinding::capture(&snapshot),
            source: source.clone(),
        };
        let (client, worker) = debug_transport::channel();
        self.task.submit(
            jobs,
            JobKind::Structure,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                if context.is_cancelled() {
                    return Err("Template execution cancelled".into());
                }
                let template = load_template_json(&source).map_err(|error| error.to_string())?;
                let request = TemplateParseRequest {
                    template: template.document().clone(),
                    limits: PREVIEW_LIMITS,
                };
                let result = if let Some(options) = options {
                    let mut pause = |state| {
                        worker
                            .suspend(state, &context)
                            .map_err(|()| freeorbit_core::TemplateError::Cancelled)
                    };
                    debug_document_with_template_request(
                        &snapshot,
                        &request,
                        Some(context.cancellation()),
                        TemplateDebugControl {
                            options: &options,
                            pause_requested: Some(worker.pause_flag()),
                            on_pause: &mut pause,
                        },
                    )
                } else {
                    parse_document_with_template_request_cancellable(
                        &snapshot,
                        &request,
                        Some(context.cancellation()),
                    )
                };
                result
                    .map(|analysis| DraftResult(TemplatePreview { template, analysis }))
                    .map_err(|error| error.to_string())
            },
        )?;
        self.target = Some(target.clone());
        self.run = Some(Run {
            target,
            transport: debug.then_some(client),
        });
        self.state = None;
        self.message = Some(WorkspaceNotice::Running);
        if debug {
            self.visible = true;
            self.reveal = true;
        }
        Ok(())
    }

    pub(crate) fn cancel(&mut self, jobs: &JobManager) {
        self.task.retire(jobs);
        self.run = None;
        self.state = None;
        self.message = Some(WorkspaceNotice::Stopped);
    }

    pub(crate) fn poll(&mut self) {
        if let Some(run) = &self.run
            && let Some(client) = &run.transport
            && let Some(state) = client.poll()
        {
            self.state = Some(state);
            self.reveal = true;
        }
    }

    pub(crate) fn resume(&mut self, command: TemplateDebugCommand) -> Result<(), String> {
        if self.state.is_none() {
            return Err("Template debugger is not paused".into());
        }
        let client = self
            .run
            .as_ref()
            .and_then(|run| run.transport.as_ref())
            .ok_or("Template debugger is not running")?;
        client.send(command)?;
        self.state = None;
        Ok(())
    }

    pub(crate) fn request_pause(&self) -> Result<(), String> {
        let client = self
            .run
            .as_ref()
            .and_then(|run| run.transport.as_ref())
            .ok_or("Template debugger is not running")?;
        client.request_pause();
        Ok(())
    }

    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        current: bool,
    ) -> Option<TemplateCompletion> {
        let terminal = event.is_terminal() && self.task.owns_active(&event);
        let result = self.task.receive(event, current);
        if !terminal {
            return None;
        }
        let run = self.run.take()?;
        self.state = None;
        let preview = match result {
            Ok(Some((_, DraftResult(preview)))) => Ok(preview),
            Ok(None) => Err("Template execution cancelled; no preview installed".into()),
            Err(error) => Err(error),
        };
        self.message = Some(match &preview {
            Ok(_) => WorkspaceNotice::Finished,
            Err(error) => WorkspaceNotice::Error(error.clone()),
        });
        Some(TemplateCompletion {
            owner: run.target.owner,
            source: run.target.source,
            preview,
        })
    }
}

fn parse_breakpoints(text: &str, pause_on_entry: bool) -> Result<TemplateDebugOptions, String> {
    if text.len() > 16 * 1024 {
        return Err("Breakpoint list exceeds 16 KiB".into());
    }
    let breakpoints: Vec<_> = text
        .split([',', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if breakpoints.len() > MAX_TEMPLATE_BREAKPOINTS {
        return Err("At most 64 field-path breakpoints are allowed".into());
    }
    Ok(TemplateDebugOptions {
        breakpoints,
        pause_on_entry,
    })
}
