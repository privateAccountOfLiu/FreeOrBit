//! Installed JSON arrays reuse the standalone reader, capturing lexical values
//! once. Neither the UI nor transport metadata can reconstruct this private state.
use super::*;
mod retained;

impl Parser<'_> {
    pub(in super::super) fn parse_record_array(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let TemplateFieldKind::RecordArray {
            item,
            count,
            count_from,
        } = field.kind.layout()
        else {
            unreachable!()
        };
        let result = self.open_record_array(item, *count, count_from.as_ref(), base, offset);
        match result {
            Ok(reader) if self.in_read_window(offset, reader.descriptor.byte_len) => {
                if self.geometry {
                    self.geometry_alignment =
                        self.geometry_alignment.max(reader.geometry_alignment);
                }
                let descriptor = reader.descriptor.clone();
                let size = descriptor.byte_len;
                let value = format!(
                    "{} items · {} bytes/item (on demand)",
                    descriptor.count, descriptor.stride
                );
                self.record_arrays.insert(
                    path.clone(),
                    TemplateArrayDeclaration {
                        descriptor,
                        reader: Some(std::sync::Arc::new(reader)),
                    },
                );
                Some(StructureField {
                    name: field.name.clone(),
                    r#type: "record_array".into(),
                    description: field.description.clone(),
                    value,
                    offset,
                    size,
                    children: vec![],
                    path,
                    status: FieldStatus::Complete,
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                })
            }
            Ok(_) => {
                self.diagnostic(
                    &path,
                    offset,
                    "record array is outside the containing storage",
                );
                Some(invalid_field(field, path, offset))
            }
            Err(error) => {
                match error {
                    TemplateArrayError::Cancelled => self.fatal = Some(TemplateError::Cancelled),
                    TemplateArrayError::Stale => self.fatal = Some(TemplateError::StaleDocument),
                    other => self.diagnostic(&path, offset, &other.to_string()),
                }
                Some(invalid_field(field, path, offset))
            }
        }
    }

    fn open_record_array(
        &mut self,
        item: &TemplateField,
        count: u64,
        count_from: Option<&TemplateValueSource>,
        base: u64,
        offset: u64,
    ) -> Result<TemplateArrayView, TemplateArrayError> {
        if !local_item(item) || item.at != 0 {
            return Err(invalid("record array requires local item addressing"));
        }
        if !super::super::super::template::fits_serialized_limit(
            &(item, count_from),
            MAX_TEMPLATE_ARRAY_DEFINITION_BYTES,
        ) {
            return Err(invalid("record array program exceeds 512 KiB"));
        }
        let remaining = MAX_TEMPLATE_ARRAY_PREFIX_BYTES.saturating_sub(self.record_array_bytes);
        self.record_array_bytes +=
            retained::size(item, count_from, &self.scalar_scopes, remaining)?;
        let document = TemplateDocument {
            schema_version: 1,
            id: "record_array".into(),
            name: "Record array".into(),
            matchers: vec![],
            types: BTreeMap::new(),
            definitions: BTreeMap::new(),
            fields: vec![],
        };
        let body = CompiledTemplate {
            document,
            fields: vec![item.clone()],
            matchers: vec![],
            span: 0,
        };
        let prefix = StructureAnalysis {
            format: StructureFormat::Unknown,
            template: None,
            status: FieldStatus::Complete,
            fields: vec![],
            diagnostics: vec![],
            paged_arrays: BTreeMap::new(),
            layout_arrays: BTreeMap::new(),
            record_arrays: BTreeMap::new(),
        };
        TemplateArrayView::prove(
            self.view,
            body,
            prefix,
            self.scalar_scopes.clone(),
            offset,
            count,
            count_from,
            base,
            self.total_read,
            self.control.as_ref().and_then(|c| c.cancellation),
        )
    }
}
