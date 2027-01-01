//! Checked wide intermediates for non-storage locals and relative cursor moves.
//! Parsing, expression depth/work and call rejection share the common grammar.
use super::*;

pub(crate) fn evaluate(source: &str, variables: &BTreeMap<String, i128>) -> Result<i128, String> {
    expression::evaluate(
        source,
        Signed {
            variables,
            syntax_only: false,
        },
    )
}
pub(crate) fn evaluate_resolved(
    source: &str,
    resolve: impl FnMut(&str) -> Result<i128, String>,
) -> Result<i128, String> {
    expression::evaluate(
        source,
        Resolved {
            math: Signed {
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
    let variables = variables.keys().map(|name| (name.clone(), 0)).collect();
    expression::evaluate(
        source,
        Signed {
            variables: &variables,
            syntax_only: true,
        },
    )
    .map(|_| ())
}
struct Signed<'a> {
    variables: &'a BTreeMap<String, i128>,
    syntax_only: bool,
}
impl Semantics for Signed<'_> {
    type Value = i128;
    fn validate_all_branches(&self) -> bool {
        self.syntax_only
    }
    fn truthy(&mut self, value: &i128) -> Result<bool, String> {
        Ok(*value != 0)
    }
    fn literal(&mut self, source: &str) -> Result<i128, String> {
        source
            .strip_prefix("0x")
            .or_else(|| source.strip_prefix("0X"))
            .map_or_else(|| source.parse(), |hex| i128::from_str_radix(hex, 16))
            .map_err(|_| format!("invalid checked integer {source:?}"))
    }
    fn variable(&mut self, name: &str) -> Result<i128, String> {
        self.variables
            .get(name)
            .copied()
            .ok_or_else(|| format!("undefined variable {name:?}"))
    }
    fn unary(&mut self, op: &str, value: i128) -> Result<i128, String> {
        match op {
            "+" => Some(value),
            "!" => Some(i128::from(value == 0)),
            "-" => value.checked_neg(),
            "~" => Some(!value),
            _ => None,
        }
        .ok_or_else(|| "invalid unary integer operation or overflow".into())
    }
    fn binary(&mut self, op: &str, left: i128, right: i128) -> Result<i128, String> {
        if self.syntax_only {
            return Ok(0);
        }
        let compared = match op {
            "==" => Some(left == right),
            "!=" => Some(left != right),
            "<" => Some(left < right),
            "<=" => Some(left <= right),
            ">" => Some(left > right),
            ">=" => Some(left >= right),
            _ => None,
        };
        if let Some(value) = compared {
            return Ok(i128::from(value));
        }
        match op {
            "+" => left.checked_add(right),
            "-" => left.checked_sub(right),
            "*" => left.checked_mul(right),
            "/" => left.checked_div(right),
            "%" => left.checked_rem(right),
            "&" => Some(left & right),
            "|" => Some(left | right),
            "^" => Some(left ^ right),
            "<<" if (0..64).contains(&right) => left.checked_mul(1i128 << right),
            ">>" if (0..64).contains(&right) => Some(left >> right),
            _ => None,
        }
        .ok_or_else(|| {
            format!("invalid {op} operation: overflow, zero divisor or shift outside 0..63")
        })
    }
    fn call(&mut self, _: &str, _: Vec<i128>) -> Result<i128, String> {
        Err("calls are not available in checked template expressions".into())
    }
}
