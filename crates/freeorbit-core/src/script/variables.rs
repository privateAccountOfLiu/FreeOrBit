//! One retained-value budget across active and suspended local scopes.
use super::lazy_arrays::{LazyArray, MAX_LAZY_ARRAYS};
use super::value::{MAX_SCRIPT_VALUE_BYTES, MAX_SCRIPT_VARIABLES, ScriptValue, value_error};
use super::{ScriptError, operations::valid_variable_name};
use std::{cell::RefCell, collections::BTreeMap, ops::Deref, rc::Rc};

#[derive(Default)]
struct Budget {
    bytes: usize,
    count: usize,
    arrays: usize,
}
#[derive(Default)]
pub(super) struct Variables {
    values: BTreeMap<String, ScriptValue>,
    arrays: BTreeMap<String, LazyArray>,
    unsigned: BTreeMap<String, u64>,
    bytes: usize,
    budget: Rc<RefCell<Budget>>,
    types: Rc<crate::NamedScalarRegistry>,
    namespace: String,
    position: Option<super::position::Position>,
}
impl Deref for Variables {
    type Target = BTreeMap<String, u64>;
    fn deref(&self) -> &Self::Target {
        &self.unsigned
    }
}
impl Variables {
    pub fn with_types(types: Rc<crate::NamedScalarRegistry>) -> Self {
        Self {
            types,
            namespace: String::new(),
            position: None,
            values: BTreeMap::new(),
            arrays: BTreeMap::new(),
            unsigned: BTreeMap::new(),
            bytes: 0,
            budget: Rc::new(RefCell::new(Budget::default())),
        }
    }
    pub fn types(&self) -> &crate::NamedScalarRegistry {
        &self.types
    }
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
    pub fn position(&self) -> Option<super::position::Position> {
        self.position
    }
    pub fn set_position(&mut self, position: Option<super::position::Position>) {
        self.position = position;
    }
    pub fn set_namespace(&mut self, namespace: &str) {
        if self.namespace != namespace {
            self.namespace.clear();
            self.namespace.push_str(namespace)
        }
    }
    pub fn type_name(&self, name: &str) -> Result<String, crate::NamedTypeError> {
        self.types.scoped_name(&self.namespace, name)
    }
    pub fn scope(&self) -> Self {
        Self {
            budget: self.budget.clone(),
            types: self.types.clone(),
            namespace: self.namespace.clone(),
            position: self.position,
            values: BTreeMap::new(),
            arrays: BTreeMap::new(),
            unsigned: BTreeMap::new(),
            bytes: 0,
        }
    }
    pub fn values(&self) -> &BTreeMap<String, ScriptValue> {
        &self.values
    }
    pub fn unsigned_values(&self) -> &BTreeMap<String, u64> {
        &self.unsigned
    }
    pub fn array(&mut self, name: &str, line: usize) -> Result<&mut LazyArray, ScriptError> {
        self.arrays
            .get_mut(name)
            .ok_or_else(|| value_error(line, format!("unknown array view {name:?}")))
    }

    pub fn bind_array(
        &mut self,
        name: &str,
        array: LazyArray,
        line: usize,
    ) -> Result<(), ScriptError> {
        if !valid_variable_name(name) || name.len() > 128 || self.values.contains_key(name) {
            return Err(value_error(
                line,
                "array view needs an unused variable identifier of at most 128 bytes",
            ));
        }
        let old = self
            .arrays
            .get(name)
            .map_or(0, |array| name.len() + array.retained_bytes());
        let new = name.len().saturating_add(array.retained_bytes());
        let mut budget = self.budget.borrow_mut();
        if old == 0 && budget.arrays >= MAX_LAZY_ARRAYS {
            return Err(value_error(
                line,
                format!("at most {MAX_LAZY_ARRAYS} array views across active scopes"),
            ));
        }
        budget.bytes = (budget.bytes - old)
            .checked_add(new)
            .filter(|bytes| *bytes <= MAX_SCRIPT_VALUE_BYTES)
            .ok_or(ScriptError::ValueBytesLimit {
                limit: MAX_SCRIPT_VALUE_BYTES,
            })?;
        budget.arrays += usize::from(old == 0);
        self.bytes = self.bytes - old + new;
        self.arrays.insert(name.into(), array);
        Ok(())
    }

    pub fn close_array(&mut self, name: &str, line: usize) -> Result<(), ScriptError> {
        let array = self
            .arrays
            .remove(name)
            .ok_or_else(|| value_error(line, format!("unknown array view {name:?}")))?;
        let bytes = name.len() + array.retained_bytes();
        self.bytes -= bytes;
        let mut budget = self.budget.borrow_mut();
        budget.bytes -= bytes;
        budget.arrays -= 1;
        Ok(())
    }
    pub fn assign(
        &mut self,
        name: String,
        value: ScriptValue,
        line: usize,
    ) -> Result<(), ScriptError> {
        if matches!(
            value,
            ScriptValue::Array { .. } | ScriptValue::Record { .. }
        ) {
            value
                .validate()
                .map_err(|message| value_error(line, message))?;
        }
        if self.arrays.contains_key(&name) {
            return Err(value_error(
                line,
                "cannot overwrite an array view with a value; close it first",
            ));
        }
        if !valid_variable_name(&name) || name.len() > 128 {
            return Err(value_error(
                line,
                "variable name must be an identifier of at most 128 bytes",
            ));
        }
        let existing = self.values.get(&name);
        let old = existing.map_or(0, |value| name.len() + value.retained_bytes() + 64);
        let new = name
            .len()
            .checked_add(value.retained_bytes())
            .and_then(|bytes| bytes.checked_add(64))
            .ok_or(ScriptError::ValueBytesLimit {
                limit: MAX_SCRIPT_VALUE_BYTES,
            })?;
        let mut budget = self.budget.borrow_mut();
        let bytes = budget.bytes - old;
        let count = budget.count + usize::from(existing.is_none());
        if count > MAX_SCRIPT_VARIABLES {
            return Err(ScriptError::VariableCountLimit {
                limit: MAX_SCRIPT_VARIABLES,
            });
        }
        let next = bytes
            .checked_add(new)
            .filter(|bytes| *bytes <= MAX_SCRIPT_VALUE_BYTES)
            .ok_or(ScriptError::ValueBytesLimit {
                limit: MAX_SCRIPT_VALUE_BYTES,
            })?;
        budget.bytes = next;
        budget.count = count;
        self.bytes = self.bytes - old + new;
        if let ScriptValue::Unsigned { value } = &value {
            self.unsigned.insert(name.clone(), *value);
        } else {
            self.unsigned.remove(&name);
        }
        self.values.insert(name, value);
        Ok(())
    }
}
impl Drop for Variables {
    fn drop(&mut self) {
        let mut budget = self.budget.borrow_mut();
        budget.bytes -= self.bytes;
        budget.count -= self.values.len();
        budget.arrays -= self.arrays.len();
    }
}
