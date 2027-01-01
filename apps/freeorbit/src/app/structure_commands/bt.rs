//! Explicit file selection is separate from the non-executing core importer.
use super::FreeOrBitApp;
use crate::persistence::ByteOrderPreference;
use freeorbit_core::{ByteOrder, MAX_BT_SOURCE_BYTES, MAX_TEMPLATE_JSON_BYTES, import_bt_template};
use std::{fs::File, io::Read, path::Path};

impl FreeOrBitApp {
    pub(in crate::app) fn open_bt_draft(&mut self, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > MAX_BT_SOURCE_BYTES as u64 {
            return Err("Binary Template must be a regular UTF-8 file of at most 256 KiB".into());
        }
        let mut source = String::new();
        file.take(MAX_BT_SOURCE_BYTES as u64 + 1)
            .read_to_string(&mut source)
            .map_err(|error| format!("Could not read Binary Template: {error}"))?;
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("Binary Template");
        self.preview_bt_source(&source, name)
    }

    pub(in crate::app) fn preview_bt_source(
        &mut self,
        source: &str,
        name: &str,
    ) -> Result<(), String> {
        let order = match self.preferences.byte_order {
            ByteOrderPreference::Little => ByteOrder::Little,
            ByteOrderPreference::Big => ByteOrder::Big,
        };
        let template =
            import_bt_template(source, name, order).map_err(|error| error.to_string())?;
        let mut json =
            serde_json::to_string_pretty(&template).map_err(|error| error.to_string())?;
        if json.len() > MAX_TEMPLATE_JSON_BYTES {
            json = serde_json::to_string(&template).map_err(|error| error.to_string())?;
        }
        self.current_mut()
            .structure
            .begin_template_draft(json.clone());
        self.submit_template_preview(json, false);
        Ok(())
    }
}
