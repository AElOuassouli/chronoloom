//! The JSON Schema of the processor document, behind the `json-schema`
//! feature.
//!
//! Most types derive their schema from the same `serde` attributes that shape
//! their JSON. A [`Pattern`] has a hand-written `serde` form, so it has a
//! hand-written schema that describes what is actually written.

use std::borrow::Cow;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};

use crate::primitives::DType;
use crate::processing::{Condition, Input, Pattern, Recipe};
use crate::processor::{Processor, ProcessorId};

use super::DocumentValue;
use crate::stream_system::StreamId;

impl JsonSchema for Pattern {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Pattern")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let stream = generator.subschema_for::<StreamId>();
        // A tag is the saved name of a dtype.
        let tag = |dtype: DType| serde_json::to_value(dtype).expect("a dtype is saved as its name");
        let typed = |dtype: DType, condition: Schema| {
            json_schema!({
                "properties": {
                    "type": {"const": tag(dtype)},
                    "condition": condition
                }
            })
        };
        macro_rules! variants_with {
            ([] $($variant:ident($type:ty),)*) => {
                [$(typed(DType::$variant, generator.subschema_for::<Condition<DocumentValue<$type>>>()),)*]
            };
        }
        let variants = crate::sequences::dtypes!(variants_with,);
        macro_rules! tags_with {
            ([] $($variant:ident($type:ty),)*) => {
                [$(tag(DType::$variant),)*]
            };
        }
        let tags = crate::sequences::dtypes!(tags_with,);

        json_schema!({
            "description": "The points of a member whose value satisfies a condition, over \
                            one of the dtypes of the format",
            "type": "object",
            "properties": {
                "stream": stream,
                "type": {"enum": tags},
                "condition": true
            },
            "required": ["stream", "type", "condition"],
            "oneOf": variants
        })
    }
}

impl JsonSchema for Processor {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Processor")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let id = generator.subschema_for::<ProcessorId>();
        let stream = generator.subschema_for::<StreamId>();
        let output = generator.subschema_for::<Recipe>();
        let input = generator.subschema_for::<Input>();

        json_schema!({
            "description": "A processor: one recipe, its id, the id of the output stream it produces, \
                            the formula that produces it, and optionally what it \
                            expects of the inputs it reads",
            "type": "object",
            "properties": {
                "format": {"const": 3},
                "id": id,
                "output": stream,
                "inputs": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {"stream": stream, "input": input},
                        "required": ["stream", "input"]
                    }
                },
                "formula": output
            },
            "required": ["format", "id", "output", "formula"]
        })
    }
}

/// The JSON Schema (draft 2020-12) of a processor document, as written by
/// `serde_json`; see the [module documentation](super).
#[must_use]
pub fn processor_json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Processor)).expect("a schema is plain JSON")
}
