//! Checked source expressions; array counts retain unsigned size semantics.
use super::*;
impl<'a> Parser<'a> {
    pub(super) fn array_count(&mut self) -> Result<Count<'a>, BtImportError> {
        let mut value = self.value_expression(&["]"], false)?;
        if !value.view_length
            && !value.cursor
            && value.fields.len() == 1
            && value.expression.trim() == "$v0"
        {
            return Ok(Count::Field(value.fields.pop().expect("single field")));
        }
        if value.cursor || !value.fields.is_empty() {
            Ok(Count::Expression {
                expression: value.expression,
                fields: value.fields,
                cursor: value.cursor,
                at: value.at,
            })
        } else if value.view_length {
            Ok(Count::ViewLength {
                expression: value.expression,
                at: value.at,
            })
        } else {
            let count = crate::integer_expr::evaluate(&value.expression, &BTreeMap::new())
                .map_err(|message| value.at.error(format!("array count: {message}")))?;
            Ok(Count::Literal(count, value.at))
        }
    }
    pub(super) fn value_expression(
        &mut self,
        end: &[&str],
        signed: bool,
    ) -> Result<ValueExpression<'a>, BtImportError> {
        let start = self.peek();
        let mut value = ValueExpression {
            expression: String::new(),
            fields: vec![],
            cursor: false,
            view_length: false,
            at: start.at,
        };
        let mut depth = 0usize;
        while !(depth == 0 && end.contains(&self.peek().text)) {
            if self.peek().text.is_empty() {
                return Err(self.peek().at.error("unterminated integer expression"));
            }
            if valid_identifier(self.peek().text)
                && !matches!(self.peek().text, "FileSize" | "FTell" | "FEof" | "sizeof")
            {
                if self
                    .tokens
                    .get(self.cursor + 1)
                    .is_some_and(|token| token.text == "(")
                {
                    return Err(self
                        .peek()
                        .at
                        .error("checked expressions do not import arbitrary calls"));
                }
                let reference = self.field_reference()?;
                let index = value
                    .fields
                    .iter()
                    .position(|field| field.label() == reference.label())
                    .unwrap_or(value.fields.len());
                if index == value.fields.len() {
                    value.fields.push(reference);
                }
                value.expression.push_str(&format!("$v{index} "));
            } else {
                let token = self.take();
                match token.text {
                    "FileSize"|"FTell"|"FEof"=>{
                        self.require("(")?;self.require(")")?;
                        if token.text=="FileSize" {value.view_length=true;value.expression.push_str("$raw ");}
                        else if token.text=="FTell" {value.cursor=true;value.expression.push_str("$cursor ");}
                        else {value.cursor=true;value.view_length=true;value.expression.push_str("($cursor >= $raw) ");}
                    }
                    "sizeof"=>{
                        self.require("(")?;
                        let name=self.identifier("previously defined sizeof type")?;
                        let ty=self.aliases.get(name.text).copied().or_else(||builtin(name.text))
                            .or_else(||self.tags.get(name.text).map(|(_,ty)|*ty))
                            .ok_or_else(||name.at.error("sizeof requires a previously defined fixed-size type"))?;
                        self.require(")")?;
                        let size=fixed_size(&self.types,&mut self.fixed_sizes,ty,name.at,0)?;
                        value.expression.push_str(&format!("{size} "));
                    }
                    "("=>{depth+=1;value.expression.push_str("( ");}
                    ")" if depth>0=>{depth-=1;value.expression.push_str(") ");}
                    "+"|"-"|"*"|"/"|"%"|"&"|"|"|"^"|"~"|"!"|"&&"|"||"|"?"|":"|"<<"|">>"|"=="|"!="|"<"|"<="|">"|">="=>{value.expression.push_str(token.text);value.expression.push(' ');}
                    text if text.starts_with(|c:char|c.is_ascii_digit())=>value.expression.push_str(&format!("{} ",literal(token)?)),
                    _=>return Err(token.at.error("expected checked integer arithmetic, sizeof(type), FileSize(), FTell(), or a previous integer")),
                }
            }
            if value.fields.len() + usize::from(value.cursor) > 16 {
                return Err(start
                    .at
                    .error("expression exceeds 16 field inputs (including cursor)"));
            }
            if value.expression.len() > 512 {
                return Err(start.at.error("integer expression exceeds 512 bytes"));
            }
        }
        let mut vars = BTreeMap::from([("raw".to_owned(), 0)]);
        vars.extend((0..value.fields.len()).map(|i| (format!("v{i}"), 0)));
        if value.cursor {
            vars.insert("cursor".into(), 0);
        }
        (if signed {
            crate::integer_expr::validate_signed_syntax(&value.expression, &vars)
        } else {
            crate::integer_expr::validate_syntax(&value.expression, &vars)
        })
        .map_err(|message| start.at.error(format!("integer expression: {message}")))?;
        value.expression = value.expression.trim_end().into();
        Ok(value)
    }
}

fn fixed_size(
    types: &[Composite<'_>],
    sizes: &mut BTreeMap<usize, u64>,
    ty: Type,
    at: Location,
    depth: usize,
) -> Result<u64, BtImportError> {
    if depth >= 32 {
        return Err(at.error("sizeof type depth exceeds 32 levels"));
    }
    let Type::Composite(id) = ty else {
        let Type::Scalar(dtype, _) = ty else {
            unreachable!()
        };
        return Ok(dtype.size());
    };
    if let Some(size) = sizes.get(&id) {
        return Ok(*size);
    }
    let next = |sizes: &mut _, ty| fixed_size(types, sizes, ty, at, depth + 1);
    let overflow = || at.error("sizeof type extent overflows u64");
    let size = match &types[id].shape {
        Shape::ControlRecord(_) => return Err(at.error("sizeof requires a fixed-size type")),
        Shape::Enum { little, .. } | Shape::Bits { little, .. } => little.size(),
        Shape::Presented(ty, _) => next(sizes, *ty)?,
        Shape::Array(ty, count) => next(sizes, *ty)?.checked_mul(*count).ok_or_else(overflow)?,
        Shape::Record(members) | Shape::Union(members) => {
            let union = matches!(types[id].shape, Shape::Union(_));
            let mut size = 0_u64;
            for member in members {
                let count = match &member.count {
                    None => 1,
                    Some(Count::Literal(count, _)) => *count,
                    _ => return Err(at.error("sizeof requires a fixed-size type")),
                };
                let width = next(sizes, member.ty)?
                    .checked_mul(count)
                    .ok_or_else(overflow)?;
                size = if union {
                    size.max(width)
                } else {
                    size.checked_add(width).ok_or_else(overflow)?
                };
            }
            size
        }
    };
    sizes.insert(id, size);
    Ok(size)
}
