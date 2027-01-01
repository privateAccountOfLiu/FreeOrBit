use super::*;
#[test]
fn boolean_operators_skip_faults_and_logical_not_is_a_typed_operation() {
    let fixture = run(include_str!(
        "../../../../examples/scripts/short-circuit.fobscript"
    ))
    .unwrap();
    assert_eq!(fixture.values["width"], unsigned(2));
    assert_eq!(fixture.values["flag"], unsigned(1));
    let result=run("let a 0 && (1/0)\nlet b 1 || $undefined\nlet c !0\nlet d !-1\nlet e 0.5 && -2\nlet f 0 || 3 && 4").unwrap();
    for (name, n) in [("a", 0), ("b", 1), ("c", 1), ("d", 0), ("e", 1), ("f", 1)] {
        assert_eq!(result.values[name], unsigned(n));
    }
    for source in ["1&&1/0", "0||1/0", "![]", "[1] || 2", "\"yes\" && 2"] {
        invalid(source);
    }
}
#[test]
fn conditional_values_preserve_selected_types_without_allocating_or_indexing_other_branch() {
    let result = run(r#"let a 1 ? "selected" : bytes(999)
let b 0 ? [1][999] : {name:"record",items:[1,2]}
let c 0 ? $missing : -7
let d 1 ? 1.25 : 1/0
let e 0 ? 1 : 1 ? 2 : 3"#)
    .unwrap();
    assert_eq!(result.values["a"], text("selected"));
    assert_eq!(result.values["c"], signed(-7));
    assert!(matches!(result.values["b"], ScriptValue::Record { .. }));
    assert_eq!(
        result.values["d"],
        ScriptValue::Float {
            value: "1.25".into()
        }
    );
    assert_eq!(result.values["e"], unsigned(2));
    for source in [
        "1 ? [1][999] : 0",
        "0 ? 0 : bytes(999)",
        "1 ? 2 : (3+)",
        "1|| (",
    ] {
        invalid(source);
    }
}
