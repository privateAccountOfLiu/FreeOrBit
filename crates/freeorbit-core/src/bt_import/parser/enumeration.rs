//! Parse literal integer enumerations without evaluating source expressions.
use super::*;

impl<'a> Parser<'a> {
    pub(super) fn enumeration(
        &mut self,
        keyword: Token<'a>,
        depth: usize,
    ) -> Result<(Type, bool), BtImportError> {
        let storage = if self.consume("<") {
            let at = self.peek().at;
            let (mut ty, _) = self.ty(depth + 1)?;
            self.require(">")?;
            while let Type::Composite(id) = ty {
                let Shape::Presented(target, _) = &self.types[id].shape else {
                    break;
                };
                ty = *target;
            }
            let Type::Scalar(little, big) = ty else {
                return Err(at.error("enum storage must be an integer type"));
            };
            if little.raw_integer_type().is_none() {
                return Err(at.error("enum storage must be an integer type"));
            }
            Some((little, big))
        } else {
            None
        };
        let tag = if self.peek().text == "{" {
            None
        } else {
            Some(self.identifier("enum tag")?)
        };
        if !self.consume("{") {
            let tag = tag.expect("anonymous enum has body");
            if storage.is_some() {
                return Err(tag.at.error("enum storage can only be set at definition"));
            }
            return self.resolve_tag(tag, TagKind::Enum).map(|ty| (ty, false));
        }
        if depth != 0 {
            return Err(keyword.at.error("define enums at the template's top level"));
        }
        let (little, big) = storage.unwrap_or((ScalarType::I32le, ScalarType::I32be));
        let mut members = BTreeMap::new();
        let mut next = 0_i128;
        while !self.consume("}") {
            let name = self.identifier("enum constant")?;
            if members.len() == crate::named_types::MAX_TYPE_MEMBERS {
                return Err(name.at.error("enum exceeds 256 members"));
            }
            let (value, at) = if self.consume("=") {
                let constant = self.constant()?;
                (constant.number, constant.at)
            } else {
                (next, name.at)
            };
            if !crate::named_types::integer_fits(little, value) {
                return Err(at.error("enum constant is outside its storage range"));
            }
            if self.constants.insert(name.text, value).is_some() {
                return Err(name.at.error("duplicate enum constant name"));
            }
            members.insert(name.text.into(), value.to_string());
            next = value + 1; // all supported storage widths are <= 64 bits
            if !self.consume(",") {
                self.require("}")?;
                break;
            }
        }
        if members.is_empty() {
            return Err(keyword.at.error("empty enum definitions are not imported"));
        }
        let ty = self.push_type(
            tag.map(|tag| tag.text),
            keyword.at,
            Shape::Enum {
                little,
                big,
                members,
            },
        )?;
        if let Some(tag) = tag {
            self.register_tag(tag, TagKind::Enum, ty)?;
        }
        Ok((ty, tag.is_some()))
    }
}
