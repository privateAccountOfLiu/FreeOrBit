//! Presentation conversion for script observations; independent of JSON templates.
use super::model::{PreviewDocumentVersion, StructurePanelState};
use freeorbit_core::{
    Document, FieldStatus, ScriptResult, ScriptResultValue, StructureAnalysis, StructureField,
    StructureFormat, TEMPLATE_VALUE_PREVIEW_BYTES,
};

impl StructurePanelState {
    #[cfg(test)]
    pub(crate) fn set_script_results(&mut self, results: &[ScriptResult], document: &Document) {
        self.set_script_analysis(results, &[], document);
    }
    pub(crate) fn set_script_analysis(
        &mut self,
        results: &[ScriptResult],
        generated: &[StructureField],
        document: &Document,
    ) {
        let mut fields = results
            .iter()
            .enumerate()
            .filter_map(|(index, result)| {
                let range = result.range?;
                if range.size == 0
                    || range
                        .offset
                        .checked_add(range.size)
                        .is_none_or(|end| end > document.len())
                {
                    return None;
                }
                let (kind, value) = match &result.value {
                    ScriptResultValue::Value { value } => (
                        value.type_name().into(),
                        value.preview(TEMPLATE_VALUE_PREVIEW_BYTES * 2),
                    ),
                    ScriptResultValue::Unsigned { value } => ("unsigned".into(), value.to_string()),
                    ScriptResultValue::NamedScalar {
                        type_name,
                        value,
                        member,
                        ..
                    } => (
                        type_name.clone(),
                        member
                            .as_ref()
                            .map_or_else(|| value.clone(), |member| format!("{value} ({member})")),
                    ),
                    ScriptResultValue::Scalar { dtype, value } => {
                        (format!("{dtype:?}"), value.clone())
                    }
                    ScriptResultValue::Text { value } => ("text".into(), value.clone()),
                    ScriptResultValue::Bytes { hex } => ("bytes".into(), hex.clone()),
                };
                let max_chars = TEMPLATE_VALUE_PREVIEW_BYTES * 2;
                let preview: String = value.chars().take(max_chars).collect();
                Some(StructureField {
                    name: result.name.clone(),
                    r#type: kind,
                    description: Some(
                        "Published by the last completed script; read-only snapshot".into(),
                    ),
                    value: if value.chars().count() > max_chars {
                        format!("{preview}…")
                    } else {
                        preview
                    },
                    offset: range.offset,
                    size: range.size,
                    children: Vec::new(),
                    path: format!("script.result[{index}]"),
                    status: FieldStatus::Complete,
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                })
            })
            .collect::<Vec<_>>();
        fields.extend(
            generated
                .iter()
                .filter_map(|field| observed_field(field, document.len())),
        );
        self.script_analysis = (!fields.is_empty()).then_some(StructureAnalysis {
            paged_arrays: Default::default(),
            layout_arrays: Default::default(),
            record_arrays: Default::default(),
            format: StructureFormat::Unknown,
            fields,
            template: None,
            status: FieldStatus::Complete,
            diagnostics: Vec::new(),
        });
        self.script_version = self
            .script_analysis
            .as_ref()
            .map(|_| PreviewDocumentVersion::capture(document));
        self.switch_to_script_results(self.script_analysis.is_some());
    }
}

fn observed_field(field: &StructureField, length: u64) -> Option<StructureField> {
    if field
        .offset
        .checked_add(field.size)
        .is_none_or(|end| end > length)
    {
        return None;
    }
    let mut observed = field.clone();
    observed.dtype = None;
    observed.display = None;
    observed.bit_slice = None;
    observed.value = preview(&field.value);
    observed.children = field
        .children
        .iter()
        .filter_map(|child| observed_field(child, length))
        .collect();
    Some(observed)
}
fn preview(value: &str) -> String {
    let max = TEMPLATE_VALUE_PREVIEW_BYTES * 2;
    let mut short: String = value.chars().take(max).collect();
    if value.chars().count() > max {
        short.push('…');
    }
    short
}
