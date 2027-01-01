//! Pure return-only control flow lowers to ordered text predicates, not code.
use super::*;
use crate::ComparisonOp;

impl<'a> Parser<'a> {
    pub(super) fn switch_text(
        &mut self,
        record: Type,
        param: Token<'a>,
    ) -> Result<Vec<TemplateTextPart>, BtImportError> {
        let at = self.take().at; // switch
        self.require("(")?;
        let member = self.text_member(param, record)?;
        self.text_member_type(record, &member)?;
        self.require(")")?;
        self.require("{")?;
        let mut cases = Vec::new();
        let mut fallback = None;
        let mut seen = BTreeSet::new();
        let mut saw_default = false;
        while !self.consume("}") {
            let mut pending = Vec::new();
            let mut default = false;
            loop {
                if self.consume("case") {
                    let value = self.constant()?;
                    if value.name == Some(param.text) {
                        return Err(value.at.error("callback parameter shadows a case constant"));
                    }
                    if cases.len() + pending.len() == 16 {
                        return Err(value.at.error("display switch exceeds 16 cases"));
                    }
                    if !seen.insert(value.number) {
                        return Err(value.at.error("duplicate display switch case"));
                    }
                    pending.push(self.text_case(
                        record,
                        &member,
                        ComparisonOp::Eq,
                        value.number,
                        value.at,
                    )?);
                } else if self.consume("default") {
                    if saw_default {
                        return Err(self.peek().at.error("duplicate display switch default"));
                    }
                    saw_default = true;
                    default = true;
                } else {
                    return Err(self.peek().at.error(
                        "display switch requires case or default labels and literal returns",
                    ));
                }
                self.require(":")?;
                if !matches!(self.peek().text, "case" | "default") {
                    break;
                }
            }
            let text = self.literal_return()?;
            for mut case in pending {
                case.text = text.clone();
                cases.push(case);
            }
            if default {
                fallback = Some(text);
            }
            if self.consume("break") {
                self.require(";")?;
            }
        }
        if self.peek().text == "return" {
            if fallback.is_some() {
                return Err(self
                    .peek()
                    .at
                    .error("display switch already has a fallback"));
            }
            fallback = Some(self.literal_return()?);
        }
        choice(cases, fallback, at)
    }

    pub(super) fn conditional_text(
        &mut self,
        record: Type,
        param: Token<'a>,
    ) -> Result<Vec<TemplateTextPart>, BtImportError> {
        let at = self.peek().at;
        let mut cases = Vec::new();
        let mut fallback = None;
        loop {
            self.require("if")?;
            if cases.len() == 16 {
                return Err(self.peek().at.error("display conditional exceeds 16 cases"));
            }
            self.require("(")?;
            let negated = self.consume("!");
            let member = self.text_member(param, record)?;
            let (op, number, location) =
                if !negated && let Some(op) = ComparisonOp::from_operator(self.peek().text) {
                    self.take();
                    let constant = self.constant()?;
                    if constant.name == Some(param.text) {
                        return Err(constant
                            .at
                            .error("callback parameter shadows a comparison constant"));
                    }
                    (op, constant.number, constant.at)
                } else {
                    (
                        if negated {
                            ComparisonOp::Eq
                        } else {
                            ComparisonOp::Ne
                        },
                        0,
                        member.root.at,
                    )
                };
            self.require(")")?;
            let mut case = self.text_case(record, &member, op, number, location)?;
            case.text = self.literal_return()?;
            cases.push(case);
            if self.consume("else") {
                if self.peek().text == "if" {
                    continue;
                }
                fallback = Some(self.literal_return()?);
                break;
            }
            if self.peek().text == "if" {
                continue;
            }
            if self.peek().text == "return" {
                fallback = Some(self.literal_return()?);
            }
            break;
        }
        choice(cases, fallback, at)
    }

    fn text_member(
        &mut self,
        param: Token<'a>,
        target: Type,
    ) -> Result<FieldReference<'a>, BtImportError> {
        self.callback_reference(param, target)
    }

    fn text_case(
        &self,
        record: Type,
        member: &FieldReference<'a>,
        op: ComparisonOp,
        number: i128,
        at: Location,
    ) -> Result<TemplateTextCase, BtImportError> {
        let dtype = self.text_member_type(record, member)?;
        let mut resolved = resolve_argument(&self.types, record, member)?;
        if !crate::named_types::integer_fits(dtype, number) {
            return Err(at.error("display case literal is outside the member type range"));
        }
        Ok(TemplateTextCase {
            field: resolved.ids.remove(0),
            members: resolved.ids,
            equals: i64::try_from(number)
                .map_err(|_| at.error("display case is outside the signed 64-bit range"))?,
            op,
            text: String::new(),
        })
    }

    fn literal_return(&mut self) -> Result<String, BtImportError> {
        let braces = self.consume("{");
        self.require("return")?;
        let text = decode_text(self.take(), "display return")?;
        self.require(";")?;
        if braces {
            self.require("}")?;
        }
        Ok(text)
    }

    fn text_member_type(
        &self,
        record: Type,
        member: &FieldReference<'a>,
    ) -> Result<ScalarType, BtImportError> {
        resolve_argument(&self.types, record, member)?
            .scalar_pair(&self.types)
            .map(|pair| pair.0)
            .filter(|dtype| dtype.raw_integer_type().is_some())
            .ok_or_else(|| {
                member
                    .root
                    .at
                    .error("display predicate requires a direct integer member")
            })
    }
}

fn choice(
    cases: Vec<TemplateTextCase>,
    fallback: Option<String>,
    at: Location,
) -> Result<Vec<TemplateTextPart>, BtImportError> {
    if cases.is_empty() {
        return fallback
            .map(|text| vec![TemplateTextPart::Literal { text }])
            .ok_or_else(|| at.error("display callback has no return arms"));
    }
    Ok(vec![TemplateTextPart::Choice { cases, fallback }])
}
