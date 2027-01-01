use super::AppCommand;

/// A read-only snapshot of command preconditions. It has no UI handles and
/// can be reused by the palette, shortcuts, or a future structured caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommandAvailability {
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) has_search_results: bool,
    pub(crate) multiple_tabs: bool,
    pub(crate) has_reload_source: bool,
    pub(crate) has_document_bytes: bool,
}

impl CommandAvailability {
    pub(crate) const fn disabled_reason(self, command: AppCommand) -> Option<&'static str> {
        match command {
            AppCommand::Undo if !self.can_undo => Some("No edit is available to undo"),
            AppCommand::Redo if !self.can_redo => Some("No edit is available to redo"),
            AppCommand::PreviousResult | AppCommand::NextResult if !self.has_search_results => {
                Some("Run a search first")
            }
            AppCommand::PreviousTab | AppCommand::NextTab if !self.multiple_tabs => {
                Some("Open another document first")
            }
            AppCommand::Reload if !self.has_reload_source => {
                Some("Open a file, process, or raw device first")
            }
            AppCommand::StaticAnalysis
            | AppCommand::Checksum
            | AppCommand::Disassembly
            | AppCommand::Orf
            | AppCommand::NumericSearch
                if !self.has_document_bytes =>
            {
                Some("Open or enter document bytes first")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_availability_is_a_pure_capability_check() {
        let empty = CommandAvailability {
            can_undo: false,
            can_redo: false,
            has_search_results: false,
            multiple_tabs: false,
            has_reload_source: false,
            has_document_bytes: false,
        };
        assert!(empty.disabled_reason(AppCommand::Undo).is_some());
        assert!(empty.disabled_reason(AppCommand::NextResult).is_some());
        assert!(empty.disabled_reason(AppCommand::Reload).is_some());
        assert!(empty.disabled_reason(AppCommand::StaticAnalysis).is_some());
        assert_eq!(empty.disabled_reason(AppCommand::OpenFile), None);

        let ready = CommandAvailability {
            can_undo: true,
            can_redo: true,
            has_search_results: true,
            multiple_tabs: true,
            has_reload_source: true,
            has_document_bytes: true,
        };
        for command in AppCommand::ALL {
            assert_eq!(ready.disabled_reason(command), None);
        }
    }
}
