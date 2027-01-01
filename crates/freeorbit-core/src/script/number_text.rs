//! Pure numeric formatting; options are bounded before any output allocation.
use super::ScriptValue;
use crate::{NumberTextFormat, NumberTextSpec, number_text::NumberTextValue};

pub(super) fn format(value: &ScriptValue, options: &ScriptValue) -> Result<ScriptValue, String> {
    let ScriptValue::Record { fields } = options else {
        return Err("number_text expects an options record".into());
    };
    if fields
        .keys()
        .any(|key| !matches!(key.as_str(), "format" | "width" | "precision" | "zero_pad"))
    {
        return Err("number_text options contain an unknown key".into());
    }
    let Some(ScriptValue::Text { value: format }) = fields.get("format") else {
        return Err("number_text options require a text format".into());
    };
    let format = match format.as_str() {
        "signed_decimal" => NumberTextFormat::SignedDecimal,
        "unsigned_decimal" => NumberTextFormat::UnsignedDecimal,
        "hex_lower" => NumberTextFormat::HexLower,
        "hex_upper" => NumberTextFormat::HexUpper,
        "fixed_float" => NumberTextFormat::FixedFloat,
        _ => return Err("unknown number_text format".into()),
    };
    let small = |key| {
        fields
            .get(key)
            .map(|value| {
                u8::try_from(value.unsigned()?)
                    .map_err(|_| format!("number_text {key} is outside 0..255"))
            })
            .transpose()
    };
    let zero_pad = match small("zero_pad")?.unwrap_or(0) {
        0 => false,
        1 => true,
        _ => return Err("number_text zero_pad must be 0 or 1".into()),
    };
    let spec = NumberTextSpec {
        format,
        width: small("width")?.unwrap_or(0),
        precision: small("precision")?,
        zero_pad,
        integer_bits: 64,
    };
    let value = if format == NumberTextFormat::FixedFloat {
        if !matches!(value, ScriptValue::Float { .. }) {
            return Err(
                "fixed_float number_text requires a float; convert explicitly with f64".into(),
            );
        }
        NumberTextValue::Float(value.number()?)
    } else {
        if !matches!(
            value,
            ScriptValue::Unsigned { .. } | ScriptValue::Signed { .. }
        ) {
            return Err("integer number_text requires an integer".into());
        }
        NumberTextValue::Integer(value.integer()?)
    };
    Ok(ScriptValue::Text {
        value: spec.render(value)?,
    })
}
