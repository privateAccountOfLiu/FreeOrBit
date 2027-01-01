//! Desktop suspension adapter. Bounded channels bridge the UI and one job
//! worker; no native handle or mutable document crosses this boundary.

use crate::tools::debug_transport::{self, DebugClient};

use freeorbit_core::{
    Document, DocumentSnapshot, JobId, JobKind, JobManager, JobOwner, MAX_SCRIPT_BREAKPOINTS,
    ScriptDebugCommand, ScriptDebugControl, ScriptDebugOptions, ScriptDebugState,
    ScriptDocumentBinding, ScriptEnvironment, ScriptError, ScriptRequest,
    debug_script_with_progress_in_environment,
};

pub(super) struct DebugRun {
    pub owner: JobOwner,
    binding: ScriptDocumentBinding,
    transport: DebugClient<ScriptDebugCommand, ScriptDebugState>,
    pub state: Option<ScriptDebugState>,
}

impl DebugRun {
    pub fn matches(&self, document: &Document) -> bool {
        self.binding == ScriptDocumentBinding::capture(document)
    }

    pub fn poll(&mut self) -> Option<&ScriptDebugState> {
        if let Some(state) = self.transport.poll() {
            self.state = Some(state);
            self.state.as_ref()
        } else {
            None
        }
    }

    pub fn resume(&mut self, command: ScriptDebugCommand) -> Result<(), String> {
        if self.state.is_none() {
            return Err("The debugger is not paused".into());
        }
        self.transport.send(command)?;
        self.state = None;
        Ok(())
    }

    pub fn request_pause(&self) {
        self.transport.request_pause();
    }

    pub fn pause_requested(&self) -> bool {
        self.transport.pause_requested()
    }
}

pub(super) fn parse_breakpoints(text: &str) -> Result<ScriptDebugOptions, String> {
    if text.len() > 1024 {
        return Err("Breakpoint list exceeds 1 KiB".into());
    }
    if text.trim().is_empty() {
        return Ok(ScriptDebugOptions::default());
    }
    let mut breakpoints = Vec::new();
    let mut module_breakpoints = std::collections::BTreeMap::<String, Vec<usize>>::new();
    for (count, part) in text.split(',').enumerate() {
        if count == MAX_SCRIPT_BREAKPOINTS {
            return Err(format!(
                "At most {MAX_SCRIPT_BREAKPOINTS} breakpoints are allowed"
            ));
        }
        let part = part.trim();
        let (module, line) = part
            .rsplit_once(':')
            .map_or((None, part), |(module, line)| (Some(module), line));
        let line = line
            .parse::<usize>()
            .ok()
            .filter(|line| *line > 0)
            .ok_or("Breakpoints must be positive line numbers separated by commas")?;
        if let Some(module) = module {
            freeorbit_core::validate_script_module_path(module)?;
            module_breakpoints
                .entry(module.into())
                .or_default()
                .push(line);
        } else {
            breakpoints.push(line);
        }
    }
    Ok(ScriptDebugOptions {
        breakpoints,
        module_breakpoints,
        ..Default::default()
    })
}

pub(super) fn submit(
    jobs: &mut JobManager,
    snapshot: DocumentSnapshot,
    owner: JobOwner,
    environment: ScriptEnvironment,
    request: ScriptRequest,
    options: ScriptDebugOptions,
) -> Result<(JobId, DebugRun), String> {
    let binding = ScriptDocumentBinding::capture(&snapshot);
    let (transport, worker) = debug_transport::channel();
    let id = jobs
        .submit(JobKind::Script, owner, move |context| {
            let mut pause = |state: ScriptDebugState| {
                worker
                    .suspend(state, &context)
                    .map_err(|()| ScriptError::Cancelled)
            };
            let result = debug_script_with_progress_in_environment(
                &snapshot,
                &request,
                &environment,
                Some(context.cancellation()),
                ScriptDebugControl {
                    options: &options,
                    pause_requested: Some(worker.pause_flag()),
                    on_pause: &mut pause,
                },
                |completed, total| {
                    context.progress(
                        completed as u64,
                        Some(total as u64),
                        Some("Debugging script".into()),
                    )
                },
            );
            super::diagnostics::task_result(binding, result)
        })
        .map_err(|error| format!("Script: {error}"))?;
    Ok((
        id,
        DebugRun {
            owner,
            binding,
            transport,
            state: None,
        },
    ))
}
