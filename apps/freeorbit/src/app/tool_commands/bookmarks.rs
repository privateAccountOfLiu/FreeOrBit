use crate::app::FreeOrBitApp;
use crate::document_tab::DocumentTab;
use crate::tools::bookmarks::BookmarkView;
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn export_bookmarks(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .set_file_name("bookmarks.json")
            .save_file()
        {
            self.error = self
                .analysis_tools
                .bookmarks
                .export(&path, &self.current().bookmarks)
                .err();
        }
    }

    pub(in crate::app) fn import_bookmarks(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            let view = bookmark_view(&mut self.sessions.tabs[self.sessions.active_tab]);
            self.error = self.analysis_tools.bookmarks.import(&path, view).err();
        }
    }

    pub(in crate::app) fn bookmark_dialogs(&mut self, context: &egui::Context) {
        let view = bookmark_view(&mut self.sessions.tabs[self.sessions.active_tab]);
        self.analysis_tools
            .bookmarks
            .dialogs(context, self.preferences.language, view);
        if let Some(message) = self.analysis_tools.bookmarks.take_message() {
            self.error = Some(message);
        }
    }
}

pub(in crate::app) fn bookmark_view(tab: &mut DocumentTab) -> BookmarkView<'_> {
    BookmarkView {
        session: tab.session_id,
        document_len: tab.document.len(),
        cursor: tab.view.cursor,
        bookmarks: &mut tab.bookmarks,
    }
}
