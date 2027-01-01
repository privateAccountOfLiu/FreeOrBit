//! Bounded unsigned semantics; syntax is shared with typed script expressions.
use crate::expression::{self, Semantics};
use std::collections::BTreeMap;
pub(crate) mod builtins;
mod resolved;
mod signed;
use resolved::Resolved;
pub(crate) use signed::{
    evaluate as evaluate_signed, evaluate_resolved as evaluate_signed_resolved,
    validate_syntax as validate_signed_syntax,
};

pub(crate) fn evaluate(source: &str, variables: &BTreeMap<String, u64>) -> Result<u64, String> {
    expression::evaluate(
        source,
        Unsigned {
            variables,
            syntax_only: false,
        },
    )
}
pub(crate) fn evaluate_resolved(
    source: &str,
    resolve: impl FnMut(&str) -> Result<u64, String>,
) -> Result<u64, String> {
    expression::evaluate(
        source,
        Resolved {
            math: Unsigned {
                variables: &BTreeMap::new(),
                syntax_only: false,
            },
            resolve,
        },
    )
}
pub(crate) fn validate_syntax(
    source: &str,
    variables: &BTreeMap<String, u64>,
) -> Result<(), String> {
    expression::evaluate(
        source,
        Unsigned {
            variables,
            syntax_only: true,
        },
    )
    .map(|_| ())
}
struct Unsigned<'a> {
    variables: &'a BTreeMap<String, u64>,
    syntax_only: bool,
}
impl Semantics for Unsigned<'_> {
    type Value = u64;
    fn validate_all_branches(&self) -> bool {
        self.syntax_only
    }
    fn truthy(&mut self, value: &u64) -> Result<bool, String> {
        Ok(*value != 0)
    }
    fn literal(&mut self, source: &str) -> Result<u64, String> {
        let (digits, radix) = crate::expression::integer_literal(source)?;
        u64::from_str_radix(&digits, radix)
            .map_err(|_| format!("invalid unsigned 64-bit integer {source:?}"))
    }
    fn variable(&mut self, name: &str) -> Result<u64, String> {
        self.variables
            .get(name)
            .copied()
            .ok_or_else(|| format!("undefined variable {name:?}"))
    }
    fn unary(&mut self, operator: &str, value: u64) -> Result<u64, String> {
        match operator {
            "+" => Ok(value),
            "!" => Ok(u64::from(value == 0)),
            "~" => Ok(if self.syntax_only { 0 } else { !value }),
            _ => Err("expected unsigned value".into()),
        }
    }
    fn binary(&mut self, operator: &str, value: u64, rhs: u64) -> Result<u64, String> {
        if self.syntax_only {
            return Ok(0);
        }
        if let Some(op) = crate::ComparisonOp::from_operator(operator) {
            return Ok(u64::from(op.evaluate(value, rhs)));
        }
        match operator {
            "+" => value.checked_add(rhs), "-" => value.checked_sub(rhs),
            "*" => value.checked_mul(rhs), "/" => value.checked_div(rhs), "%" => value.checked_rem(rhs),
            "&" => Some(value & rhs), "|" => Some(value | rhs), "^" => Some(value ^ rhs),
            "<<" if rhs < 64 => u64::try_from(u128::from(value) << rhs).ok(),
            ">>" if rhs < 64 => Some(value >> rhs), _ => None,
        }.ok_or_else(|| format!("invalid {operator} operation: overflow, underflow, zero divisor or shift outside 0..63"))
    }
    fn call(&mut self, name: &str, args: Vec<u64>) -> Result<u64, String> {
        let args = args.into_iter().map(i128::from).collect::<Vec<_>>();
        u64::try_from(builtins::call(name, &args, self.syntax_only)?)
            .map_err(|_| format!("{name} result outside unsigned 64-bit range"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_associativity_and_bit_fields() {
        let vars = BTreeMap::from([("base".into(), 0x100), ("count".into(), 3)]);
        for (expression, expected) in [
            ("$base + $count * 16", 0x130),
            ("(1+2)*16", 48),
            ("20-3-2", 15),
            ("32/4/2", 4),
            ("1 << 2 + 1", 8),
            ("0xAB >> 4 & 0xF", 10),
            ("1 | 2 ^ 3 & 4", 3),
            ("~0 & 255", 255),
            ("17 % 5", 2),
            ("(0x83 ^ 128) < 4", 1),
            ("2 << 1 >= 4", 1),
            ("7 & 1 == 0", 0),
            ("(7 & 1) != 0", 1),
            ("+1", 1),
            ("18446744073709551615", u64::MAX),
        ] {
            assert_eq!(
                evaluate(expression, &vars).unwrap(),
                expected,
                "{expression}"
            );
        }
    }

    #[test]
    fn malformed_and_unbounded_expressions_are_errors() {
        let vars = BTreeMap::new();
        for expression in [
            "",
            "1 2",
            "1+",
            "(1",
            "1)",
            "-1",
            "$missing",
            "0x",
            "你好",
            "1/0",
            "1%0",
            "0-1",
            "1<<64",
            "1>>64",
            "18446744073709551615+1",
            "18446744073709551615*2",
            "18446744073709551615<<1",
        ] {
            assert!(evaluate(expression, &vars).is_err(), "{expression}");
        }
        assert!(evaluate(&format!("{}1{}", "(".repeat(1000), ")".repeat(1000)), &vars).is_err());
        assert!(evaluate(&format!("{}1", "+".repeat(1000)), &vars).is_err());
        assert!(evaluate(&format!("1{}", "+1".repeat(5000)), &vars).is_err());
    }

    #[test]
    fn syntax_validation_does_not_evaluate_runtime_values() {
        let vars = BTreeMap::from([("raw".into(), 0)]);
        assert!(validate_syntax("100 / $raw - 1", &vars).is_ok());
        assert!(evaluate("100 / $raw - 1", &vars).is_err());
        for invalid in ["$missing + 1", "1 +", "(1", "1 2"] {
            assert!(validate_syntax(invalid, &vars).is_err(), "{invalid}");
        }
    }
}
