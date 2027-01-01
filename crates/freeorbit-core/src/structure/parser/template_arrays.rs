//! Constant-stride template records, proven using opaque leaves and cached
//! prefix observations. No first-record bytes or checkpoint walks are used.
use super::*;
use crate::{SessionCapabilities, SessionMetadata, TemplateDocument, TemplateValueSource};
use serde::{Deserialize, Serialize};
mod embedded;
mod model;
mod window;
pub use model::*;
use window::Window;

#[derive(Debug)]
pub struct TemplateArrayView {
    descriptor: TemplateArrayDescriptor,
    prefix: StructureAnalysis,
    body: CompiledTemplate,
    captures: Vec<FieldBindings>,
    geometry_alignment: u64,
}

pub fn load_template_array_definition_json(
    json: &str,
) -> Result<TemplateArrayDefinition, TemplateArrayError> {
    if json.len() > MAX_TEMPLATE_ARRAY_DEFINITION_BYTES {
        return Err(invalid("definition exceeds 512 KiB"));
    }
    let definition = serde_json::from_str(json)?;
    compile(&definition)?;
    Ok(definition)
}

fn compile(
    definition: &TemplateArrayDefinition,
) -> Result<(CompiledTemplate, CompiledTemplate), TemplateArrayError> {
    if !super::super::template::fits_serialized_limit(
        definition,
        MAX_TEMPLATE_ARRAY_DEFINITION_BYTES,
    ) {
        return Err(invalid("definition exceeds 512 KiB"));
    }
    if definition.item.at != 0 || !local_item(&definition.item) {
        return Err(invalid(
            "array item requires at 0 and local addressing without pointer fields",
        ));
    }
    let mut prefix = definition.prefix.clone();
    if definition.sequential_prefix {
        let fields = std::mem::take(&mut prefix.fields);
        prefix.fields = vec![TemplateField {
            id: "prefix".into(),
            name: "Sequential prefix".into(),
            at: 0,
            at_from: None,
            description: None,
            presentation: None,
            when: None,
            enum_values: BTreeMap::new(),
            kind: TemplateFieldKind::Sequence { fields },
        }];
    }
    let prefix = crate::compile_template(prefix)?;
    let mut body = definition.prefix.clone();
    body.matchers.clear();
    body.fields = vec![definition.item.clone()];
    let body = crate::compile_template(body)?;
    let mut counter = definition.prefix.clone();
    counter.fields = vec![TemplateField {
        id: "array_count".into(),
        name: "Array count".into(),
        at: 0,
        at_from: None,
        when: None,
        description: None,
        presentation: None,
        enum_values: BTreeMap::new(),
        kind: TemplateFieldKind::PagedArray {
            element: "u8".into(),
            count: definition.count,
            count_from: definition.count_from.clone(),
            stride: 0,
        },
    }];
    crate::compile_template(counter)?;
    Ok((prefix, body))
}

fn local_item(field: &TemplateField) -> bool {
    if field.at_from.is_some() {
        return false;
    }
    match field.kind.layout() {
        TemplateFieldKind::Conditional {
            then, otherwise, ..
        } => local_item(then) && otherwise.as_deref().is_none_or(local_item),
        TemplateFieldKind::Seek { .. }
        | TemplateFieldKind::Assign { .. }
        | TemplateFieldKind::Loop { .. } => false,
        TemplateFieldKind::Struct { fields, .. } | TemplateFieldKind::Sequence { fields } => {
            fields.iter().all(local_item)
        }
        TemplateFieldKind::Switch { cases, default, .. } => cases
            .iter()
            .flat_map(|case| &case.fields)
            .chain(default)
            .all(local_item),
        TemplateFieldKind::Repeat { item, .. }
        | TemplateFieldKind::RepeatRecords { item, .. }
        | TemplateFieldKind::RepeatUntil { item, .. }
        | TemplateFieldKind::CountedRepeat { item, .. }
        | TemplateFieldKind::BitmaskRepeat { item, .. } => local_item(item),
        // Source `use` nodes are checked again after expansion below.
        _ => true,
    }
}

impl TemplateArrayView {
    pub fn open(
        view: &dyn ByteView,
        definition: &TemplateArrayDefinition,
        cancel: Option<&AtomicBool>,
    ) -> Result<Self, TemplateArrayError> {
        let binding = AnalysisDocumentBinding::capture(view);
        check(view, binding, cancel)?;
        let (prefix, body) = compile(definition)?;
        if !body.fields.iter().all(local_item) {
            return Err(invalid(
                "array item contains a pointer after definition expansion",
            ));
        }
        let checked = Window {
            view,
            start: 0,
            end: view.len(),
        };
        let control = Some(ParseControl {
            binding,
            cancellation: cancel,
            debugger: None,
        });
        let mut parser = Parser::new(
            &checked,
            ParseLimits {
                max_total_read: MAX_TEMPLATE_ARRAY_READ_BYTES,
                ..Default::default()
            },
            Some(MAX_TEMPLATE_ARRAY_PREFIX_BYTES),
            control,
            None,
        );
        let (fields, mut captures) = parser.parse_fields(&prefix.fields, 0, "", 1);
        let cursor = parser.completed_cursor;
        if definition.sequential_prefix {
            captures = match captures.remove("prefix").flatten() {
                Some(FieldBinding::Members(values)) => values,
                _ => {
                    return Err(invalid(
                        "sequential prefix did not produce a complete lexical scope",
                    ));
                }
            };
        }
        let prefix_bytes_read = parser.total_read;
        let (prefix, exhausted) = finish_analysis(parser, fields, &prefix)?;
        if exhausted || prefix.status != FieldStatus::Complete {
            return Err(invalid("array prefix must finish within its parse budgets"));
        }
        let default_offset = if definition.sequential_prefix {
            cursor.ok_or_else(|| invalid("sequential prefix has no final cursor"))?
        } else {
            prefix
                .fields
                .iter()
                .map(|field| field.offset.saturating_add(field.size))
                .max()
                .unwrap_or(0)
        };
        let offset = definition.offset.unwrap_or(default_offset);
        if offset > view.len() {
            return Err(invalid("array offset is outside the document"));
        }
        Self::prove(
            view,
            body,
            prefix,
            vec![captures],
            offset,
            definition.count,
            definition.count_from.as_ref(),
            0,
            prefix_bytes_read,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prove(
        view: &dyn ByteView,
        body: CompiledTemplate,
        prefix: StructureAnalysis,
        captures: Vec<FieldBindings>,
        offset: u64,
        maximum: u64,
        count_from: Option<&TemplateValueSource>,
        base: u64,
        prefix_bytes_read: u64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Self, TemplateArrayError> {
        let binding = AnalysisDocumentBinding::capture(view);
        check(view, binding, cancel)?;
        let checked = Window {
            view,
            start: 0,
            end: view.len(),
        };
        let control = Some(ParseControl {
            binding,
            cancellation: cancel,
            debugger: None,
        });
        let mut probe = Parser::new(
            &checked,
            ParseLimits {
                max_nodes: MAX_TEMPLATE_ARRAY_PAGE_NODES,
                max_total_read: 0,
                ..Default::default()
            },
            Some(MAX_TEMPLATE_ARRAY_PAGE_BYTES),
            control,
            None,
        );
        probe.scalar_scopes = captures.clone();
        probe.expression_cursor = offset;
        let (count, status) =
            probe.resolve_bounded_scalar(maximum, count_from, base, "items", "array count");
        if status != FieldStatus::Complete {
            return Err(invalid(
                "array count requires cached prefix fields or metadata",
            ));
        }
        // Raw count reads are intentionally not accepted: the prefix must own
        // all observations before a metadata-only declaration is opened.
        let (stride, nodes) = if count == 0 {
            (0, 0)
        } else {
            probe.geometry = true;
            let mut observed = None;
            let field = probe.parse_field_at_path(
                &body.fields[0],
                offset,
                "",
                1,
                "items[0]".into(),
                &mut observed,
            );
            probe.stopped();
            if let Some(error) = probe.fatal.take() {
                return Err(error.into());
            }
            let Some(field) = field.filter(|f| f.status == FieldStatus::Complete) else {
                return Err(invalid(
                    "record stride requires item data or exceeds geometry limits",
                ));
            };
            if probe.had_error
                || probe.waiting_for_extent
                || field.size == 0
                || count > 1 && field.size % probe.geometry_alignment != 0
            {
                return Err(invalid(
                    "record stride is zero, data-dependent or alignment-dependent",
                ));
            }
            (field.size, probe.nodes)
        };
        let byte_len = stride
            .checked_mul(count)
            .filter(|size| {
                offset
                    .checked_add(*size)
                    .is_some_and(|end| end <= view.len())
            })
            .ok_or_else(|| invalid("array range is outside the document or overflows"))?;
        check(view, binding, cancel)?;
        Ok(Self {
            geometry_alignment: probe.geometry_alignment,
            descriptor: TemplateArrayDescriptor {
                binding,
                offset,
                count,
                stride,
                byte_len,
                nodes_per_item: nodes,
                prefix_bytes_read,
            },
            prefix,
            body,
            captures,
        })
    }

    pub fn descriptor(&self) -> &TemplateArrayDescriptor {
        &self.descriptor
    }
    pub fn prefix(&self) -> &StructureAnalysis {
        &self.prefix
    }

    pub fn read(
        &self,
        view: &dyn ByteView,
        request: &TemplateArrayReadRequest,
        path: &str,
        cancel: Option<&AtomicBool>,
    ) -> Result<TemplateArrayRead, TemplateArrayError> {
        check(view, self.descriptor.binding, cancel)?;
        if request.binding != self.descriptor.binding
            || request.start > self.descriptor.count
            || !(1..=MAX_TEMPLATE_ARRAY_PAGE_ITEMS).contains(&request.page_size)
            || path.is_empty()
            || path.len() > 8192
        {
            return Err(TemplateArrayError::InvalidRequest(
                "invalid binding, page position, size or field path".into(),
            ));
        }
        let remaining = self.descriptor.count - request.start;
        let fit = MAX_TEMPLATE_ARRAY_PAGE_NODES
            .checked_div(self.descriptor.nodes_per_item)
            .unwrap_or(0) as usize;
        let count = remaining.min(request.page_size.min(fit) as u64);
        if remaining != 0 && count == 0 {
            return Err(invalid("one record exceeds the page node budget"));
        }
        let page_view = Window {
            view,
            start: self.descriptor.offset + request.start * self.descriptor.stride,
            end: self.descriptor.offset + (request.start + count) * self.descriptor.stride,
        };
        let mut parser = Parser::new(
            &page_view,
            ParseLimits {
                max_nodes: MAX_TEMPLATE_ARRAY_PAGE_NODES,
                max_total_read: MAX_TEMPLATE_ARRAY_READ_BYTES,
                ..Default::default()
            },
            Some(MAX_TEMPLATE_ARRAY_PAGE_BYTES),
            Some(ParseControl {
                binding: self.descriptor.binding,
                cancellation: cancel,
                debugger: None,
            }),
            None,
        );
        parser.scalar_scopes = self.captures.clone();
        let mut fields = Vec::new();
        for index in request.start..request.start + count {
            let offset = self.descriptor.offset + index * self.descriptor.stride;
            let end = offset + self.descriptor.stride;
            parser.array_window = (offset, end);
            parser.read_window = Some((offset, end));
            let mut observed = None;
            let field = parser.parse_field_at_path(
                &self.body.fields[0],
                offset,
                path,
                1,
                format!("{path}[{index}]"),
                &mut observed,
            );
            parser.stopped();
            if let Some(error) = parser.fatal.take() {
                return Err(error.into());
            }
            let Some(mut field) = field.filter(|f| {
                f.status == FieldStatus::Complete
                    && f.offset == offset
                    && f.size == self.descriptor.stride
            }) else {
                return Err(TemplateArrayError::Item {
                    index,
                    message: parser.diagnostics.last().map_or(
                        "record extent/status differs from the proven layout".into(),
                        |d| d.message.chars().take(1024).collect(),
                    ),
                });
            };
            if parser.had_error {
                return Err(TemplateArrayError::Item {
                    index,
                    message: "record parsing failed".into(),
                });
            }
            field.name = format!("[{index}]");
            fields.push(field);
        }
        let bytes_read = parser.total_read;
        let (analysis, exhausted) = finish_analysis(parser, fields, &self.body)?;
        if exhausted || analysis.status != FieldStatus::Complete {
            return Err(invalid("page exceeded its result budget"));
        }
        let next = request.start + count;
        let result = TemplateArrayRead {
            array: self.descriptor.clone(),
            start: request.start,
            next_start: (next < self.descriptor.count).then_some(next),
            fields: analysis.fields,
            diagnostics: analysis.diagnostics,
            paged_arrays: analysis.paged_arrays,
            layout_arrays: analysis.layout_arrays,
            record_arrays: analysis.record_arrays,
            bytes_read,
        };
        if !super::super::template::fits_serialized_limit(&result, MAX_TEMPLATE_ARRAY_PAGE_BYTES) {
            return Err(invalid("serialized page exceeds 64 KiB"));
        }
        check(view, self.descriptor.binding, cancel)?;
        Ok(result)
    }
}

pub fn execute_template_array_read(
    view: &dyn ByteView,
    session: &SessionMetadata,
    array: &TemplateArrayView,
    request: &TemplateArrayReadRequest,
    path: &str,
    cancel: Option<&AtomicBool>,
) -> Result<TemplateArrayRead, TemplateArrayError> {
    if !session.capabilities.contains(SessionCapabilities::READ) {
        return Err(TemplateArrayError::ReadDenied);
    }
    if session.source_generation != array.descriptor.binding.source_generation {
        return Err(TemplateArrayError::Stale);
    }
    array.read(view, request, path, cancel)
}

fn check(
    view: &dyn ByteView,
    binding: AnalysisDocumentBinding,
    cancel: Option<&AtomicBool>,
) -> Result<(), TemplateArrayError> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(TemplateArrayError::Cancelled);
    }
    if !binding.is_current(view) {
        return Err(TemplateArrayError::Stale);
    }
    Ok(())
}
fn invalid(message: &str) -> TemplateArrayError {
    TemplateArrayError::InvalidDefinition(message.into())
}
