//! Non-storage statements have lexical/debug observations but no editable range.
use super::*;
impl Parser<'_> {
    pub(super) fn parse_loop_control(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
    ) -> StructureField {
        if self.loop_depth == 0 {
            self.diagnostic(
                &path,
                offset,
                "loop control requires an enclosing ordered loop",
            );
            return invalid_field(field, path, offset);
        }
        let continuing = matches!(field.kind.layout(), TemplateFieldKind::Continue);
        self.loop_flow = Some(if continuing {
            loops::LoopFlow::Continue
        } else {
            loops::LoopFlow::Break
        });
        self.completed_cursor = Some(offset);
        statement(
            field,
            path,
            offset,
            if continuing { "continue" } else { "break" },
            String::new(),
            None,
        )
    }
    pub(super) fn parse_assertion(
        &mut self,
        field: &TemplateField,
        condition: &TemplateValueSource,
        message: Option<&str>,
        base: u64,
        offset: u64,
        path: String,
    ) -> StructureField {
        // An assertion never contributes to a uniform stride. Only evaluate it
        // when materializing the record, with its actual scoped bindings.
        if !self.geometry {
            match self.read_signed_value(base, condition, &path, "assert condition") {
                Ok(0) => {
                    self.diagnostic(
                        &path,
                        offset,
                        message.unwrap_or("template assertion failed"),
                    );
                    return invalid_field(field, path, offset);
                }
                Err(status) => {
                    let mut node = invalid_field(field, path, offset);
                    node.status = status;
                    return node;
                }
                Ok(_) => {}
            }
        }
        self.completed_cursor = Some(offset);
        statement(field, path, offset, "assert", "true".into(), None)
    }
    pub(super) fn parse_local(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
        observed: &mut Option<FieldBinding>,
    ) -> StructureField {
        let TemplateFieldKind::Local { dtype, value } = field.kind.layout() else {
            unreachable!()
        };
        let dtype = *dtype;
        if self.geometry
            && !value
                .expr
                .as_deref()
                .is_some_and(crate::expression::has_lazy)
            && opaque_value(&self.scalar_scopes, value)
        {
            self.completed_cursor = Some(offset);
            return statement(field, path, offset, "local", String::new(), None);
        }
        match self.read_signed_value(base, value, &path, "local value") {
            Ok(value) if crate::named_types::integer_fits(dtype, value) => {
                self.completed_cursor = Some(offset);
                let raw_type = dtype.raw_integer_type().expect("compiled local integer");
                let mask = u64::MAX >> (64 - dtype.size() * 8);
                *observed = Some(FieldBinding::Scalar(bindings::BoundScalar {
                    raw_type,
                    declared_type: dtype,
                    bits: value as u64 & mask,
                    local: true,
                }));
                statement(field, path, offset, "local", value.to_string(), Some(dtype))
            }
            Ok(_) => {
                self.diagnostic(
                    &path,
                    offset,
                    "local value does not fit its declared integer type",
                );
                invalid_field(field, path, offset)
            }
            Err(status) => {
                let mut node = invalid_field(field, path, offset);
                node.status = status;
                node
            }
        }
    }
    pub(super) fn parse_assign(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
    ) -> StructureField {
        let TemplateFieldKind::Assign { target, value } = field.kind.layout() else {
            unreachable!()
        };
        // Stateful records need ordered execution; a random-access page cannot
        // silently replay or publish mutations to captured outer variables.
        if self.geometry {
            self.diagnostic(
                &path,
                offset,
                "assignment requires ordered record execution",
            );
            return invalid_field(field, path, offset);
        }
        let destination = self
            .scalar_scopes
            .iter()
            .rposition(|s| s.contains_key(target));
        let bound = destination
            .and_then(|index| self.scalar_scopes[index][target].as_ref()?.scalar())
            .filter(|bound| bound.local);
        let Some(bound) = bound else {
            self.diagnostic(
                &path,
                offset,
                "assignment target must be an earlier integer local in the nearest lexical scope",
            );
            return invalid_field(field, path, offset);
        };
        let evaluated = match self.read_signed_value(base, value, &path, "assignment value") {
            Ok(value) => value,
            Err(status) => {
                let mut node = invalid_field(field, path, offset);
                node.status = status;
                return node;
            }
        };
        if !crate::named_types::integer_fits(bound.declared_type, evaluated) {
            self.diagnostic(
                &path,
                offset,
                "assignment value does not fit its declared integer type",
            );
            return invalid_field(field, path, offset);
        }
        let mask = u64::MAX >> (64 - bound.declared_type.size() * 8);
        let updated = bindings::BoundScalar {
            bits: evaluated as u64 & mask,
            ..bound
        };
        self.scalar_scopes[destination.expect("resolved local")]
            .insert(target.clone(), Some(FieldBinding::Scalar(updated)));
        self.completed_cursor = Some(offset);
        let node = statement(
            field,
            path,
            offset,
            "assign",
            evaluated.to_string(),
            Some(bound.declared_type),
        );
        if let Some(control) = &mut self.control
            && let Some(debugger) = &mut control.debugger
        {
            debugger.assign_local(target, &node);
        }
        node
    }
    pub(super) fn parse_seek(
        &mut self,
        field: &TemplateField,
        value: &TemplateValueSource,
        relative: bool,
        base: u64,
        offset: u64,
        path: String,
    ) -> StructureField {
        if self.geometry {
            self.diagnostic(
                &path,
                offset,
                "cursor statements cannot establish a uniform item stride",
            );
            return invalid_field(field, path, offset);
        }
        let evaluated = match self.read_signed_value(base, value, &path, "cursor position") {
            Ok(value) => value,
            Err(status) => {
                let mut node = invalid_field(field, path, offset);
                node.status = status;
                return node;
            }
        };
        let result = Some(evaluated)
            .and_then(|value| {
                if relative {
                    i128::from(offset).checked_add(value)
                } else {
                    Some(value)
                }
            })
            .and_then(|value| u64::try_from(value).ok())
            .filter(|next| self.in_read_window(*next, 0) && *next <= self.view.len());
        let Some(next) = result else {
            self.diagnostic(
                &path,
                offset,
                "cursor target is outside the containing storage or overflows",
            );
            return invalid_field(field, path, offset);
        };
        self.completed_cursor = Some(next);
        statement(
            field,
            path,
            offset,
            "seek",
            format!("0x{offset:X} → 0x{next:X}"),
            None,
        )
    }
}
fn statement(
    field: &TemplateField,
    path: String,
    offset: u64,
    kind: &str,
    value: String,
    dtype: Option<ScalarType>,
) -> StructureField {
    StructureField {
        name: field.name.clone(),
        r#type: kind.into(),
        description: field.description.clone(),
        value,
        offset,
        size: 0,
        path,
        children: vec![],
        status: FieldStatus::Complete,
        dtype,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}
fn opaque_value(scopes: &[FieldBindings], value: &TemplateValueSource) -> bool {
    fn opaque(scopes: &[FieldBindings], field: &str, members: &[String]) -> bool {
        let Some(scope) = scopes.iter().rev().find(|scope| scope.contains_key(field)) else {
            return false;
        };
        let mut binding = &scope[field];
        for id in members {
            match binding {
                None => return true,
                Some(FieldBinding::Members(m)) => {
                    let Some(child) = m.get(id) else {
                        return false;
                    };
                    binding = child;
                }
                _ => return false,
            }
        }
        binding.is_none()
    }
    (value
        .field
        .as_deref()
        .is_some_and(|id| opaque(scopes, id, &value.members))
        || value.field.is_none() && !value.view_length)
        || value.sources.values().any(|source| {
            source.cursor
                || source
                    .field
                    .as_deref()
                    .is_some_and(|id| opaque(scopes, id, &source.members))
                || source.field.is_none() && !source.view_length
        })
}
