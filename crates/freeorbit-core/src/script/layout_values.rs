//! Field-only values for programmable layouts. Captured scopes share the same
//! retained-value budget as caller/callee locals; there is no unmetered cache.
use super::{ScriptError, ScriptValue, value::value_error, variables::Variables};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct LayoutValues {
    groups: Vec<Group>,
}
struct Group {
    name: String,
    depth: usize,
    layout: bool,
    array: bool,
    fields: Variables,
    repeated: BTreeSet<String>,
}
impl Group {
    fn into_value(self, line: usize) -> Result<ScriptValue, ScriptError> {
        // A bounded transient copy transfers values out of their metered scope.
        // Dropping that scope releases its charge before the parent retains it.
        let value = if self.array {
            self.fields
                .values()
                .get("items")
                .cloned()
                .unwrap_or_else(|| ScriptValue::Array { values: Vec::new() })
        } else {
            ScriptValue::Record {
                fields: self.fields.values().clone(),
            }
        };
        value
            .validate()
            .map_err(|message| value_error(line, message))?;
        Ok(value)
    }
}
impl LayoutValues {
    pub fn active(&self) -> bool {
        !self.groups.is_empty()
    }
    pub fn begin(
        &mut self,
        name: &str,
        depth: usize,
        variables: &Variables,
        layout: bool,
        array: bool,
    ) {
        self.groups.push(Group {
            name: name.into(),
            depth,
            layout,
            array,
            fields: variables.scope(),
            repeated: BTreeSet::new(),
        });
    }
    pub fn observe(
        &mut self,
        name: &str,
        value: &ScriptValue,
        line: usize,
    ) -> Result<(), ScriptError> {
        let Some(group) = self.groups.last_mut() else {
            return Ok(());
        };
        if group.array {
            let mut values = match group.fields.values().get("items") {
                Some(ScriptValue::Array { values }) => values.clone(),
                None => Vec::new(),
                _ => unreachable!("array capture retains only its item list"),
            };
            values.push(value.clone());
            return group
                .fields
                .assign("items".into(), ScriptValue::Array { values }, line);
        }
        let value = if let Some(previous) = group.fields.values().get(name) {
            let values = if group.repeated.contains(name) {
                let ScriptValue::Array { values } = previous else {
                    unreachable!("repeated field capture is an array")
                };
                let mut values = values.clone();
                values.push(value.clone());
                values
            } else {
                group.repeated.insert(name.into());
                vec![previous.clone(), value.clone()]
            };
            ScriptValue::Array { values }
        } else {
            value.clone()
        };
        group.fields.assign(name.into(), value, line)
    }
    pub fn close_to(&mut self, depth: usize, line: usize) -> Result<(), ScriptError> {
        while self.groups.last().is_some_and(|group| group.depth > depth) {
            if self.groups.last().is_some_and(|group| group.layout) {
                return Err(value_error(
                    line,
                    "cannot unwind a layout as an ordinary group",
                ));
            }
            let group = self.groups.pop().expect("open captured group checked");
            let name = group.name.clone();
            self.observe(&name, &group.into_value(line)?, line)?;
        }
        Ok(())
    }
    pub fn finish(&mut self, depth: usize, line: usize) -> Result<ScriptValue, ScriptError> {
        if self
            .groups
            .last()
            .is_none_or(|group| !group.layout || group.depth != depth)
        {
            return Err(value_error(
                line,
                "layout return does not match its observed group",
            ));
        }
        let group = self.groups.pop().expect("layout group checked");
        let name = group.name.clone();
        let value = group.into_value(line)?;
        self.observe(&name, &value, line)?;
        Ok(value)
    }
}
