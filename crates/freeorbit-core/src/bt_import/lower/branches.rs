//! Preserve declaration order and branch-local extents in the JSON parser.
use super::*;

impl<'a> Lower<'a> {
    pub(super) fn branch(
        &mut self,
        branch: &Branch<'a>,
        declarations: &Declarations<'a>,
        record_order: Option<ByteOrder>,
        depth: usize,
    ) -> Result<TemplateField, BtImportError> {
        self.charge_statement(branch.at)?;
        let number = self.branches;
        self.branches += 1;
        let selector = &branch.selector;
        let reference = self.reference(
            selector,
            declarations,
            "branch selector must be a previous integer field",
            "branch selector must be an integer field",
        )?;
        let repr =
            Representation::new(reference.dtype).expect("resolved reference has integer type");
        let mut source = reference.into_source(repr.raw);
        let default = if let Some(body) = &branch.default {
            let fields = self.scope(body, declarations.clone(), record_order, depth)?;
            vec![sequence("default", "Else / default", fields)]
        } else {
            Vec::new()
        };
        let mut cases = Vec::new();
        let (prefix, label) = match &branch.selection {
            Selection::If { op, value, body } => {
                let rhs = repr.encode(*value, declarations)?;
                let normalized = if let Some(sign) = repr.sign {
                    format!("($raw ^ {sign}) {} {}", op.operator(), rhs ^ sign)
                } else {
                    format!("$raw {} {rhs}", op.operator())
                };
                source.expr = Some(normalized);
                let fields = self.scope(body, declarations.clone(), record_order, depth)?;
                cases.push(TemplateSwitchCase {
                    value: 1,
                    fields: vec![sequence("then", "Then", fields)],
                });
                (
                    "if",
                    format!(
                        "if {} {} {}",
                        selector.label(),
                        op.operator(),
                        value.label()
                    ),
                )
            }
            Selection::Switch(arms) => {
                for (i, arm) in arms.iter().enumerate() {
                    let value = repr.encode(arm.value, declarations)?;
                    let fields =
                        self.scope(&arm.body, declarations.clone(), record_order, depth)?;
                    cases.push(TemplateSwitchCase {
                        value,
                        fields: vec![sequence(
                            &format!("case_{i}"),
                            &format!("case {}", arm.value.label()),
                            fields,
                        )],
                    });
                }
                ("switch", format!("switch {}", selector.label()))
            }
        };
        let mut result = field(
            &format!("bt-{prefix}-{number}"),
            TemplateFieldKind::Switch {
                selector: source,
                cases,
                default,
                strict: false,
                size: None,
            },
        );
        result.name = label;
        result.description = Some(format!("Binary Template branch at line {}", branch.at.line));
        Ok(result)
    }
}

fn sequence(id: &str, name: &str, fields: Vec<TemplateField>) -> TemplateField {
    let mut result = field(id, TemplateFieldKind::Sequence { fields });
    result.name = name.into();
    result
}

struct Representation {
    raw: ScalarType,
    sign: Option<u64>,
}
impl Representation {
    fn new(dtype: ScalarType) -> Option<Self> {
        let raw = dtype.raw_integer_type()?;
        let sign = (raw != dtype).then(|| 1u64 << (raw.size() * 8 - 1));
        Some(Self { raw, sign })
    }

    fn encode(
        &self,
        constant: Constant<'_>,
        declarations: &Declarations<'_>,
    ) -> Result<u64, BtImportError> {
        let Constant {
            number: value,
            at,
            name,
            ..
        } = constant;
        if name.is_some_and(|name| declarations.contains_key(name)) {
            return Err(at.error("branch operand is a field shadowing an enum constant"));
        }
        let mask = u64::MAX >> (64 - self.raw.size() * 8);
        let (min, max) = if let Some(sign) = self.sign {
            let sign = i128::from(sign);
            (-sign, sign - 1)
        } else {
            (0, i128::from(mask))
        };
        if !(min..=max).contains(&value) {
            return Err(at.error("branch literal is outside selector type range"));
        }
        Ok(value as u64 & mask)
    }
}
