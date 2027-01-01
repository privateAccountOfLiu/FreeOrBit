use crate::command_registry::AppCommand;
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InputAction {
    Command(AppCommand),
    ToggleCommandPalette,
    LocateStructure,
    Copy,
    Cut,
    SelectAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct InputRoute {
    pub(super) action: Option<InputAction>,
    pub(super) block_editor_input: bool,
}

pub(super) fn route(context: &egui::Context, palette_open: bool) -> InputRoute {
    let mut action = context.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => resolve(modifiers.command, modifiers.shift, *key),
            _ => None,
        })
    });
    if context.egui_wants_keyboard_input() && action.is_some_and(editor_shortcut) && !palette_open {
        action = None;
    }
    let toggles_palette = action == Some(InputAction::ToggleCommandPalette);
    InputRoute {
        action: if palette_open && !toggles_palette {
            None
        } else {
            action
        },
        block_editor_input: palette_open || toggles_palette,
    }
}

pub(super) fn editor_shortcut(action: InputAction) -> bool {
    matches!(
        action,
        InputAction::Copy
            | InputAction::Cut
            | InputAction::SelectAll
            | InputAction::Command(AppCommand::Undo | AppCommand::Redo)
    )
}

fn resolve(command: bool, shift: bool, key: egui::Key) -> Option<InputAction> {
    use InputAction::{Command, Copy, Cut, LocateStructure, SelectAll, ToggleCommandPalette};
    use egui::Key;

    match (command, shift, key) {
        (true, true, Key::P) => Some(ToggleCommandPalette),
        (true, true, Key::Tab) => Some(Command(AppCommand::PreviousTab)),
        (true, false, Key::Tab) => Some(Command(AppCommand::NextTab)),
        (true, false, Key::W) => Some(Command(AppCommand::CloseTab)),
        (true, _, Key::N) => Some(Command(AppCommand::NewDocument)),
        (true, true, Key::O) => Some(Command(AppCommand::OpenProcess)),
        (true, false, Key::O) => Some(Command(AppCommand::OpenFile)),
        (true, _, Key::F) => Some(Command(AppCommand::FindReplace)),
        (true, false, Key::G) => Some(Command(AppCommand::GoToAddress)),
        (true, false, Key::B) => Some(Command(AppCommand::AddBookmark)),
        (true, true, Key::S) => Some(Command(AppCommand::SaveAs)),
        (true, false, Key::S) => Some(Command(AppCommand::Save)),
        (false, true, Key::F3) => Some(Command(AppCommand::PreviousResult)),
        (false, false, Key::F3) => Some(Command(AppCommand::NextResult)),
        (false, _, Key::F5) => Some(Command(AppCommand::Reload)),
        (true, _, Key::J) => Some(LocateStructure),
        (true, _, Key::C) => Some(Copy),
        (true, _, Key::X) => Some(Cut),
        (true, _, Key::A) => Some(SelectAll),
        (true, true, Key::Z) => Some(Command(AppCommand::Redo)),
        (true, false, Key::Z) => Some(Command(AppCommand::Undo)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_resolve_to_shared_application_commands() {
        assert_eq!(
            resolve(true, false, egui::Key::S),
            Some(InputAction::Command(AppCommand::Save))
        );
        assert_eq!(
            resolve(true, true, egui::Key::S),
            Some(InputAction::Command(AppCommand::SaveAs))
        );
        assert_eq!(
            resolve(false, true, egui::Key::F3),
            Some(InputAction::Command(AppCommand::PreviousResult))
        );
        assert_eq!(resolve(false, false, egui::Key::S), None);
    }

    #[test]
    fn palette_and_editor_shortcuts_remain_distinct() {
        assert_eq!(
            resolve(true, true, egui::Key::P),
            Some(InputAction::ToggleCommandPalette)
        );
        assert_eq!(resolve(true, false, egui::Key::C), Some(InputAction::Copy));
        assert!(editor_shortcut(InputAction::Copy));
        assert!(editor_shortcut(InputAction::Command(AppCommand::Undo)));
        assert!(!editor_shortcut(InputAction::Command(AppCommand::Save)));
    }
}
