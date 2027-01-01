//! Background page ownership without sidebar, tab-vector or application access.
use super::task::TaskSlot;
use freeorbit_core::{
    CancellationPolicy, DocumentSnapshot, JobEvent, JobKind, JobManager, JobOwner,
    read_packed_array_field_page,
};
mod model;
mod worker;
pub(crate) use model::{
    LayoutContinuation, LayoutIndex, LoadedPage, PageArray, PageChildren, PageRequest,
};

/// A draft has its own lifetime even when its JSON matches an installed template.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum PageDestination {
    #[default]
    Installed,
    Draft(u64),
}

pub(crate) struct StructurePageRequest {
    pub destination: PageDestination,
    pub path: String,
    pub generation: u64,
    pub page: PageRequest,
}

#[derive(Clone)]
pub(crate) struct PageTarget {
    pub destination: PageDestination,
    pub owner: JobOwner,
    pub path: String,
    pub generation: u64,
    pub ticket: u64,
    pub array: PageArray,
    pub start: u64,
    pub page_size: usize,
}

pub(crate) struct PageCompletion {
    pub target: PageTarget,
    pub result: Result<LoadedPage, String>,
}

#[derive(Default)]
pub(crate) struct StructurePages {
    task: TaskSlot<LoadedPage>,
    pending: Option<PageTarget>,
    serial: u64,
}

impl StructurePages {
    pub(crate) fn cancel(&self, jobs: &JobManager, target: &PageTarget) {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.ticket == target.ticket)
        {
            self.task.request_cancel(jobs);
        }
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event)
    }

    pub(crate) fn submit(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        request: StructurePageRequest,
        array: PageArray,
    ) -> Result<(PageTarget, Option<PageTarget>), String> {
        if !request.page.binding().is_current(&snapshot) {
            return Err("Array source changed; reopen the page".into());
        }
        let path = request.path.clone();
        let (start, page_size) = request.page.position();
        self.task.submit(
            jobs,
            JobKind::Structure,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| worker::read(&snapshot, request.page, &path, context.cancellation()),
        )?;
        self.serial = self.serial.wrapping_add(1);
        let target = PageTarget {
            destination: request.destination,
            owner,
            path: request.path,
            generation: request.generation,
            ticket: self.serial,
            array,
            start,
            page_size,
        };
        let previous = self.pending.replace(target.clone());
        Ok((target, previous))
    }

    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        current: bool,
    ) -> Option<PageCompletion> {
        let terminal = event.is_terminal() && self.task.owns_active(&event);
        let result = self.task.receive(event, current);
        if !terminal {
            return None;
        }
        let target = self.pending.take()?;
        let result = match result {
            Ok(Some((_, page))) => Ok(page),
            Ok(None) => Err("Array page read cancelled".into()),
            Err(error) => Err(error),
        };
        Some(PageCompletion { target, result })
    }
}
