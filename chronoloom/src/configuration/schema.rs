//! The JSON Schemas of the description documents, behind the `json-schema`
//! feature.
//!
//! The descriptions and the observation time have hand-written `serde`
//! forms, so they have hand-written schemas that describe what is actually
//! written; the types they hold derive theirs.

use std::borrow::Cow;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};

use crate::primitives::DType;
use crate::sequences::{ObservationTime, SequenceDescription, Unit};
use crate::stream_system::{DatasetMode, SystemDescription};

impl JsonSchema for ObservationTime {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("ObservationTime")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let instant = generator.subschema_for::<i64>();
        json_schema!({
            "description": "The instants `[start, end)` observed, as the pair `[start, end]`, \
                            `start` before `end`",
            "type": "array",
            "items": instant,
            "minItems": 2,
            "maxItems": 2
        })
    }
}

impl JsonSchema for SequenceDescription {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("SequenceDescription")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let label = generator.subschema_for::<String>();
        let unit = generator.subschema_for::<Option<Unit>>();
        let observation_time = generator.subschema_for::<Option<ObservationTime>>();
        // A tag is the saved name of a dtype, or `intervals` for a timeline.
        let tag = |dtype: DType| serde_json::to_value(dtype).expect("a dtype is saved as its name");
        macro_rules! tags_with {
            ([] $($variant:ident($type:ty),)*) => {
                [$(tag(DType::$variant),)* serde_json::Value::from("intervals")]
            };
        }
        let tags = crate::sequences::dtypes!(tags_with,);

        json_schema!({
            "description": "A sequence without its data: its label, the dtype of its points or \
                            `intervals` for a timeline, its unit and its observation time",
            "type": "object",
            "properties": {
                "label": label,
                "type": {"enum": tags},
                "unit": unit,
                "observation_time": observation_time
            },
            "required": ["label", "type"]
        })
    }
}

impl JsonSchema for SystemDescription {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("SystemDescription")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mode = generator.subschema_for::<DatasetMode>();
        let observation_time = generator.subschema_for::<Option<ObservationTime>>();
        let stream = generator.subschema_for::<SequenceDescription>();

        json_schema!({
            "description": "A stream system without its data: its mode, its observation time and \
                            its streams, each a sequence description observed over the system's \
                            observation time",
            "type": "object",
            "properties": {
                "mode": mode,
                "observation_time": observation_time,
                "streams": {"type": "array", "items": stream}
            },
            "required": ["mode", "streams"]
        })
    }
}

/// The JSON Schema (draft 2020-12) of a [`SequenceDescription`] document, as
/// written by `serde_json`; see the [module documentation](super).
#[must_use]
pub fn sequence_description_json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(SequenceDescription))
        .expect("a schema is plain JSON")
}

/// The JSON Schema (draft 2020-12) of a [`SystemDescription`] document, as
/// written by `serde_json`; see the [module documentation](super).
///
/// A schema cannot compare two values, so it does not check that a stream
/// that gives its observation time gives the system's; reading does.
#[must_use]
pub fn system_description_json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(SystemDescription)).expect("a schema is plain JSON")
}
