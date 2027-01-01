use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MoveKey {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EditorInput {
    Paste(String),
    HexNibble(u8),
    Move {
        key: MoveKey,
        extend: bool,
        command: bool,
    },
    ToggleInsert,
    Delete,
    Backspace,
    ClearSelection,
}

pub(super) fn collect(context: &egui::Context) -> Vec<EditorInput> {
    if context.egui_wants_keyboard_input() {
        return Vec::new();
    }
    let events = context.input(|input| input.events.clone());
    let mut output = events
        .iter()
        .filter_map(|event| match event {
            egui::Event::Paste(text) => Some(EditorInput::Paste(text.clone())),
            _ => None,
        })
        .collect::<Vec<_>>();
    let command_held = context.input(|input| input.modifiers.command);
    for event in events {
        match event {
            egui::Event::Text(text) if !command_held => {
                output.extend(hex_nibbles(&text).map(EditorInput::HexNibble));
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.command || matches!(key, egui::Key::Home | egui::Key::End) => {
                let action = match key {
                    egui::Key::ArrowLeft => Some(move_action(MoveKey::Left, modifiers)),
                    egui::Key::ArrowRight => Some(move_action(MoveKey::Right, modifiers)),
                    egui::Key::ArrowUp => Some(move_action(MoveKey::Up, modifiers)),
                    egui::Key::ArrowDown => Some(move_action(MoveKey::Down, modifiers)),
                    egui::Key::Home => Some(move_action(MoveKey::Home, modifiers)),
                    egui::Key::End => Some(move_action(MoveKey::End, modifiers)),
                    egui::Key::PageUp => Some(move_action(MoveKey::PageUp, modifiers)),
                    egui::Key::PageDown => Some(move_action(MoveKey::PageDown, modifiers)),
                    egui::Key::Insert | egui::Key::Tab => Some(EditorInput::ToggleInsert),
                    egui::Key::Delete => Some(EditorInput::Delete),
                    egui::Key::Backspace => Some(EditorInput::Backspace),
                    egui::Key::Escape => Some(EditorInput::ClearSelection),
                    _ => None,
                };
                output.extend(action);
            }
            _ => {}
        }
    }
    output
}

fn move_action(key: MoveKey, modifiers: egui::Modifiers) -> EditorInput {
    EditorInput::Move {
        key,
        extend: modifiers.shift,
        command: modifiers.command,
    }
}

fn hex_nibbles(text: &str) -> impl Iterator<Item = u8> + '_ {
    text.chars()
        .filter_map(|character| character.to_digit(16).map(|value| value as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_input_keeps_only_hexadecimal_nibbles() {
        assert_eq!(hex_nibbles("0a-GzF").collect::<Vec<_>>(), [0, 10, 15]);
    }

    #[test]
    fn move_action_preserves_selection_and_command_modifiers() {
        let action = move_action(
            MoveKey::End,
            egui::Modifiers {
                command: true,
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(
            action,
            EditorInput::Move {
                key: MoveKey::End,
                extend: true,
                command: true,
            }
        );
    }
}
