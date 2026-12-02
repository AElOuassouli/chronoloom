//! The `"type"` tag of a pattern, the name of a [`Kind`], read for the error
//! that names it.

use serde::de::{value, IntoDeserializer};
use serde::Deserialize;

use crate::sequences::Kind;

/// The `"type"` field of a body, read as text next to the tagged body it also
/// selects, so a body whose tag names no reader is refused naming the tag.
///
/// It is read with `#[serde(flatten)]` after the tagged body: the body reads
/// the field without taking it, and this takes it. A pattern is small, so
/// reading it twice costs little; a point stream is not read this way.
#[derive(Deserialize)]
pub(crate) struct TypeTag {
    #[serde(rename = "type")]
    name: String,
}

impl TypeTag {
    /// Why the tag names no kind: the error of the deserialisation of [`Kind`],
    /// which names the tag and the kinds it expects.
    pub(crate) fn unknown_kind(&self) -> String {
        let read: Result<Kind, value::Error> =
            Kind::deserialize(self.name.as_str().into_deserializer());
        match read {
            Err(error) => error.to_string(),
            Ok(kind) => format!("the kind `{kind}` has no reader"),
        }
    }
}

/// The value types of the listed kinds, by their Rust names.
macro_rules! value_types_with {
    ([] $($variant:ident($type:ty),)*) => {
        &[$(stringify!($type),)*]
    };
}

/// The value types of the kinds, `bool, i64, f64 and String`, for a message.
pub(crate) fn supported_value_types() -> String {
    let types: &[&str] = crate::sequences::point_kinds!(value_types_with,);
    match types.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
