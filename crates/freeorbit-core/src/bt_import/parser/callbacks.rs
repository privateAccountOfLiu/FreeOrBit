//! Recognize a small, pure formatter grammar and translate it into data.
use super::{presentation::decode_text, *};
use crate::{TemplateTextCase, TemplateTextPart};
mod numbers;
mod returns;
mod scalar;

enum Argument<'a> {
    Member(FieldReference<'a>),
    Expression {
        expression: String,
        at: Location,
    },
    Choice {
        cases: Vec<(FieldReference<'a>, i64, String)>,
        fallback: String,
    },
}

pub(in crate::bt_import) struct Callback {
    pub target: Type,
    pub parts: Vec<TemplateTextPart>,
    pub at: Location,
}

pub(in crate::bt_import) fn bare_type(types: &[Composite<'_>], mut ty: Type) -> Type {
    while let Type::Composite(id) = ty {
        let Shape::Presented(target, _) = &types[id].shape else {
            break;
        };
        ty = *target;
    }
    ty
}

impl<'a> Parser<'a> {
    pub(super) fn formatter(&mut self) -> Result<(), BtImportError> {
        self.require("string")?;
        let name = self.identifier("display callback name")?;
        if self.callbacks.len() >= 128 || self.callbacks.contains_key(name.text) {
            return Err(name
                .at
                .error("duplicate callback or more than 128 display callbacks"));
        }
        self.require("(")?;
        self.consume("local");
        let (target, _) = self.ty(1)?;
        let target = bare_type(&self.types, target);
        let scalar = super::member_paths::resolve(&self.types, target, &[])?
            .scalar_pair(&self.types)
            .is_some();
        if !scalar && !matches!(target, Type::Composite(id) if self.types[id].shape.is_record()) {
            return Err(name
                .at
                .error("display callback requires a record or scalar parameter"));
        }
        if scalar {
            self.consume("&");
        } else {
            self.require("&")?;
        }
        let param = self.identifier("callback parameter")?;
        self.require(")")?;
        self.require("{")?;
        let parts = if self.peek().text == "switch" {
            self.switch_text(target, param)?
        } else if self.peek().text == "if" {
            self.conditional_text(target, param)?
        } else if self.consume("return") {
            if self.peek().text == param.text {
                let at = self.peek().at;
                let argument = self.format_argument(param, target)?;
                self.require(";")?;
                format_parts("%s", at, &[argument], target, &self.types)?
            } else {
                let text = decode_text(self.take(), "callback return")?;
                self.require(";")?;
                vec![TemplateTextPart::Literal { text }]
            }
        } else {
            self.consume("local");
            if !self.consume("string") {
                return Err(self
                    .peek()
                    .at
                    .error("display callback output must be a local string"));
            }
            let local = self.identifier("callback output variable")?;
            if local.text == param.text {
                return Err(local
                    .at
                    .error("callback output variable cannot shadow its record"));
            }
            self.require(";")?;
            if !self.consume("SPrintf") {
                return Err(self.peek().at.error(
                    "only a single SPrintf followed by return is supported in a display callback",
                ));
            }
            self.require("(")?;
            self.require(local.text)?;
            self.require(",")?;
            let format = self.take();
            let text = decode_text(format, "callback format")?;
            let mut arguments = Vec::new();
            while self.consume(",") {
                if arguments.len() == 32 {
                    return Err(format.at.error("display callback exceeds 32 arguments"));
                }
                arguments.push(self.format_argument(param, target)?);
            }
            self.require(")")?;
            self.require(";")?;
            self.require("return")?;
            self.require(local.text)?;
            self.require(";")?;
            format_parts(&text, format.at, &arguments, target, &self.types)?
        };
        self.require("}")?;
        self.consume(";");
        self.callbacks.insert(
            name.text,
            Callback {
                target,
                parts,
                at: name.at,
            },
        );
        Ok(())
    }

    fn format_argument(
        &mut self,
        param: Token<'a>,
        target: Type,
    ) -> Result<Argument<'a>, BtImportError> {
        if super::member_paths::resolve(&self.types, target, &[])?
            .scalar_pair(&self.types)
            .is_some()
        {
            return self.scalar_argument(param);
        }
        let mut member = self.callback_reference(param, target)?;
        if !self.consume("==") {
            return Ok(Argument::Member(member));
        }
        let mut cases = Vec::new();
        let mut seen = BTreeSet::new();
        let mut open = 0;
        let fallback = loop {
            if cases.len() == 16 {
                return Err(self.peek().at.error("display text choice exceeds 16 cases"));
            }
            let negative = self.consume("-");
            let number = self.take();
            let magnitude = i128::from(literal(number)?);
            let equals =
                i64::try_from(if negative { -magnitude } else { magnitude }).map_err(|_| {
                    number
                        .at
                        .error("display case is outside the signed 64-bit range")
                })?;
            if !seen.insert((member.label(), equals)) {
                return Err(number.at.error("duplicate display choice case"));
            }
            self.require("?")?;
            let text = decode_text(self.take(), "display choice text")?;
            cases.push((member, equals, text));
            self.require(":")?;
            while self.consume("(") {
                open += 1;
                if open > 32 {
                    return Err(self
                        .peek()
                        .at
                        .error("display choice exceeds 32 nested parentheses"));
                }
            }
            if self.peek().text.starts_with('"') {
                break decode_text(self.take(), "display choice fallback")?;
            }
            member = self.callback_reference(param, target)?;
            self.require("==")?;
        };
        for _ in 0..open {
            self.require(")")?;
        }
        Ok(Argument::Choice { cases, fallback })
    }

    fn callback_reference(
        &mut self,
        param: Token<'a>,
        target: Type,
    ) -> Result<FieldReference<'a>, BtImportError> {
        self.require(param.text)?;
        if super::member_paths::resolve(&self.types, target, &[])?
            .scalar_pair(&self.types)
            .is_some()
        {
            return Ok(FieldReference {
                root: Token {
                    text: "raw",
                    at: param.at,
                },
                members: Vec::new(),
            });
        }
        self.require(".")?;
        self.field_reference()
    }
}

fn format_parts(
    format: &str,
    at: Location,
    arguments: &[Argument<'_>],
    record: Type,
    types: &[Composite<'_>],
) -> Result<Vec<TemplateTextPart>, BtImportError> {
    let mut text = String::new();
    let mut parts = Vec::new();
    let mut format = format.chars().peekable();
    let mut args = arguments.iter();
    while let Some(ch) = format.next() {
        if ch != '%' {
            text.push(ch);
            continue;
        }
        if format.next_if_eq(&'%').is_some() {
            text.push('%');
            continue;
        }
        let spec = numbers::Format::parse(&mut format, at)?;
        let code = spec.code;
        if !text.is_empty() {
            parts.push(TemplateTextPart::Literal {
                text: std::mem::take(&mut text),
            });
        }
        let argument = args
            .next()
            .ok_or_else(|| at.error("callback format has too few arguments"))?;
        let reference = match argument {
            Argument::Member(reference) => reference,
            Argument::Expression { expression, at } => {
                let dtype = super::member_paths::resolve(types, record, &[])?
                    .scalar_pair(types)
                    .map(|p| p.0);
                if dtype.and_then(ScalarType::raw_integer_type).is_none()
                    || matches!(code, 's' | 'f')
                {
                    return Err(at.error(
                        "display arithmetic requires an integer scalar and numeric integer format",
                    ));
                }
                parts.push(spec.expression_part(expression.clone()));
                continue;
            }
            Argument::Choice { cases, fallback } => {
                let mut choices = Vec::with_capacity(cases.len());
                for (reference, equals, text) in cases {
                    let mut resolved = resolve_argument(types, record, reference)?;
                    let Some(dtype) = resolved
                        .scalar_pair(types)
                        .map(|pair| pair.0)
                        .filter(|dtype| dtype.raw_integer_type().is_some())
                        .filter(|_| code == 's')
                    else {
                        return Err(reference
                            .root
                            .at
                            .error("display choices require %s and a direct integer member"));
                    };
                    if !crate::named_types::integer_fits(dtype, i128::from(*equals)) {
                        return Err(reference
                            .root
                            .at
                            .error("display choice literal is outside the member type range"));
                    }
                    choices.push(TemplateTextCase {
                        field: resolved.ids.remove(0),
                        members: resolved.ids,
                        equals: *equals,
                        op: crate::ComparisonOp::Eq,
                        text: text.clone(),
                    });
                }
                parts.push(TemplateTextPart::Choice {
                    cases: choices,
                    fallback: Some(fallback.clone()),
                });
                continue;
            }
        };
        let mut resolved = resolve_argument(types, record, reference)?;
        let field = resolved.ids.remove(0);
        let part = if code == 's' {
            if !resolved.ascii(types) {
                return Err(reference
                    .root
                    .at
                    .error("%s requires a fixed 1..256-byte char array"));
            }
            TemplateTextPart::Ascii {
                field,
                members: resolved.ids,
            }
        } else {
            let dtype = resolved.scalar_pair(types).map(|pair| pair.0);
            let supported = if code == 'f' {
                matches!(
                    dtype,
                    Some(
                        ScalarType::F32le
                            | ScalarType::F32be
                            | ScalarType::F64le
                            | ScalarType::F64be,
                    )
                )
            } else {
                dtype.and_then(ScalarType::raw_integer_type).is_some()
            };
            if !supported {
                return Err(reference
                    .root
                    .at
                    .error("numeric callback format requires a matching scalar member"));
            }
            spec.part(field, resolved.ids)
        };
        parts.push(part);
    }
    if args.next().is_some() {
        return Err(at.error("callback format has too many arguments"));
    }
    if !text.is_empty() || parts.is_empty() {
        parts.push(TemplateTextPart::Literal { text });
    }
    if parts.len() > 32 {
        return Err(at.error("display callback exceeds 32 text parts"));
    }
    Ok(parts)
}

fn resolve_argument<'p, 'a>(
    types: &'p [Composite<'a>],
    record: Type,
    reference: &FieldReference<'a>,
) -> Result<super::member_paths::ResolvedMember<'p, 'a>, BtImportError> {
    if super::member_paths::resolve(types, record, &[])?
        .scalar_pair(types)
        .is_some()
    {
        if reference.root.text != "raw" || !reference.members.is_empty() {
            return Err(reference
                .root
                .at
                .error("scalar callback cannot access members"));
        }
        return Ok(super::member_paths::ResolvedMember {
            ids: vec!["raw".into()],
            ty: record,
            count: None,
            bit_width: None,
        });
    }
    let path = std::iter::once(reference.root)
        .chain(reference.members.iter().copied())
        .collect::<Vec<_>>();
    super::member_paths::resolve(types, record, &path)
}
