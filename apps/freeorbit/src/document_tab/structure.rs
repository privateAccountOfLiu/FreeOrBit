use super::DocumentTab;
use freeorbit_core::{
    BitSliceRange, BytesDisplay, FieldStatus, ScalarType, TEMPLATE_VALUE_PREVIEW_BYTES,
    encode_bit_slice_value, encode_bytes_value, encode_scalar_value,
};

impl DocumentTab {
    pub(crate) fn write_structure_scalar(
        &mut self,
        path: &str,
        offset: u64,
        dtype: ScalarType,
        value: &str,
    ) -> Result<(), String> {
        let field = self
            .structure
            .current_field_info(&self.document, path)?
            .filter(|field| {
                field.status == FieldStatus::Complete
                    && field.offset == offset
                    && field.dtype == Some(dtype)
            })
            .ok_or_else(|| "Structure field changed since editing began; reopen it.".to_owned())?;
        let bytes = encode_scalar_value(dtype, value).map_err(|error| error.to_string())?;
        if field.size != bytes.len() as u64 {
            return Err("Structure field size changed since editing began; reopen it.".to_owned());
        }
        self.document
            .overwrite(offset, &bytes)
            .map_err(|error| error.to_string())?;
        self.structure.scalar_edit_succeeded(path.to_owned());
        Ok(())
    }

    pub(crate) fn write_structure_bytes(
        &mut self,
        path: &str,
        offset: u64,
        size: u64,
        display: BytesDisplay,
        value: &str,
    ) -> Result<(), String> {
        self.structure
            .current_field_info(&self.document, path)?
            .filter(|field| {
                field.status == FieldStatus::Complete
                    && field.offset == offset
                    && field.size == size
                    && field.size <= TEMPLATE_VALUE_PREVIEW_BYTES as u64
                    && field.display == Some(display)
            })
            .ok_or_else(|| "Structure field changed since editing began; reopen it.".to_owned())?;
        let bytes = encode_bytes_value(display, value, size).map_err(|error| error.to_string())?;
        self.document
            .overwrite(offset, &bytes)
            .map_err(|error| error.to_string())?;
        self.structure.scalar_edit_succeeded(path.to_owned());
        Ok(())
    }

    pub(crate) fn write_structure_bit_slice(
        &mut self,
        path: &str,
        offset: u64,
        range: BitSliceRange,
        value: &str,
    ) -> Result<(), String> {
        let current = self
            .structure
            .current_field_info(&self.document, path)?
            .filter(|field| {
                field.status == FieldStatus::Complete
                    && field.offset == offset
                    && field.bit_slice == Some(range)
            })
            .ok_or_else(|| "Bitfield changed since editing began; reopen the field.".to_owned())?;
        let before = self
            .document
            .read(offset, current.size as usize)
            .map_err(|error| error.to_string())?;
        let after =
            encode_bit_slice_value(range, &before, value).map_err(|error| error.to_string())?;
        self.document
            .overwrite(offset, &after)
            .map_err(|error| error.to_string())?;
        self.structure.scalar_edit_succeeded(path.to_owned());
        Ok(())
    }

    pub(crate) fn locate_structure_field(&mut self) -> Result<(), String> {
        self.structure.ensure_analysis(&self.document)?;
        let field = self
            .structure
            .deepest_at(self.view.cursor)
            .map(|(field, path)| (path.to_owned(), field.offset, field.size));
        if let Some((path, offset, size)) = field {
            self.navigate_structure_range(path, offset, size);
            Ok(())
        } else {
            Err("No structure field contains the current cursor.".to_owned())
        }
    }

    pub(crate) fn navigate_structure_range(&mut self, path: String, offset: u64, size: u64) {
        self.structure.reveal_path(&path);
        self.structure.selected_path = Some(path);
        self.navigate_document_range(offset, size);
    }

    /// Navigates bytes without changing the selected structure field or template.
    pub(crate) fn navigate_document_range(&mut self, offset: u64, size: u64) {
        if self.document.is_empty() {
            self.view.cursor = 0;
            self.view.selection_anchor = None;
            return;
        }
        let start = offset.min(self.document.len() - 1);
        let end = offset
            .saturating_add(size.saturating_sub(1))
            .min(self.document.len() - 1);
        self.view.selection_anchor = (end > start).then_some(start);
        self.view.cursor = end;
        self.view.first_row = start / self.view.bytes_per_row;
        self.pending_nibble = None;
        self.reveal_cursor = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_edit_and_navigation_are_owned_by_the_document_session() {
        let mut tab = DocumentTab::untitled(1);
        tab.document.insert(0, &[0x34, 0x12]).unwrap();
        let template = r#"{"schema_version":1,"id":"test.session","name":"Session","matchers":[],"fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"struct","size":2,"fields":[{"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u16le"}}]}}]}"#;
        tab.structure
            .load_json_text(template, &tab.document)
            .unwrap();

        assert!(
            tab.write_structure_scalar("root.value", 1, ScalarType::U16le, "4661")
                .is_err()
        );
        assert_eq!(tab.document.read(0, 2).unwrap(), [0x34, 0x12]);
        tab.write_structure_scalar("root.value", 0, ScalarType::U16le, "4661")
            .unwrap();
        assert_eq!(tab.document.read(0, 2).unwrap(), [0x35, 0x12]);

        tab.navigate_structure_range("root.value".to_owned(), 0, 2);
        assert_eq!(tab.view.selection_anchor, Some(0));
        assert_eq!(tab.view.cursor, 1);
        assert_eq!(tab.structure.selected_path.as_deref(), Some("root.value"));
        assert!(tab.document.undo().unwrap());
        assert_eq!(tab.document.read(0, 2).unwrap(), [0x34, 0x12]);
    }
}
