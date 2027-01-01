use crate::app::FreeOrBitApp;
use crate::ui::navigation::{SearchMode, parse_replacement};
use freeorbit_core::{ReplaceAllOptions, SearchPattern, replace_all};

impl FreeOrBitApp {
    pub(in crate::app) fn search(&mut self) {
        let pattern = match self.navigation.search_mode {
            SearchMode::Hex => SearchPattern::hex(&self.navigation.search_text),
            SearchMode::Ascii => SearchPattern::ascii(&self.navigation.search_text),
        };
        let pattern = match pattern {
            Ok(pattern) => pattern,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        let tab = self.current();
        let snapshot = tab.document.snapshot();
        let owner = tab.job_owner();
        match self
            .analysis_tools
            .byte_search
            .start(&mut self.jobs, owner, snapshot, pattern)
        {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(format!("Search: {error}")),
        }
    }

    pub(in crate::app) fn next_result(&mut self, backwards: bool) {
        if self.current_mut().step_search_result(backwards).is_some() {
            self.reveal_editor();
        }
    }

    pub(in crate::app) fn replace_current_match(&mut self) {
        let data =
            match parse_replacement(self.navigation.search_mode, &self.navigation.replace_text) {
                Ok(data) => data,
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            };
        let index = self.current().active_result.unwrap_or(0);
        let Some(offset) = self.current().search_results.get(index).copied() else {
            self.error = Some("No active search result".to_owned());
            return;
        };
        let pattern = match self.navigation.search_mode {
            SearchMode::Hex => SearchPattern::hex(&self.navigation.search_text),
            SearchMode::Ascii => SearchPattern::ascii(&self.navigation.search_text),
        };
        match pattern {
            Ok(pattern) => {
                let end = offset.saturating_add(pattern.len() as u64);
                let result = replace_all(
                    &mut self.current_mut().document,
                    &pattern,
                    &data,
                    ReplaceAllOptions {
                        range: offset..end,
                        max_replacements: Some(1),
                    },
                    None,
                );
                match result {
                    Ok(result) if result.count == 1 => {
                        self.current_mut().clear_search_results();
                        self.current_mut()
                            .move_cursor(offset + data.len() as u64, false);
                        self.error = None;
                    }
                    Ok(_) => {
                        self.error = Some(
                            "The active result no longer matches the search pattern".to_owned(),
                        );
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(in crate::app) fn replace_all_matches(&mut self) {
        let pattern = match self.navigation.search_mode {
            SearchMode::Hex => SearchPattern::hex(&self.navigation.search_text),
            SearchMode::Ascii => SearchPattern::ascii(&self.navigation.search_text),
        };
        let pattern = match pattern {
            Ok(pattern) => pattern,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        let replacement =
            match parse_replacement(self.navigation.search_mode, &self.navigation.replace_text) {
                Ok(data) => data,
                Err(error) => {
                    self.error = Some(error);
                    return;
                }
            };
        let range = 0..self.current().document.len();
        match replace_all(
            &mut self.current_mut().document,
            &pattern,
            &replacement,
            ReplaceAllOptions {
                range,
                max_replacements: None,
            },
            None,
        ) {
            Ok(result) => {
                let tab = self.current_mut();
                tab.clear_search_results();
                self.error = Some(match result.count {
                    0 => "No matches found".to_owned(),
                    1 => "Replaced 1 match".to_owned(),
                    count => format!("Replaced {count} matches as one undo step"),
                });
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
}
