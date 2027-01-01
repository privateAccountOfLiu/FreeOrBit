use crate::integer_expr::{evaluate, validate_syntax};
use std::collections::BTreeMap;
#[test]
fn logical_and_ternary_precedence_returns_canonical_flags_and_selected_values() {
    for (source, value) in [
        ("0 && 1/0", 0),
        ("1 || 1/0", 1),
        ("2 && 3", 1),
        ("0 || 3", 1),
        ("1 || 0 && 0", 1),
        ("0 || 1 & 2", 0),
        ("1 | 2 && 0", 0),
        ("0 ? 1/0 : 7", 7),
        ("1 ? 7 : 1/0", 7),
        ("0 ? 3 : 1 ? 4 : 5", 4),
        ("1 ? 0 ? 3 : 4 : 5", 4),
        ("0||1 ? 8 : 9", 8),
    ] {
        assert_eq!(
            evaluate(source, &BTreeMap::new()).unwrap(),
            value,
            "{source}"
        );
    }
}
#[test]
fn syntax_checks_every_branch_but_runtime_only_resolves_selected_variables() {
    assert_eq!(evaluate("1 || $missing", &BTreeMap::new()).unwrap(), 1);
    assert!(validate_syntax("1 || $missing", &BTreeMap::new()).is_err());
    for source in [
        "1 || (2+)",
        "1 ? 2 : (3+)",
        "1 ? 2",
        "0&&unknown()",
        "0 ? 2 : \"bad\"",
    ] {
        assert!(
            validate_syntax(source, &BTreeMap::new()).is_err(),
            "{source}"
        );
    }
}
#[test]
fn flat_expressions_use_bounded_arena_evaluation_without_recursive_value_drop() {
    let source = std::iter::repeat_n("1", 1000).collect::<Vec<_>>().join("+");
    assert_eq!(evaluate(&source, &BTreeMap::new()).unwrap(), 1000);
    let too_long = std::iter::repeat_n("1", 3000).collect::<Vec<_>>().join("+");
    assert!(
        evaluate(&too_long, &BTreeMap::new())
            .unwrap_err()
            .contains("work")
    );
    assert!(
        evaluate(
            &format!("{}1{}", "(".repeat(64), ")".repeat(64)),
            &BTreeMap::new()
        )
        .is_err()
    );
}
