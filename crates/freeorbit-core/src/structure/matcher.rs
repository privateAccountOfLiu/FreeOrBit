use std::path::Path;

use crate::ByteView;

use super::model::{CompiledMatcher, CompiledTemplate};

pub fn match_template(
    view: &dyn ByteView,
    path: Option<&Path>,
    template: &CompiledTemplate,
) -> bool {
    template.matchers.iter().any(|matcher| match matcher {
        CompiledMatcher::Extension(extension) => path
            .and_then(Path::extension)
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case(extension)),
        CompiledMatcher::Magic { offset, bytes } => {
            let Ok(actual) = view.read(*offset, bytes.len()) else {
                return false;
            };
            actual == *bytes
        }
    })
}
