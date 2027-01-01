use super::*;

fn bookmark(offset: u64) -> Bookmark {
    Bookmark {
        name: format!("entry-{offset}"),
        offset,
    }
}

#[test]
fn changing_sessions_discards_edit_and_import_intents() {
    let first = SessionId::new();
    let second = SessionId::new();
    let mut tool = BookmarksTool::default();
    tool.preview_edit(first, bookmark(1));
    tool.preview_import(first, vec![bookmark(2)]);
    tool.selected.push(1);
    tool.bind(second);
    assert!(tool.editing.is_none());
    assert!(tool.pending.is_none());
    assert!(tool.selected.is_empty());
}

#[test]
fn editing_follows_original_bookmark_not_its_vector_index() {
    let session = SessionId::new();
    let mut bookmarks = vec![bookmark(2), bookmark(4)];
    let mut tool = BookmarksTool::default();
    tool.preview_edit(session, bookmark(4));
    bookmarks.insert(0, bookmark(1));
    tool.edit_name = "edited".into();
    let mut view = BookmarkView {
        session,
        document_len: 10,
        cursor: 0,
        bookmarks: &mut bookmarks,
    };
    tool.apply_edit(&mut view).unwrap();
    assert_eq!(view.bookmarks[2].name, "edited");
    tool.start_edit(view.bookmarks, 4);
    view.bookmarks.remove(2);
    assert!(tool.apply_edit(&mut view).is_err());
    assert_eq!(view.bookmarks, &[bookmark(1), bookmark(2)]);
}

#[test]
fn merge_and_replace_validate_offsets_at_confirmation_time() {
    let session = SessionId::new();
    let mut bookmarks = vec![bookmark(1)];
    let mut tool = BookmarksTool::default();
    tool.preview_import(session, vec![bookmark(1), bookmark(2), bookmark(9)]);
    let mut view = BookmarkView {
        session,
        document_len: 5,
        cursor: 5,
        bookmarks: &mut bookmarks,
    };
    tool.apply_import(&mut view, true);
    assert_eq!(view.bookmarks, &[bookmark(1), bookmark(2)]);
    tool.preview_import(session, vec![bookmark(3)]);
    tool.apply_import(&mut view, false);
    assert_eq!(view.bookmarks, &[bookmark(3)]);
    tool.add(&mut view, "EOF".into());
    assert!(tool.take_message().is_some());
    assert_eq!(view.bookmarks.len(), 1);
}

#[test]
fn export_and_import_preserve_versioned_format() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("bookmarks.json");
    std::fs::write(&path, b"old bookmarks").unwrap();
    let mut tool = BookmarksTool::default();
    tool.export(&path, &[bookmark(2), bookmark(4)]).unwrap();
    let mut bookmarks = Vec::new();
    tool.import(
        &path,
        BookmarkView {
            session: SessionId::new(),
            document_len: 3,
            cursor: 0,
            bookmarks: &mut bookmarks,
        },
    )
    .unwrap();
    assert_eq!(tool.pending, Some(vec![bookmark(2)]));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
