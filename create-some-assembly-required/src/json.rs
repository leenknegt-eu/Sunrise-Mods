//! Small JSON readers for the data files this mod carries: text components and NBT values
//! (`JsonOps`-shaped), without needing a live host at data-load time.

use mod_api::serde_json::Value;
use mod_api::{Compound, Tag, Text};

/// A JSON number as NBT: an integral value in `i32` range is an `Int`, a larger one a `Long`,
/// anything else a `Double`.
fn number_tag(value: &Value) -> Tag {
    let Some(number) = value.as_f64() else {
        return Tag::Int(0);
    };
    if let Some(integer) = value.as_i64() {
        match i32::try_from(integer) {
            Ok(integer) => Tag::Int(integer),
            Err(_) => Tag::Long(integer),
        }
    } else if let Some(unsigned) = value.as_u64() {
        Tag::Long(unsigned as i64)
    } else if number.fract() == 0.0 && number >= i32::MIN as f64 && number <= i32::MAX as f64 {
        Tag::Int(number as i32)
    } else {
        Tag::Double(number.to_bits())
    }
}

/// A JSON value as an NBT tag, as vanilla's `JsonOps` converts one for a component patch.
pub fn tag_from_json(value: &Value) -> Tag {
    match value {
        Value::Null => Tag::End,
        Value::Bool(flag) => Tag::Byte(i8::from(*flag)),
        Value::Number(_) => number_tag(value),
        Value::String(text) => Tag::String(text.as_str().into()),
        Value::Array(values) => Tag::List(values.iter().map(tag_from_json).collect()),
        Value::Object(fields) => Tag::Compound(
            fields
                .iter()
                .map(|(key, value)| (key.as_str().into(), tag_from_json(value)))
                .collect(),
        ),
    }
}

/// An NBT tag as JSON, as far as the data files round-trip.
pub fn json_from_tag(tag: &Tag) -> Value {
    match tag {
        Tag::End => Value::Null,
        Tag::Byte(value) => Value::from(*value),
        Tag::Short(value) => Value::from(*value),
        Tag::Int(value) => Value::from(*value),
        Tag::Long(value) => Value::from(*value),
        Tag::Float(bits) => f32::from_bits(*bits)
            .checked_into_json()
            .unwrap_or(Value::Null),
        Tag::Double(bits) => f64::from_bits(*bits)
            .checked_into_json()
            .unwrap_or(Value::Null),
        Tag::ByteArray(values) => Value::Array(values.iter().map(|v| Value::from(*v)).collect()),
        Tag::String(text) => Value::from(text.to_string_lossy()),
        Tag::List(values) => Value::Array(values.iter().map(json_from_tag).collect()),
        Tag::Compound(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.to_string_lossy(), json_from_tag(value)))
                .collect(),
        ),
        Tag::IntArray(values) => Value::Array(values.iter().map(|v| Value::from(*v)).collect()),
        Tag::LongArray(values) => Value::Array(values.iter().map(|v| Value::from(*v)).collect()),
    }
}

trait IntoJson {
    fn checked_into_json(self) -> Option<Value>;
}

impl IntoJson for f32 {
    fn checked_into_json(self) -> Option<Value> {
        self.is_finite().then(|| Value::from(self as f64))
    }
}

impl IntoJson for f64 {
    fn checked_into_json(self) -> Option<Value> {
        self.is_finite().then(|| Value::from(self))
    }
}

/// A JSON text component: a string, an array (first component, the rest as `extra`), or an
/// object with `text`, `translate` (with `with` arguments and a `fallback`)
/// and an `extra` list.
pub fn text_from_json(value: &Value) -> Text {
    match value {
        Value::String(text) => Text::literal(text.clone()),
        Value::Array(values) => {
            let mut values = values.iter();
            let first = values
                .next()
                .map(text_from_json)
                .unwrap_or_else(|| Text::literal(""));
            values.fold(first, |text, value| text.append(text_from_json(value)))
        }
        Value::Object(object) => {
            let mut text = if let Some(key) = object.get("translate").and_then(Value::as_str) {
                let arguments = object
                    .get("with")
                    .and_then(Value::as_array)
                    .map(|values| values.iter().map(text_from_json).collect())
                    .unwrap_or_default();
                match object.get("fallback").and_then(Value::as_str) {
                    Some(fallback) => Text::translate_with_fallback(key, fallback, arguments),
                    None => Text::translate(key, arguments),
                }
            } else if let Some(literal) = object.get("text").and_then(Value::as_str) {
                Text::literal(literal)
            } else {
                Text::literal("")
            };
            if let Some(extra) = object.get("extra").and_then(Value::as_array) {
                for child in extra {
                    text = text.append(text_from_json(child));
                }
            }
            text
        }
        _ => Text::literal(""),
    }
}

/// The compound a JSON object converts to, or an empty one for anything else.
pub fn compound_from_json(value: &Value) -> Compound {
    match tag_from_json(value) {
        Tag::Compound(compound) => compound,
        _ => Compound::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn integral_numbers_are_ints_and_fractions_doubles() {
        assert_eq!(tag_from_json(&json!(1)), Tag::Int(1));
        assert_eq!(tag_from_json(&json!(0.5)), Tag::Double(0.5f64.to_bits()));
        assert_eq!(tag_from_json(&json!(-1)), Tag::Int(-1));
        assert_eq!(
            tag_from_json(&json!(3000000000i64)),
            Tag::Long(3_000_000_000)
        );
    }

    #[test]
    fn booleans_are_bytes_and_strings_strings() {
        assert_eq!(tag_from_json(&json!(true)), Tag::Byte(1));
        assert_eq!(tag_from_json(&json!(false)), Tag::Byte(0));
        assert_eq!(
            tag_from_json(&json!("minecraft:bread")),
            Tag::String("minecraft:bread".into())
        );
    }

    #[test]
    fn objects_and_arrays_nest() {
        let tag = tag_from_json(&json!({"id": "minecraft:bread", "count": 1}));
        let Tag::Compound(compound) = tag else {
            panic!("compound")
        };
        assert_eq!(compound.get(&"count".into()), Some(&Tag::Int(1)));
    }

    #[test]
    fn text_reads_translations_with_arguments() {
        let text = text_from_json(&json!({
            "translate": "item.example.name",
            "with": ["a", {"text": "b"}]
        }));
        assert_eq!(
            text,
            Text::translate(
                "item.example.name",
                vec![Text::literal("a"), Text::literal("b")]
            )
        );
    }

    #[test]
    fn text_reads_plain_strings_and_arrays() {
        assert_eq!(text_from_json(&json!("hello")), Text::literal("hello"));
        assert_eq!(
            text_from_json(&json!(["a", "b"])),
            Text::literal("a").append(Text::literal("b"))
        );
    }

    #[test]
    fn non_finite_floats_do_not_cross_back_to_json() {
        assert_eq!(json_from_tag(&Tag::Float(f32::NAN.to_bits())), Value::Null);
    }
}
