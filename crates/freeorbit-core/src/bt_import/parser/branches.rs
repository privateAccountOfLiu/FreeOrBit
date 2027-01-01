//! Bounded statement grammar. A branch has one selector and explicit arms;
//! it cannot execute expressions with side effects or implicit fall-through.
use super::*;
use crate::ComparisonOp;

pub(in crate::bt_import) struct Branch<'a> {
    pub selector: FieldReference<'a>,
    pub at: Location,
    pub selection: Selection<'a>,
    pub default: Option<Vec<Statement<'a>>>,
}

pub(in crate::bt_import) enum Selection<'a> {
    If {
        op: ComparisonOp,
        value: Constant<'a>,
        body: Vec<Statement<'a>>,
    },
    Switch(Vec<Case<'a>>),
}

pub(in crate::bt_import) struct Case<'a> {
    pub value: Constant<'a>,
    pub body: Vec<Statement<'a>>,
}

#[derive(Clone, Copy)]
pub(in crate::bt_import) struct Constant<'a> {
    pub number: i128,
    pub at: Location,
    pub name: Option<&'a str>,
    negative: bool,
}

impl Constant<'_> {
    pub fn label(self) -> String {
        match self.name {
            Some(name) if self.negative => format!("-{name}"),
            Some(name) => name.into(),
            None => self.number.to_string(),
        }
    }
}

impl<'a> Parser<'a> {
    pub(super) fn statement(
        &mut self,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        if depth >= 12 {
            return Err(self.peek().at.error("control nesting exceeds 12 levels"));
        }
        let token = self.peek();
        if token.text == "if" && self.compound_if_condition() {
            return self.conditional_statement(order, depth, type_depth);
        }
        if matches!(token.text, "++" | "--")
            || valid_identifier(token.text)
                && self.tokens.get(self.cursor + 1).is_some_and(|next| {
                    matches!(
                        next.text,
                        "=" | "+="
                            | "-="
                            | "*="
                            | "/="
                            | "%="
                            | "&="
                            | "|="
                            | "^="
                            | "<<="
                            | ">>="
                            | "++"
                            | "--"
                    )
                })
        {
            return self.assignment_statement();
        }
        match token.text {
            "local" => self.local_statement(type_depth),
            "FSeek" | "FSkip" => self.seek_statement(),
            "LittleEndian" | "BigEndian" => {
                if order.is_none() {
                    return Err(token
                        .at
                        .error("byte-order changes inside records are not imported"));
                }
                *order = Some(if self.take().text == "LittleEndian" {
                    ByteOrder::Little
                } else {
                    ByteOrder::Big
                });
                self.require("(")?;
                self.require(")")?;
                self.require(";")?;
                Ok(vec![Statement::PackingBoundary(token.at)])
            }
            "BitfieldDisablePadding" => Err(token.at.error("unpadded bitfields are not imported")),
            "BitfieldLeftToRight" | "BitfieldRightToLeft" => Err(token
                .at
                .error("explicit bitfield direction overrides are not imported")),
            "if" | "switch" => {
                if self.declarations >= 4096 {
                    return Err(token
                        .at
                        .error("template exceeds 4096 declarations and branches"));
                }
                self.declarations += 1;
                self.take();
                let branch = if token.text == "if" {
                    self.if_branch(token.at, order, depth, type_depth)?
                } else {
                    self.switch_branch(token.at, order, depth, type_depth)?
                };
                Ok(vec![Statement::Branch(Box::new(branch))])
            }
            "typedef" => Err(token.at.error("typedef inside a branch is not imported")),
            "while" | "for" | "do" => self.loop_statement(order, depth, type_depth),
            "break" | "continue" => {
                if self.loop_depth == 0 {
                    return Err(token.at.error("loop control requires a lexically enclosing loop; struct-specific break is not imported"));
                }
                if token.text == "break"
                    && self.loop_switch_depths.last() != Some(&self.switch_depth)
                {
                    return Err(token.at.error("conditional or block-nested switch break is not imported; use an explicit arm-ending break"));
                }
                self.take();
                self.charge_control(token.at)?;
                self.require(";")?;
                Ok(vec![Statement::Flow {
                    at: token.at,
                    continuing: token.text == "continue",
                }])
            }
            _ => {
                let (ty, new_tag) = self.ty(type_depth.max(usize::from(depth != 0)))?;
                if new_tag && self.consume(";") {
                    return Ok(Vec::new());
                }
                let members = self.members(ty, false)?;
                if depth != 0
                    && let Some(member) = members.iter().find(|member| member.bit_width.is_some())
                {
                    return Err(member.name.at.error("wrap conditional bitfields in a record so the storage boundary is explicit"));
                }
                Ok(members
                    .into_iter()
                    .map(|member| {
                        Statement::Field(Placement {
                            member,
                            order: *order,
                        })
                    })
                    .collect())
            }
        }
    }

    pub(super) fn body(
        &mut self,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        if !self.consume("{") {
            let statement = self.statement(order, depth, type_depth)?;
            return self.pack_statements(statement);
        }
        let mut statements = Vec::new();
        while !self.consume("}") {
            statements.extend(self.statement(order, depth, type_depth)?);
        }
        self.pack_statements(statements)
    }

    fn if_branch(
        &mut self,
        at: Location,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Branch<'a>, BtImportError> {
        self.require("(")?;
        let negated = self.consume("!");
        let selector = self.field_reference()?;
        let (op, value) =
            if !negated && let Some(op) = ComparisonOp::from_operator(self.peek().text) {
                self.take();
                (op, self.constant()?)
            } else {
                (
                    if negated {
                        ComparisonOp::Eq
                    } else {
                        ComparisonOp::Ne
                    },
                    Constant {
                        number: 0,
                        at: selector.root.at,
                        name: None,
                        negative: false,
                    },
                )
            };
        self.require(")")?;
        let mut then_order = *order;
        let body = self.body(&mut then_order, depth + 1, type_depth)?;
        let mut else_order = *order;
        let default = if self.consume("else") {
            Some(self.body(&mut else_order, depth + 1, type_depth)?)
        } else {
            None
        };
        if then_order != else_order {
            return Err(at.error("both paths must finish with the same byte order"));
        }
        *order = then_order;
        Ok(Branch {
            at,
            selector,
            selection: Selection::If { op, value, body },
            default,
        })
    }

    fn switch_branch(
        &mut self,
        at: Location,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Branch<'a>, BtImportError> {
        self.switch_depth += 1;
        self.require("(")?;
        let selector = self.field_reference()?;
        self.require(")")?;
        self.require("{")?;
        let mut cases = Vec::new();
        let mut default = None;
        let mut exits = Vec::new();
        let mut seen = BTreeSet::new();
        while !self.consume("}") {
            let label = self.take();
            let case = match label.text {
                "case" if cases.len() < 256 => {
                    let value = self.constant()?;
                    if !seen.insert(value.number) {
                        return Err(value.at.error("duplicate switch case"));
                    }
                    Some(value)
                }
                "case" => return Err(label.at.error("switch exceeds 256 cases")),
                "default" if default.is_none() => None,
                "default" => return Err(label.at.error("duplicate switch default")),
                _ => return Err(label.at.error("expected case or default label")),
            };
            self.require(":")?;
            let mut arm_order = *order;
            let mut body = Vec::new();
            if self.peek().text == "{" {
                body = self.body(&mut arm_order, depth + 1, type_depth)?;
            } else {
                while !matches!(self.peek().text, "break" | "case" | "default" | "}") {
                    body.extend(self.statement(&mut arm_order, depth + 1, type_depth)?);
                }
            }
            if self.consume("break") {
                self.require(";")?;
            } else if self.peek().text != "}"
                && !matches!(
                    body.last(),
                    Some(Statement::Flow {
                        continuing: true,
                        ..
                    })
                )
            {
                return Err(self
                    .peek()
                    .at
                    .error("switch fall-through is not imported; add an explicit break"));
            }
            let body = self.pack_statements(body)?;
            exits.push(arm_order);
            if let Some(value) = case {
                cases.push(Case { value, body });
            } else {
                default = Some(body);
            }
        }
        if cases.is_empty() && default.is_none() {
            return Err(at.error("switch must declare at least one arm"));
        }
        if default.is_none() {
            exits.push(*order);
        }
        if exits.iter().any(|exit| *exit != exits[0]) {
            return Err(at.error("all switch paths must finish with the same byte order"));
        }
        *order = exits[0];
        self.switch_depth -= 1;
        Ok(Branch {
            at,
            selector,
            selection: Selection::Switch(cases),
            default,
        })
    }

    pub(super) fn constant(&mut self) -> Result<Constant<'a>, BtImportError> {
        let at = self.peek().at;
        let negative = self.consume("-");
        let token = self.take();
        let (number, name) = if valid_identifier(token.text) {
            let value = self.constants.get(token.text).ok_or_else(|| {
                token
                    .at
                    .error("expected an integer literal or earlier enum constant")
            })?;
            (*value, Some(token.text))
        } else {
            (i128::from(literal(token)?), None)
        };
        Ok(Constant {
            number: if negative { -number } else { number },
            at,
            name,
            negative,
        })
    }
}
