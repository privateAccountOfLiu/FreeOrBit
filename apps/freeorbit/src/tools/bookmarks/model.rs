use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Bookmark {
    pub(crate) name: String,
    pub(crate) offset: u64,
}
pub(super) fn parse_bookmarks_json(
    data: &[u8],
    document_len: u64,
) -> Result<Vec<Bookmark>, String> {
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|error| error.to_string())?;
    let entries = match &value {
        serde_json::Value::Array(entries) => entries,
        serde_json::Value::Object(object) => {
            if object
                .get("version")
                .and_then(serde_json::Value::as_u64)
                .is_some_and(|version| version != 1)
            {
                return Err("Unsupported bookmark file version".to_owned());
            }
            object
                .get("bookmarks")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| "Bookmark file has no bookmarks array".to_owned())?
        }
        _ => return Err("Bookmark JSON must be an array or versioned object".to_owned()),
    };
    let mut bookmarks = Vec::new();
    for entry in entries {
        let parsed = match entry {
            serde_json::Value::Array(values) if values.len() >= 2 => {
                bookmark_parts(values.first(), values.get(1))
            }
            serde_json::Value::Object(object) => bookmark_parts(
                object.get("offset").or_else(|| object.get("off")),
                object.get("name").or_else(|| object.get("label")),
            ),
            _ => None,
        };
        let Some((offset, name)) = parsed else {
            continue;
        };
        if offset >= document_len
            || bookmarks
                .iter()
                .any(|item: &Bookmark| item.offset == offset)
        {
            continue;
        }
        bookmarks.push(Bookmark {
            name: if name.trim().is_empty() {
                format!("0x{offset:X}")
            } else {
                name
            },
            offset,
        });
    }
    bookmarks.sort_by_key(|bookmark| bookmark.offset);
    Ok(bookmarks)
}

fn bookmark_parts(
    offset: Option<&serde_json::Value>,
    name: Option<&serde_json::Value>,
) -> Option<(u64, String)> {
    let offset = match offset? {
        serde_json::Value::Number(number) => number.as_u64()?,
        serde_json::Value::String(value) => parse_offset(value)?,
        _ => return None,
    };
    let name = name
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some((offset, name))
}

pub(super) fn parse_offset(text: &str) -> Option<u64> {
    let text = text.trim();
    text.strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .map_or_else(
            || text.parse().ok(),
            |hex| u64::from_str_radix(hex, 16).ok(),
        )
}

pub(super) fn bookmark_matches(bookmark: &Bookmark, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    bookmark.name.to_lowercase().contains(filter)
        || format!("0x{:X}", bookmark.offset)
            .to_ascii_lowercase()
            .contains(filter)
        || parse_offset(filter) == Some(bookmark.offset)
        || u64::from_str_radix(filter, 16).ok() == Some(bookmark.offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bookmark_import_accepts_versioned_objects_arrays_and_legacy_names() {
        let versioned = br#"{
            "version": 1,
            "bookmarks": [
                {"offset": 16, "name": "entry"},
                {"off": "0x20", "label": "legacy"},
                [48, "tuple"],
                {"offset": 16, "name": "duplicate"},
                {"offset": 999, "name": "outside"}
            ]
        }"#;
        assert_eq!(
            parse_bookmarks_json(versioned, 64).unwrap(),
            vec![
                Bookmark {
                    name: "entry".to_owned(),
                    offset: 16,
                },
                Bookmark {
                    name: "legacy".to_owned(),
                    offset: 32,
                },
                Bookmark {
                    name: "tuple".to_owned(),
                    offset: 48,
                },
            ]
        );
        let array = br#"[{"offset": 1, "name": "one"}]"#;
        assert_eq!(parse_bookmarks_json(array, 2).unwrap()[0].offset, 1);
    }

    #[test]
    fn bookmark_import_rejects_unknown_versions_and_filters_match_offsets() {
        assert!(parse_bookmarks_json(br#"{"version":2,"bookmarks":[]}"#, 10).is_err());
        let bookmark = Bookmark {
            name: "Entry point".to_owned(),
            offset: 0x40,
        };
        assert!(bookmark_matches(&bookmark, "entry"));
        assert!(bookmark_matches(&bookmark, "0x40"));
        assert!(bookmark_matches(&bookmark, "40"));
        assert!(!bookmark_matches(&bookmark, "0x41"));
    }
}
