use crate::app::{
    FreeOrBitApp,
    editor_input::{EditorInput, MoveKey},
};
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn execute_editor_input(&mut self, input: EditorInput) {
        match input {
            EditorInput::Paste(text) => self.paste_text(&text),
            EditorInput::HexNibble(nibble) => match self.current_mut().input_hex_nibble(nibble) {
                Ok(()) => self.error = None,
                Err(error) => self.error = Some(error),
            },
            EditorInput::Move {
                key,
                extend,
                command,
            } => {
                let cursor = self.current().view.cursor;
                let target = match key {
                    MoveKey::Left => Some(cursor.saturating_sub(1)),
                    MoveKey::Right => Some(cursor.saturating_add(1)),
                    MoveKey::Up => Some(cursor.saturating_sub(self.current().view.bytes_per_row)),
                    MoveKey::Down => Some(cursor.saturating_add(self.current().view.bytes_per_row)),
                    MoveKey::Home => self.current().keyboard_target(egui::Key::Home, command),
                    MoveKey::End => self.current().keyboard_target(egui::Key::End, command),
                    MoveKey::PageUp => self.current().keyboard_target(egui::Key::PageUp, command),
                    MoveKey::PageDown => {
                        self.current().keyboard_target(egui::Key::PageDown, command)
                    }
                };
                if let Some(target) = target {
                    self.current_mut().move_cursor(target, extend);
                }
            }
            EditorInput::ToggleInsert if self.current().can_resize() => {
                self.current_mut().view.insert_mode = !self.current().view.insert_mode;
            }
            EditorInput::Delete if self.current().can_resize() => {
                let cursor = self.current().view.cursor;
                match self.current_mut().delete_selection() {
                    Ok(false) if cursor < self.current().document.len() => {
                        if let Err(error) = self.current_mut().document.delete(cursor, 1) {
                            self.error = Some(error.to_string());
                        }
                    }
                    Err(error) => self.error = Some(error),
                    _ => {}
                }
            }
            EditorInput::Backspace if self.current().can_resize() => {
                let cursor = self.current().view.cursor;
                match self.current_mut().delete_selection() {
                    Ok(false) if cursor > 0 => {
                        if let Err(error) = self.current_mut().document.delete(cursor - 1, 1) {
                            self.error = Some(error.to_string());
                        } else {
                            self.current_mut().view.cursor -= 1;
                        }
                    }
                    Err(error) => self.error = Some(error),
                    _ => {}
                }
            }
            EditorInput::ClearSelection => self.current_mut().clear_selection(),
            EditorInput::ToggleInsert | EditorInput::Delete | EditorInput::Backspace => {}
        }
    }
}
