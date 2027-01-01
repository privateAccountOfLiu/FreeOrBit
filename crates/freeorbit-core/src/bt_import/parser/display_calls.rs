//! Static, top-level color calls are retained as unapplied provenance, not run.
//! A call in a conditional/record or a computed argument still fails import.
use super::*;

impl Parser<'_> {
    pub(super) fn display_call(
        &mut self,
        fields: &[Statement<'_>],
    ) -> Result<String, BtImportError> {
        let call = self.take();
        self.require("(")?;
        let first = self.color_argument(fields)?;
        let arguments = if call.text == "SetColor" {
            self.require(",")?;
            format!("{first}, {}", self.color_argument(fields)?)
        } else {
            first
        };
        self.require(")")?;
        self.require(";")?;
        Ok(format!("line {}: {}({arguments})", call.at.line, call.text))
    }

    fn color_argument(&mut self, fields: &[Statement<'_>]) -> Result<String, BtImportError> {
        let value = self.take();
        if valid_identifier(value.text) {
            let shadowed = self.constants.contains_key(value.text)
                || fields.iter().any(|statement| match statement {
                    Statement::Local { name, .. } => name.text == value.text,
                    Statement::Field(placement) | Statement::UntilEof(placement) => {
                        placement.member.name.text == value.text
                            || matches!(placement.member.ty, Type::Composite(id)
                                if matches!(&self.types[id].shape, Shape::Bits { members, .. }
                                    if members.iter().any(|member| member.name.text == value.text)))
                    }
                    _ => false,
                });
            if shadowed {
                return Err(value
                    .at
                    .error("color constant is shadowed by a declaration"));
            }
            if !matches!(
                value.text,
                "cBlack"
                    | "cRed"
                    | "cDkRed"
                    | "cLtRed"
                    | "cGreen"
                    | "cDkGreen"
                    | "cLtGreen"
                    | "cBlue"
                    | "cDkBlue"
                    | "cLtBlue"
                    | "cPurple"
                    | "cDkPurple"
                    | "cLtPurple"
                    | "cAqua"
                    | "cDkAqua"
                    | "cLtAqua"
                    | "cYellow"
                    | "cDkYellow"
                    | "cLtYellow"
                    | "cDkGray"
                    | "cGray"
                    | "cSilver"
                    | "cLtGray"
                    | "cWhite"
                    | "cNone"
            ) {
                return Err(value
                    .at
                    .error("color call requires a built-in color constant or literal"));
            }
        } else {
            let number = literal(value)?;
            if number > 0xff_ffff && number != 0xffff_ffff {
                return Err(value
                    .at
                    .error("color literal must be 24-bit BGR or cNone (0xffffffff)"));
            }
        }
        Ok(value.text.into())
    }
}
