use crate::ui::i18n::Language;
use freeorbit_core::{ByteOrder, Document, JobOwner};
#[cfg(test)]
mod tests;
mod values;
mod view;
use values::{selection_stats, unix_timestamp_text, utf8_char_at};
type SelectionSummary = Result<(u64, usize, f64, usize), String>;
type SelectionKey = (JobOwner, (u64, u64));

#[derive(Default)]
pub(crate) struct Inspector {
    column_widths: Vec<f32>,
    selection_key: Option<SelectionKey>,
    selection_cache: Option<SelectionSummary>,
}
pub(crate) enum InspectorAction {
    Search(Vec<u8>),
    ReviewProcess,
    ReviewDevice,
}
pub(crate) struct InspectorView<'a> {
    pub(crate) owner: JobOwner,
    pub(crate) document: &'a Document,
    pub(crate) cursor: u64,
    pub(crate) selection: Option<(u64, u64)>,
    pub(crate) language: Language,
    pub(crate) byte_order: ByteOrder,
    pub(crate) bytes_per_row: u64,
    pub(crate) process_pid: Option<u32>,
    pub(crate) device: Option<(&'a str, u32)>,
    pub(crate) can_review_process: bool,
    pub(crate) can_review_device: bool,
}
impl Inspector {
    fn selection_summary(&mut self, view: &InspectorView<'_>) -> Option<SelectionSummary> {
        let Some((start, end)) = view.selection else {
            self.selection_key = None;
            self.selection_cache = None;
            return None;
        };
        let key = (view.owner, (start, end));
        if self.selection_key != Some(key) {
            self.selection_cache = Some((|| {
                let length = end.checked_sub(start).ok_or("Invalid selection range")?;
                if end > view.document.len() {
                    return Err("Selection is outside the document".into());
                }
                let sample = length.min(4 * 1024 * 1024) as usize;
                let bytes = view
                    .document
                    .read(start, sample)
                    .map_err(|e| e.to_string())?;
                if bytes.len() != sample {
                    return Err("Selection source changed".into());
                }
                let (count, entropy, unique) = selection_stats(&bytes);
                Ok((length, count, entropy, unique))
            })());
            self.selection_key = Some(key);
        }
        self.selection_cache.clone()
    }
}
