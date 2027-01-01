use serde::{Deserialize, Serialize};

/// Comparison shared by bounded script branches and declarative template
/// conditions. Values are unsigned so ordering is deterministic across hosts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOp {
    #[default]
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl ComparisonOp {
    pub(crate) fn from_operator(operator: &str) -> Option<Self> {
        Some(match operator {
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            _ => return None,
        })
    }

    pub(crate) fn operator(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }

    pub fn evaluate(self, left: u64, right: u64) -> bool {
        self.evaluate_ordering(left.cmp(&right))
    }

    pub(crate) fn evaluate_i128(self, left: i128, right: i128) -> bool {
        self.evaluate_ordering(left.cmp(&right))
    }

    fn evaluate_ordering(self, ordering: std::cmp::Ordering) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        match self {
            Self::Eq => ordering == Equal,
            Self::Ne => ordering != Equal,
            Self::Lt => ordering == Less,
            Self::Le => ordering != Greater,
            Self::Gt => ordering == Greater,
            Self::Ge => ordering != Less,
        }
    }

    pub(crate) fn from_script_command(command: &str) -> Option<Self> {
        match command {
            "if_eq" => Some(Self::Eq),
            "if_ne" => Some(Self::Ne),
            "if_lt" => Some(Self::Lt),
            "if_le" => Some(Self::Le),
            "if_gt" => Some(Self::Gt),
            "if_ge" => Some(Self::Ge),
            _ => None,
        }
    }

    pub(crate) fn is_eq(&self) -> bool {
        *self == Self::Eq
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_is_unsigned_and_serializes_with_stable_names() {
        assert!(ComparisonOp::Gt.evaluate(u64::MAX, 0));
        assert!(!ComparisonOp::Lt.evaluate(u64::MAX, 0));
        assert!(ComparisonOp::Le.evaluate(7, 7));
        assert!(!ComparisonOp::Ne.evaluate(7, 7));
        assert!(ComparisonOp::Lt.evaluate_i128(-1, 0));
        assert!(ComparisonOp::Gt.evaluate_i128(i128::from(u64::MAX), i128::from(i64::MAX)));
        assert_eq!(serde_json::to_string(&ComparisonOp::Ge).unwrap(), "\"ge\"");
        assert_eq!(
            serde_json::from_str::<ComparisonOp>("\"lt\"").unwrap(),
            ComparisonOp::Lt
        );
    }
}
