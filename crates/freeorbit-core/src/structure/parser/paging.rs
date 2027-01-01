//! Metadata-only array declarations. No element decoding or native source access.
use super::*;
use crate::PackedArrayDescriptor;

impl Parser<'_> {
    pub(super) fn in_read_window(&self, offset: u64, size: u64) -> bool {
        self.read_window.is_none_or(|(start, end)| {
            offset >= start && offset.checked_add(size).is_some_and(|next| next <= end)
        })
    }

    pub(super) fn read_end(&self) -> u64 {
        self.read_window.map_or(self.view.len(), |(_, end)| end)
    }

    pub(super) fn parse_container_fields(
        &mut self,
        fields: &[TemplateField],
        offset: u64,
        size: Option<u64>,
        path: &str,
        depth: u32,
    ) -> (Vec<StructureField>, FieldBindings) {
        let outer = self.array_window;
        let outer_read = self.read_window;
        if let Some(size) = size {
            self.array_window = (
                outer.0.max(offset),
                outer.1.min(offset.checked_add(size).unwrap_or(0)),
            );
            if outer_read.is_some() {
                self.read_window = Some(self.array_window);
            }
        }
        let fields = self.parse_fields(fields, offset, path, depth);
        self.array_window = outer;
        self.read_window = outer_read;
        fields
    }

    pub(super) fn parse_layout_array(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
        nested: bool,
    ) -> Option<StructureField> {
        let TemplateFieldKind::LayoutArray {
            program,
            count,
            count_from,
            span,
            span_from,
        } = field.kind.layout()
        else {
            unreachable!("classified layout array")
        };
        let (count, status) = self.resolve_bounded_scalar(
            *count,
            count_from.as_ref(),
            base,
            &path,
            "layout array count",
        );
        if status != FieldStatus::Complete {
            let mut failed = invalid_field(field, path, offset);
            failed.status = status;
            return Some(failed);
        }
        let byte_len = if let Some(maximum) = span {
            let (size, status) = self.resolve_bounded_scalar(
                *maximum,
                span_from.as_ref(),
                base,
                &path,
                "layout array span",
            );
            if status != FieldStatus::Complete {
                let mut failed = invalid_field(field, path, offset);
                failed.status = status;
                return Some(failed);
            }
            Some(size)
        } else {
            None
        };
        if offset < self.array_window.0
            || offset
                .checked_add(byte_len.unwrap_or(0))
                .is_none_or(|end| end > self.array_window.1)
        {
            self.diagnostic(
                &path,
                offset,
                "Layout array storage is outside its containing range or overflows",
            );
            return Some(invalid_field(field, path, offset));
        }
        if !self.initial_binding.is_current(self.view) {
            self.diagnostic(
                &path,
                offset,
                "Source changed during layout array declaration",
            );
            return Some(invalid_field(field, path, offset));
        }
        // Repeats can instantiate the same program thousands of times even
        // when record bodies are never decoded. Bound retained declarations
        // in local analysis as well as serialized request results.
        let metadata = serde_json::to_vec(program)
            .map_or(usize::MAX, |json| json.len())
            .saturating_add(path.len() + 256);
        let next = self.layout_array_bytes.saturating_add(metadata);
        if next > MAX_TEMPLATE_RESULT_JSON_BYTES {
            self.result_exhausted = true;
            self.diagnostic(&path, offset, "max deferred layout metadata bytes exceeded");
            return None;
        }
        self.layout_array_bytes = next;
        let mut definition = program.definition(offset, count);
        definition.byte_len = byte_len;
        let declaration = crate::LayoutArrayDeclaration {
            binding: self.initial_binding,
            definition,
            read_end: (byte_len.is_none() && self.array_window.1 < self.view.len())
                .then_some(self.array_window.1),
            deferred: nested && count != 0 && byte_len.is_none(),
        };
        let decoded = declaration
            .deferred
            .then(|| {
                self.extents
                    .and_then(|extents| extents.byte_len(&declaration))
            })
            .flatten();
        let deferred = declaration.deferred && decoded.is_none();
        self.waiting_for_extent |= deferred;
        self.layout_arrays.insert(path.clone(), declaration);
        Some(StructureField {
            name: field.name.clone(),
            r#type: format!("layout_array<{}>", program.layout),
            description: field.description.clone(),
            value: match (byte_len, decoded, deferred, count) {
                (Some(size), _, _, _) => format!("{count} items · {size} bytes reserved"),
                (_, Some(size), _, _) => format!("{count} items · {size} bytes (indexed)"),
                (_, _, true, _) => format!("{count} items · index to end to resolve extent"),
                (_, _, _, 0) => "0 items · 0 bytes".into(),
                _ => format!("{count} items (on demand; extent unknown)"),
            },
            offset,
            size: byte_len.or(decoded).unwrap_or(0),
            children: Vec::new(),
            path,
            status: if deferred {
                FieldStatus::Deferred
            } else {
                status
            },
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    pub(super) fn parse_paged_array(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let TemplateFieldKind::PagedArray {
            element,
            count,
            count_from,
            stride,
        } = field.kind.layout()
        else {
            unreachable!("classified paged array")
        };
        let (count, status) = self.resolve_bounded_scalar(
            *count,
            count_from.as_ref(),
            base,
            &path,
            "paged array count",
        );
        if status != FieldStatus::Complete {
            let mut failed = invalid_field(field, path, offset);
            failed.status = status;
            return Some(failed);
        }
        let size = stride.checked_mul(count);
        if !self.initial_binding.is_current(self.view) {
            self.diagnostic(&path, offset, "Source changed during array declaration");
            return Some(invalid_field(field, path, offset));
        }
        let Some(size) = size.filter(|size| {
            offset
                .checked_add(*size)
                .is_some_and(|end| end <= self.view.len())
                && self.in_read_window(offset, *size)
        }) else {
            self.diagnostic(
                &path,
                offset,
                "paged array range is outside the document or overflows",
            );
            let mut failed = invalid_field(field, path, offset);
            failed.status = FieldStatus::Truncated;
            return Some(failed);
        };
        self.paged_arrays.insert(
            path.clone(),
            PackedArrayDescriptor {
                binding: self.initial_binding,
                element: element.clone(),
                offset,
                count,
                stride: *stride,
                byte_len: size,
            },
        );
        Some(StructureField {
            name: field.name.clone(),
            r#type: format!("paged_array<{element}>"),
            description: field.description.clone(),
            value: format!("{count} items (on demand)"),
            offset,
            size,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }
}

/// A parent rejected by the result budget must not leave orphan page metadata.
pub(super) fn retain_published<T>(
    arrays: &mut BTreeMap<String, T>,
    fields: &[StructureField],
    offset: impl Fn(&T) -> u64,
) -> Vec<(String, u64)> {
    if arrays.is_empty() {
        return Vec::new();
    }
    fn visit(fields: &[StructureField], paths: &mut BTreeMap<String, usize>) {
        for field in fields {
            if let Some(count) = paths.get_mut(&field.path) {
                *count += 1;
            }
            visit(&field.children, paths);
        }
    }
    let mut paths: BTreeMap<_, _> = arrays.keys().map(|path| (path.clone(), 0)).collect();
    visit(fields, &mut paths);
    let ambiguous = arrays
        .iter()
        .filter(|(path, _)| paths.get(*path).copied().unwrap_or(0) > 1)
        .map(|(path, array)| (path.clone(), offset(array)))
        .collect();
    arrays.retain(|path, _| paths.get(path) == Some(&1));
    ambiguous
}
