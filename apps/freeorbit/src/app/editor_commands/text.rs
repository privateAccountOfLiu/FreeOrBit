use crate::app::FreeOrBitApp;
use crate::app::tool_commands::bookmark_view;
use crate::tools::byte_operations::ByteOperations;
use crate::ui::{dock, hex_editor::HexContextAction};
use eframe::egui;
use std::{
    fs::File,
    io::{BufWriter, Write},
};

pub(in crate::app) fn parse_input_bytes(text: &str) -> Vec<u8> {
    let compact: String = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if !compact.is_empty()
        && compact.len().is_multiple_of(2)
        && compact
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        (0..compact.len())
            .step_by(2)
            .filter_map(|index| u8::from_str_radix(&compact[index..index + 2], 16).ok())
            .collect()
    } else {
        text.as_bytes().to_vec()
    }
}

pub(in crate::app) fn parse_hex_text(text: &str) -> Result<Vec<u8>, String> {
    let mut compact = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if character.is_whitespace() {
            continue;
        }
        if character == '0' && matches!(characters.peek(), Some('x' | 'X')) {
            characters.next();
            continue;
        }
        if !character.is_ascii_hexdigit() {
            return Err(format!("Invalid hex character: {character:?}"));
        }
        compact.push(character);
    }
    if !compact.len().is_multiple_of(2) {
        return Err("Hex text must contain complete byte pairs".to_owned());
    }
    (0..compact.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&compact[index..index + 2], 16).map_err(|error| error.to_string())
        })
        .collect()
}

pub(in crate::app) fn hex_text(data: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut output = String::with_capacity(data.len().saturating_mul(2));
    for byte in data {
        let _ = write!(output, "{byte:02X}");
    }
    output
}

pub(in crate::app) fn ascii_text(data: &[u8]) -> String {
    data.iter()
        .map(|byte| {
            if (0x20..0x7F).contains(byte) {
                char::from(*byte)
            } else {
                '.'
            }
        })
        .collect()
}

impl FreeOrBitApp {
    pub(in crate::app) fn fill_selection(&mut self, value: u8) {
        let tab = &mut self.sessions.tabs[self.sessions.active_tab];
        let selection = tab.selection();
        self.error = ByteOperations::fill_selection(&mut tab.document, selection, value).err();
    }

    pub(in crate::app) fn copy_selection(&mut self, context: &egui::Context) {
        let Some((start, end)) = self.current().selection_or_cursor() else {
            return;
        };
        match self.current().document.read(start, (end - start) as usize) {
            Ok(data) => {
                context.copy_text(hex_text(&data));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(in crate::app) fn copy_selection_ascii(&mut self, context: &egui::Context) {
        let Some((start, end)) = self.current().selection_or_cursor() else {
            return;
        };
        match self.current().document.read(start, (end - start) as usize) {
            Ok(data) => {
                context.copy_text(ascii_text(&data));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(in crate::app) fn cut_selection(&mut self, context: &egui::Context) {
        if !self.current().can_resize() {
            self.error = Some(
                "This source has a fixed length. Copy is available; Cut is disabled.".to_owned(),
            );
            return;
        }
        self.copy_selection(context);
        match self.current_mut().delete_selection() {
            Ok(_) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app) fn import_hex_text(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Hex text", &["txt", "hex"])
            .pick_file()
        else {
            return;
        };
        let result = std::fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| parse_hex_text(&text));
        match result {
            Ok(data) => {
                let cursor = self.current().view.cursor;
                match self.current_mut().document.insert(cursor, &data) {
                    Ok(()) => {
                        let tab = self.current_mut();
                        tab.view.cursor = cursor
                            .saturating_add(data.len() as u64)
                            .min(tab.document.len());
                        tab.clear_selection();
                        tab.reveal_cursor = true;
                        self.error = None;
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app) fn export_selection(&mut self) {
        let Some((start, end)) = self.current().selection_or_cursor() else {
            self.error = Some("Nothing to export".to_owned());
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Hex text", &["txt", "hex"])
            .set_file_name("selection.hex.txt")
            .save_file()
        else {
            return;
        };
        let result = (|| -> Result<(), String> {
            let mut writer = BufWriter::new(File::create(path).map_err(|error| error.to_string())?);
            let mut offset = start;
            while offset < end {
                let count = (end - offset).min(64 * 1024) as usize;
                let data = self
                    .current()
                    .document
                    .read(offset, count)
                    .map_err(|error| error.to_string())?;
                for byte in data {
                    write!(writer, "{byte:02X}").map_err(|error| error.to_string())?;
                }
                offset += count as u64;
            }
            writer.flush().map_err(|error| error.to_string())
        })();
        self.error = result.err();
    }

    pub(in crate::app) fn open_conversion(&mut self) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        self.error = match self
            .analysis_tools
            .conversion
            .open(&tab.document, tab.selection_or_cursor())
        {
            Ok(warning) => warning,
            Err(error) => Some(error),
        };
    }

    pub(in crate::app) fn paste_text(&mut self, text: &str) {
        let data = parse_input_bytes(text);
        if let Err(error) = self.current_mut().replace_selection(&data) {
            self.error = Some(error);
        } else {
            self.error = None;
        }
    }

    pub(in crate::app) fn add_bookmark_at_cursor(&mut self) {
        let view = bookmark_view(&mut self.sessions.tabs[self.sessions.active_tab]);
        self.analysis_tools.bookmarks.add_at_cursor(view);
        self.error = self.analysis_tools.bookmarks.take_message();
    }

    pub(in crate::app) fn apply_hex_context_action(
        &mut self,
        action: HexContextAction,
        context: &egui::Context,
    ) {
        match action {
            HexContextAction::Cut => self.cut_selection(context),
            HexContextAction::CopyHex => self.copy_selection(context),
            HexContextAction::CopyAscii => self.copy_selection_ascii(context),
            HexContextAction::Paste => {
                context.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            HexContextAction::Export => self.export_selection(),
            HexContextAction::Convert => self.open_conversion(),
            HexContextAction::AddBookmark => self.add_bookmark_at_cursor(),
            HexContextAction::Disassemble => {
                self.reveal_panel(dock::DockTab::Disassembly);
                self.refresh_disassembly();
            }
        }
    }
}
