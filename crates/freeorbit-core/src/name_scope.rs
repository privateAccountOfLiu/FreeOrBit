//! Lexical symbol qualification shared by linking, execution and observations.
//! No fallback to unrelated globals: an explicit leading :: selects the root.

pub(crate) const MAX_NAMESPACE_DEPTH: usize = 16;

pub(crate) fn namespace(name: &str) -> bool {
    name.is_empty() || components(name, MAX_NAMESPACE_DEPTH)
}

pub(crate) fn qualified(name: &str) -> bool {
    components(name, MAX_NAMESPACE_DEPTH + 1)
}

fn components(name: &str, limit: usize) -> bool {
    !name.is_empty()
        && name.len() <= 2304
        && name.split("::").count() <= limit
        && name.split("::").all(crate::named_types::identifier)
}

pub(crate) fn reference(scope: &str, name: &str) -> Result<String, String> {
    if !namespace(scope) {
        return Err("invalid namespace or more than 16 namespace levels".into());
    }
    let absolute = name.strip_prefix("::");
    let name = absolute.unwrap_or(name);
    if !qualified(name) {
        return Err("symbol reference requires identifiers separated by ::".into());
    }
    let resolved = if absolute.is_some() || scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}::{name}")
    };
    if !qualified(&resolved) {
        return Err("qualified symbol exceeds 16 namespace levels".into());
    }
    Ok(resolved)
}
