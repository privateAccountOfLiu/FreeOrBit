//! One unsigned expression boundary for raw reads, cached lexical observations
//! and immutable view metadata. A failed binding never falls back to byte IO.
use super::*;

impl Parser<'_> {
    pub(super) fn read_expression_source(
        &mut self,
        base: u64,
        source: ExpressionRead<'_>,
        path: &str,
        label: &str,
    ) -> Result<u64, FieldStatus> {
        if source.expression.is_some_and(crate::expression::has_lazy) {
            return self
                .read_lazy_expression(base, &source, path, label, false)
                .map(|value| value as u64);
        }
        let values = self.expression_values(base, &source, path, label, false)?;
        let Some(expression) = source.expression else {
            return Ok(values["raw"] as u64);
        };
        let variables = values
            .into_iter()
            .map(|(key, value)| (key, value as u64))
            .collect();
        crate::integer_expr::evaluate(expression, &variables).map_err(|message| {
            self.diagnostic(
                path,
                base.saturating_add(source.at),
                &format!("{label} expression: {message}"),
            );
            FieldStatus::Invalid
        })
    }

    pub(super) fn read_signed_value(
        &mut self,
        base: u64,
        source: &TemplateValueSource,
        path: &str,
        label: &str,
    ) -> Result<i128, FieldStatus> {
        let input = ExpressionRead {
            at: source.at,
            dtype: source.dtype,
            field: source.field.as_deref(),
            members: &source.members,
            view_length: source.view_length,
            raw_base: source.base,
            expression: source.expr.as_deref(),
            sources: &source.sources,
        };
        let value = if source
            .expr
            .as_deref()
            .is_some_and(crate::expression::has_lazy)
        {
            self.read_lazy_expression(base, &input, path, label, true)?
        } else {
            let values = self.expression_values(base, &input, path, label, true)?;
            match source.expr.as_deref() {
                Some(expr) => {
                    crate::integer_expr::evaluate_signed(expr, &values).map_err(|message| {
                        self.diagnostic(path, base, &format!("{label} expression: {message}"));
                        FieldStatus::Invalid
                    })?
                }
                None => values["raw"],
            }
        };
        value
            .checked_mul(i128::from(source.scale))
            .and_then(|v| v.checked_add(i128::from(source.add)))
            .ok_or_else(|| {
                self.diagnostic(path, base, &format!("{label} transformation overflow"));
                FieldStatus::Invalid
            })
    }

    fn expression_values(
        &mut self,
        base: u64,
        source: &ExpressionRead<'_>,
        path: &str,
        label: &str,
        signed: bool,
    ) -> Result<BTreeMap<String, i128>, FieldStatus> {
        let mut values = BTreeMap::new();
        values.insert(
            "raw".to_owned(),
            self.expression_input("raw", base, source, path, label, signed)?,
        );
        for name in source.sources.keys() {
            values.insert(
                name.clone(),
                self.expression_input(name, base, source, path, label, signed)?,
            );
        }
        Ok(values)
    }
    fn expression_input(
        &mut self,
        name: &str,
        base: u64,
        source: &ExpressionRead<'_>,
        path: &str,
        label: &str,
        signed: bool,
    ) -> Result<i128, FieldStatus> {
        let (at, dtype, field, members, view_length, cursor, raw_base) = if name == "raw" {
            (
                source.at,
                source.dtype,
                source.field,
                source.members,
                source.view_length,
                false,
                source.raw_base,
            )
        } else {
            let Some(extra) = source.sources.get(name) else {
                self.diagnostic(path, base, "undefined expression input");
                return Err(FieldStatus::Invalid);
            };
            (
                extra.at,
                extra.dtype,
                extra.field.as_deref(),
                extra.members.as_slice(),
                extra.view_length,
                extra.cursor,
                extra.base,
            )
        };
        if cursor {
            if self.geometry {
                self.diagnostic(path, base, "item cursor is not an invariant layout input");
                return Err(FieldStatus::Invalid);
            }
            return Ok(i128::from(self.expression_cursor));
        }
        if view_length {
            return Ok(i128::from(self.initial_binding.length));
        }
        if let Some(id) = field {
            return self.resolve_bound_integer((id, members), dtype, base, path, label, signed);
        }
        let bits = self.read_unsigned_source(
            source_base(base, raw_base),
            at,
            dtype.raw_integer_type().unwrap_or(dtype),
            path,
            label,
        )?;
        integer(bits, dtype, signed).ok_or_else(|| {
            self.diagnostic(path, base, "expression input must be nonnegative");
            FieldStatus::Invalid
        })
    }
    fn read_lazy_expression(
        &mut self,
        base: u64,
        source: &ExpressionRead<'_>,
        path: &str,
        label: &str,
        signed: bool,
    ) -> Result<i128, FieldStatus> {
        let mut values = BTreeMap::<String, i128>::new();
        let mut input_failure = None;
        let mut resolve = |name: &str| -> Result<i128, String> {
            if let Some(value) = values.get(name) {
                return Ok(*value);
            }
            let value = self
                .expression_input(name, base, source, path, label, signed)
                .map_err(|status| {
                    input_failure = Some(status);
                    "expression input is unavailable".to_owned()
                })?;
            values.insert(name.to_owned(), value);
            Ok(value)
        };
        let expression = source.expression.expect("lazy expression");
        let evaluated = if signed {
            crate::integer_expr::evaluate_signed_resolved(expression, resolve)
        } else {
            crate::integer_expr::evaluate_resolved(expression, |name| {
                resolve(name).and_then(|v| {
                    u64::try_from(v).map_err(|_| "expression input must be nonnegative".into())
                })
            })
            .map(i128::from)
        };
        evaluated.map_err(|message| {
            if let Some(status) = input_failure {
                return status;
            }
            self.diagnostic(
                path,
                base.saturating_add(source.at),
                &format!("{label} expression: {message}"),
            );
            FieldStatus::Invalid
        })
    }

    fn resolve_bound_integer(
        &mut self,
        reference: (&str, &[String]),
        dtype: ScalarType,
        base: u64,
        path: &str,
        label: &str,
        signed: bool,
    ) -> Result<i128, FieldStatus> {
        let (id, members) = reference;
        let raw_type = dtype.raw_integer_type().expect("compiled integer binding");
        let value = bindings::resolve(&self.scalar_scopes, id, members)
            .filter(|bound| bound.raw_type == raw_type)
            .map(|bound| bound.bits)
            .ok_or_else(|| {
                let reference = if members.is_empty() {
                    format!("`{id}`")
                } else {
                    format!(
                        "`{id}` → {}",
                        members
                            .iter()
                            .map(|m| format!("`{m}`"))
                            .collect::<Vec<_>>()
                            .join(" → ")
                    )
                };
                self.diagnostic(
                    path,
                    base,
                    &format!(
                        "{label} requires an earlier field {reference} with raw type {}",
                        raw_type.name()
                    ),
                );
                FieldStatus::Invalid
            })?;
        let Some(value) = integer(value, dtype, signed) else {
            self.diagnostic(
                path,
                base,
                &format!("{label} expression binding `{id}` must be nonnegative"),
            );
            return Err(FieldStatus::Invalid);
        };
        Ok(value)
    }
}

fn integer(bits: u64, dtype: ScalarType, signed: bool) -> Option<i128> {
    let negative =
        dtype.raw_integer_type()? != dtype && bits & (1u64 << (dtype.size() * 8 - 1)) != 0;
    if negative {
        signed.then(|| i128::from(bits) - (1i128 << (dtype.size() * 8)))
    } else {
        Some(i128::from(bits))
    }
}
