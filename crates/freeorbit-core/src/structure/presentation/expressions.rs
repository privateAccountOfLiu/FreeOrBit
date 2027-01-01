//! Display arithmetic consumes decoded integers only, never offsets or bytes.
use std::collections::BTreeMap;

pub(super) fn validate(expr: Option<&str>, floating: bool) -> Result<(), String> {
    let Some(expr) = expr else {
        return Ok(());
    };
    if floating || expr.len() > 512 {
        return Err("display expressions require an integer and at most 512 bytes".into());
    }
    crate::integer_expr::validate_signed_syntax(expr, &BTreeMap::from([("raw".into(), 0)]))
}

pub(super) fn evaluate(expr: Option<&str>, raw: i128) -> Option<i128> {
    match expr {
        Some(expr) => {
            crate::integer_expr::evaluate_signed(expr, &BTreeMap::from([("raw".into(), raw)])).ok()
        }
        None => Some(raw),
    }
}
