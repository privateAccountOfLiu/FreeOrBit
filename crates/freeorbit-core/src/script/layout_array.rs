//! Variable-size executable layouts with host-owned, version-bound checkpoints.
//! No inferred stride, serialized resume authority, retained source bytes or edits.
use super::{ScriptError, ScriptLimits, ScriptValue, modules, program};
use crate::{AnalysisDocumentBinding, ByteView, SessionCapabilities, SessionMetadata};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
mod checkpoints;
pub(super) mod execution;
mod model;
use checkpoints::{Boundary, CarriedState, Checkpoints};
use model::invalid;
pub use model::*;
static NEXT_LAYOUT_ARRAY_ID: AtomicU64 = AtomicU64::new(1);

pub struct LayoutArrayView {
    index: RecordIndex,
    source: execution::PreparedSource,
    arguments: Vec<ScriptValue>,
    index_argument: bool,
    template_extent_key: Option<[u8; 32]>,
}

/// Shared verified-boundary engine for host pages and script-local reads.
pub(super) struct RecordIndex {
    descriptor: LayoutArrayDescriptor,
    end: u64,
    // Validated boundaries only. Never accepted from a request/serialized DTO.
    checkpoints: Checkpoints,
}

pub fn load_layout_array_definition_json(
    json: &str,
) -> Result<LayoutArrayDefinition, LayoutArrayError> {
    if json.len() > MAX_LAYOUT_ARRAY_DEFINITION_JSON_BYTES {
        return invalid("definition JSON exceeds 512 KiB");
    }
    let definition: LayoutArrayDefinition = serde_json::from_str(json)?;
    // Compile metadata only. Byte bounds are checked when the host opens a view.
    execution::prepare(&definition)?;
    Ok(definition)
}

impl LayoutArrayView {
    /// Metadata-only open. The declaration count does not validate unread items.
    /// A trusted host supplies an already authorized view; transports should use
    /// execute_layout_array_read for the read-capability gate on each operation.
    pub fn open(
        view: &impl ByteView,
        definition: &LayoutArrayDefinition,
    ) -> Result<Self, LayoutArrayError> {
        Self::open_bounded(view, definition, None)
    }

    /// Opens a template declaration with its containing-range read fence.
    pub fn open_declaration(
        view: &impl ByteView,
        declaration: &crate::LayoutArrayDeclaration,
    ) -> Result<Self, LayoutArrayError> {
        if !declaration.binding.is_current(view) {
            return Err(LayoutArrayError::Stale);
        }
        let mut index = Self::open_bounded(view, &declaration.definition, declaration.read_end)?;
        if index.descriptor().binding != declaration.binding {
            return Err(LayoutArrayError::Stale);
        }
        if declaration.deferred && declaration.definition.byte_len.is_none() {
            index.template_extent_key = Some(crate::structure::extent_key(declaration)?);
        }
        Ok(index)
    }

    fn open_bounded(
        view: &impl ByteView,
        definition: &LayoutArrayDefinition,
        read_end: Option<u64>,
    ) -> Result<Self, LayoutArrayError> {
        let binding = AnalysisDocumentBinding::capture(view);
        if !binding.is_current(view) {
            return Err(LayoutArrayError::Stale);
        }
        let read_end = read_end.unwrap_or(binding.length).min(binding.length);
        if definition.offset > read_end {
            return invalid("array offset is outside the view");
        }
        let end = match definition.byte_len {
            Some(len) => definition
                .offset
                .checked_add(len)
                .filter(|end| *end <= read_end)
                .ok_or_else(|| {
                    LayoutArrayError::InvalidRequest(
                        "array storage is outside the view or overflows".into(),
                    )
                })?,
            None => read_end,
        };
        let source = execution::prepare(definition)?;
        let state = definition
            .carry
            .as_ref()
            .map(|carry| CarriedState::new(carry.initial.clone()))
            .transpose()
            .map_err(LayoutArrayError::InvalidRequest)?;
        if !binding.is_current(view) {
            return Err(LayoutArrayError::Stale);
        }
        Ok(Self {
            index: RecordIndex::new(
                binding,
                definition.layout.clone(),
                definition.offset,
                definition.count,
                definition.byte_len,
                end,
                state,
            ),
            source,
            arguments: definition.arguments.clone(),
            index_argument: definition.index_argument,
            template_extent_key: None,
        })
    }
    pub fn descriptor(&self) -> &LayoutArrayDescriptor {
        self.index.descriptor()
    }
    pub fn checkpoint_count(&self) -> usize {
        self.index.checkpoints.len()
    }
    /// Bounded retained state charge, not serialized resume data.
    pub fn checkpoint_state_bytes(&self) -> usize {
        self.index.checkpoints.bytes()
    }
    /// Unknown until every preceding record boundary has actually been parsed.
    pub fn indexed_byte_len(&self) -> Option<u64> {
        self.index.indexed_byte_len()
    }
    pub(crate) fn template_extent(&self) -> Option<([u8; 32], AnalysisDocumentBinding, u64)> {
        Some((
            self.template_extent_key?,
            self.descriptor().binding,
            self.indexed_byte_len()?,
        ))
    }

    /// Bounded work with an explicit seeking/partial-page outcome. Repeat a
    /// Seeking request unchanged; for partial pages consume items then next_start.
    /// Failures/cancellation never publish partial items or checkpoint mutations.
    pub fn read(
        &mut self,
        view: &impl ByteView,
        request: &LayoutArrayReadRequest,
        cancel: Option<&AtomicBool>,
    ) -> Result<LayoutArrayRead, LayoutArrayError> {
        self.index.validate(view, request, cancel)?;
        let program = self.source.compile()?;
        self.index
            .read_with(view, request, cancel, |bounds, carry, remaining| {
                let mut attempt = execution::item(
                    view,
                    &program,
                    execution::RecordArguments {
                        fixed: &self.arguments,
                        index_argument: self.index_argument,
                        carry,
                    },
                    bounds,
                    remaining,
                    cancel,
                );
                attempt.result = attempt.result.map_err(|error| self.source.error(error));
                attempt
            })
    }
}

impl RecordIndex {
    fn new(
        binding: AnalysisDocumentBinding,
        layout: String,
        offset: u64,
        count: u64,
        byte_len: Option<u64>,
        end: u64,
        state: Option<CarriedState>,
    ) -> Self {
        Self {
            descriptor: LayoutArrayDescriptor {
                index_id: NEXT_LAYOUT_ARRAY_ID.fetch_add(1, Ordering::Relaxed),
                binding,
                layout,
                offset,
                count,
                byte_len,
            },
            end,
            checkpoints: Checkpoints::new(Boundary { offset, state }),
        }
    }

    pub(super) fn local(
        binding: AnalysisDocumentBinding,
        layout: String,
        offset: u64,
        count: u64,
        end: u64,
    ) -> Self {
        Self::new(binding, layout, offset, count, None, end, None)
    }

    pub(super) fn descriptor(&self) -> &LayoutArrayDescriptor {
        &self.descriptor
    }

    pub(super) fn indexed_byte_len(&self) -> Option<u64> {
        self.checkpoints
            .offset(self.descriptor.count)
            .map(|end| end - self.descriptor.offset)
    }

    pub(super) fn reset_local(&mut self) {
        self.checkpoints = Checkpoints::new(Boundary {
            offset: self.descriptor.offset,
            state: None,
        });
    }

    fn check(
        &self,
        view: &impl ByteView,
        cancel: Option<&AtomicBool>,
    ) -> Result<(), LayoutArrayError> {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(LayoutArrayError::Cancelled);
        }
        if !self.descriptor.binding.is_current(view) {
            return Err(LayoutArrayError::Stale);
        }
        Ok(())
    }

    fn validate(
        &self,
        view: &impl ByteView,
        request: &LayoutArrayReadRequest,
        cancel: Option<&AtomicBool>,
    ) -> Result<LayoutArrayBudget, LayoutArrayError> {
        self.check(view, cancel)?;
        if request.binding != self.descriptor.binding {
            return Err(LayoutArrayError::Stale);
        }
        if request.index_id != self.descriptor.index_id {
            return Err(LayoutArrayError::TargetChanged);
        }
        if request.start > self.descriptor.count
            || !(1..=MAX_LAYOUT_ARRAY_PAGE_ITEMS).contains(&request.page_size)
        {
            return invalid("start exceeds count or page_size is outside 1..=128");
        }
        request.budget.bounded()
    }

    pub(super) fn read_with(
        &mut self,
        view: &impl ByteView,
        request: &LayoutArrayReadRequest,
        cancel: Option<&AtomicBool>,
        mut item: impl FnMut(
            execution::RecordBounds,
            Option<&ScriptValue>,
            ScriptLimits,
        ) -> execution::Attempt,
    ) -> Result<LayoutArrayRead, LayoutArrayError> {
        let budget = self.validate(view, request, cancel)?;
        let (index, mut boundary) = self.checkpoints.nearest(request.start);
        let mut position = LayoutArrayPosition {
            index,
            offset: boundary.offset,
        };
        let mut checkpoints = self.checkpoints.clone();
        let mut items = Vec::new();
        let mut records_scanned = 0;
        let mut attempts = 0;
        let mut statements = 0;
        let mut bytes_read = 0;
        let mut nodes = 0;
        // Reserve descriptor/stats/array punctuation, including a maximally
        // qualified layout name. Check the entire response before publication.
        let mut retained = 4096;
        while position.index < self.descriptor.count && items.len() < request.page_size {
            self.check(view, cancel)?;
            if position.index == request.start {
                checkpoints.insert(position.index, boundary.clone());
            }
            if attempts == budget.records || statements == budget.statements {
                break;
            }
            let remaining = ScriptLimits {
                source_bytes: ScriptLimits::default().source_bytes,
                statements: budget.statements - statements,
                bytes_accessed: budget.bytes_read - bytes_read,
                output_bytes: MAX_LAYOUT_ARRAY_PAGE_BYTES,
            };
            let attempt = item(
                execution::RecordBounds {
                    position,
                    end: self.end,
                },
                boundary.state.as_ref().map(CarriedState::value),
                remaining,
            );
            attempts += 1;
            bytes_read += attempt.bytes_read;
            statements += attempt.statements;
            let (item, state) = match attempt.result {
                Ok(item) => item,
                Err(error) if records_scanned > 0 && execution::is_budget_error(&error) => break,
                Err(error) => {
                    self.check(view, cancel)?;
                    return Err(LayoutArrayError::Item {
                        index: position.index,
                        error,
                    });
                }
            };
            self.check(view, cancel)?;
            let end = item
                .offset
                .checked_add(item.size)
                .filter(|end| *end <= self.end)
                .ok_or_else(|| {
                    LayoutArrayError::InvalidRequest(
                        "record extent is outside the array storage".into(),
                    )
                })?;
            if position.index >= request.start {
                let item_nodes = execution::field_nodes(&item.field);
                let item_bytes = execution::retained_bytes(&item)?;
                if nodes + item_nodes > MAX_LAYOUT_ARRAY_PAGE_NODES
                    || retained + item_bytes > MAX_LAYOUT_ARRAY_PAGE_BYTES
                {
                    if items.is_empty() {
                        return invalid("one layout record exceeds the page result budget");
                    }
                    break;
                }
                nodes += item_nodes;
                retained += item_bytes;
                items.push(item);
            }
            position = LayoutArrayPosition {
                index: position.index + 1,
                offset: end,
            };
            boundary = Boundary { offset: end, state };
            records_scanned += 1;
            if position.index.is_multiple_of(64) {
                checkpoints.insert(position.index, boundary.clone());
            }
        }
        self.check(view, cancel)?;
        checkpoints.insert(position.index, boundary);
        checkpoints.trim(self.descriptor.count, position.index);
        let state = if position.index == self.descriptor.count {
            LayoutArrayReadState::ArrayEnd
        } else if items.is_empty() {
            LayoutArrayReadState::Seeking
        } else if items.len() == request.page_size {
            LayoutArrayReadState::PageFull
        } else {
            LayoutArrayReadState::BudgetExhausted
        };
        let next_start =
            (!items.is_empty() && position.index < self.descriptor.count).then_some(position.index);
        let result = LayoutArrayRead {
            array: self.descriptor.clone(),
            requested_start: request.start,
            state,
            position,
            items,
            next_start,
            records_scanned,
            statements,
            bytes_read,
        };
        if serde_json::to_vec(&result)?.len() > MAX_LAYOUT_ARRAY_PAGE_BYTES {
            return invalid("page response exceeds 64 KiB");
        }
        self.check(view, cancel)?;
        self.checkpoints = checkpoints;
        Ok(result)
    }
}

/// A host retains the index object and selects the source. A client can request
/// bounded work, but cannot import offsets/checkpoints or acquire edit rights.
pub fn execute_layout_array_read(
    view: &impl ByteView,
    session: &SessionMetadata,
    index: &mut LayoutArrayView,
    request: &LayoutArrayReadRequest,
    cancel: Option<&AtomicBool>,
) -> Result<LayoutArrayRead, LayoutArrayError> {
    if !session.capabilities.contains(SessionCapabilities::READ) {
        return Err(LayoutArrayError::ReadDenied);
    }
    index.read(view, request, cancel)
}
