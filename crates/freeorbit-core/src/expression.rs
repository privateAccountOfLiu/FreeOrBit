//! Shared bounded expression syntax. Consumers own value semantics and authority.
pub(crate) trait Semantics {
    type Value;
    fn literal(&mut self, source: &str) -> Result<Self::Value, String>;
    fn variable(&mut self, name: &str) -> Result<Self::Value, String>;
    fn unary(&mut self, operator: &str, value: Self::Value) -> Result<Self::Value, String>;
    fn binary(
        &mut self,
        operator: &str,
        left: Self::Value,
        right: Self::Value,
    ) -> Result<Self::Value, String>;
    fn call(&mut self, name: &str, args: Vec<Self::Value>) -> Result<Self::Value, String>;
    fn validate_all_branches(&self) -> bool {
        false
    }
    fn truthy(&mut self, _: &Self::Value) -> Result<bool, String> {
        Err("logical condition requires a numeric value".into())
    }
    fn boolean(&mut self, value: bool) -> Result<Self::Value, String> {
        self.literal(if value { "1" } else { "0" })
    }
    fn maximum_call_arguments(&self, _: &str) -> usize {
        8
    }
    fn array(&mut self, _: Vec<Self::Value>) -> Result<Self::Value, String> {
        Err("array literals are not available in unsigned template expressions".into())
    }
    fn record(&mut self, _: Vec<(String, Self::Value)>) -> Result<Self::Value, String> {
        Err("record literals are not available in unsigned template expressions".into())
    }
    fn key(&mut self, _: &str) -> Result<String, String> {
        Err("quoted record keys are not available in unsigned template expressions".into())
    }
    fn index(&mut self, _: Self::Value, _: Self::Value) -> Result<Self::Value, String> {
        Err("indexed values are not available in unsigned template expressions".into())
    }
    fn member(&mut self, _: Self::Value, _: &str) -> Result<Self::Value, String> {
        Err("member access is not available in unsigned template expressions".into())
    }
}
mod parser;
mod program;
use program::{Key, Node, Program};
/// Grammar is validated before execution. Untaken branches never call semantics.
pub(crate) fn evaluate<S: Semantics>(source: &str, mut semantics: S) -> Result<S::Value, String> {
    parser::parse(source, &semantics)?.evaluate(&mut semantics)
}
/// Check bounded grammar without resolving values or invoking operations.
pub(crate) fn validate<S: Semantics>(source: &str, semantics: &S) -> Result<(), String> {
    parser::parse(source, semantics).map(|_| ())
}
/// Integer-template grammar has no quoted text, so this also preserves the
/// pre-existing eager source contract for expressions without new lazy forms.
pub(crate) fn has_lazy(source: &str) -> bool {
    source.contains("&&") || source.contains("||") || source.contains('?')
}
#[cfg(test)]
mod tests;
