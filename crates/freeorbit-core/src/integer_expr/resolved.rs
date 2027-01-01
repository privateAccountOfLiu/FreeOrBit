//! Deferred input resolution shares the existing checked numeric semantics.
use super::*;
pub(super) struct Resolved<S, F> {
    pub math: S,
    pub resolve: F,
}
impl<S: Semantics, F: FnMut(&str) -> Result<S::Value, String>> Semantics for Resolved<S, F> {
    type Value = S::Value;
    fn literal(&mut self, text: &str) -> Result<Self::Value, String> {
        self.math.literal(text)
    }
    fn variable(&mut self, name: &str) -> Result<Self::Value, String> {
        (self.resolve)(name)
    }
    fn unary(&mut self, op: &str, value: Self::Value) -> Result<Self::Value, String> {
        self.math.unary(op, value)
    }
    fn binary(
        &mut self,
        op: &str,
        left: Self::Value,
        right: Self::Value,
    ) -> Result<Self::Value, String> {
        self.math.binary(op, left, right)
    }
    fn call(&mut self, name: &str, args: Vec<Self::Value>) -> Result<Self::Value, String> {
        self.math.call(name, args)
    }
    fn truthy(&mut self, value: &Self::Value) -> Result<bool, String> {
        self.math.truthy(value)
    }
}
