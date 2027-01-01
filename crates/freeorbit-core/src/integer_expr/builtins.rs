//! Value-only layout operations shared by templates and typed scripts.
pub(crate) fn arity(name: &str) -> Option<usize> {
    match name {
        "min" | "max" | "align_up" | "ceil_div" => Some(2),
        "clamp" | "bits" => Some(3),
        _ => None,
    }
}

pub(crate) fn call(name: &str, args: &[i128], syntax_only: bool) -> Result<i128, String> {
    let count = arity(name).ok_or_else(|| format!("unknown integer function {name:?}"))?;
    if args.len() != count {
        return Err(format!("{name} expects {count} integers"));
    }
    // Syntax validation visits dead branches with placeholder variable values.
    if syntax_only {
        return Ok(0);
    }
    let (a, b) = (args[0], args[1]);
    match name {
        "min" => Ok(a.min(b)),
        "max" => Ok(a.max(b)),
        "clamp" if b <= args[2] => Ok(a.clamp(b, args[2])),
        "clamp" => Err("clamp lower bound exceeds upper bound".into()),
        "ceil_div" if a >= 0 && b > 0 => Ok(a / b + i128::from(a % b != 0)),
        "ceil_div" => Err("ceil_div requires a non-negative size and positive divisor".into()),
        "align_up" if a >= 0 && b > 0 && (b & (b - 1)) == 0 => a
            .checked_add((-a) & (b - 1))
            .ok_or_else(|| "align_up overflow".into()),
        "align_up" => {
            Err("align_up requires a non-negative offset and positive power of two".into())
        }
        "bits" if (0..64).contains(&b) && (1..=64 - b).contains(&args[2]) => {
            let value = u64::try_from(a).map_err(|_| "bits requires an unsigned 64-bit value")?;
            Ok(i128::from((value >> b) & (u64::MAX >> (64 - args[2]))))
        }
        "bits" => Err("bits requires 0 <= offset < 64 and 1 <= width <= 64 - offset".into()),
        _ => unreachable!("checked function name"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    #[test]
    fn layout_math_checks_domain_and_respects_lazy_branches() {
        let vars = BTreeMap::new();
        for (expr, expected) in [
            ("0b1000_0001 + 0o17", 144),
            ("1_024 + 0xFF_EE", 66542),
            ("0B10 + 0O7", 9),
            ("min(21,max(5,12))", 12),
            ("clamp(120, 2, 64)", 64),
            ("align_up(17, 16)", 32),
            ("bits(0xF8,3,5)", 31),
            ("ceil_div(18446744073709551615, 2)", 1 << 63),
            ("bits(18446744073709551615,0,64)", u64::MAX),
            ("0 ? bits(1,64,1) : ceil_div(18,3)", 6),
        ] {
            validate_syntax(expr, &vars).unwrap();
            assert_eq!(evaluate(expr, &vars).unwrap(), expected);
            assert_eq!(
                evaluate_signed(expr, &BTreeMap::new()).unwrap(),
                i128::from(expected)
            );
        }
        for expr in [
            "clamp(2, 3, 1)",
            "align_up(18446744073709551615,2)",
            "bits(1,63,2)",
            "bits(1,0,0)",
            "align_up(6,3)",
            "ceil_div(1,0)",
        ] {
            assert!(evaluate(expr, &vars).is_err(), "{expr}");
        }
        for expr in [
            "0 ? unknown(1) : 4",
            "0x_FF",
            "0b1102",
            "0o8",
            "1__024",
            "23_",
            "0 ? 0B_1 : 3",
            "1 || clamp(4,5)",
            "min()",
        ] {
            assert!(validate_syntax(expr, &vars).is_err(), "{expr}");
        }
        let signed = BTreeMap::new();
        assert_eq!(evaluate_signed("max(-20,min(-5,3))", &signed).unwrap(), -5);
        assert!(evaluate_signed("align_up(-1,8)", &signed).is_err());
    }
}
