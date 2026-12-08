//! Saving and loading: the `serde` form of sequences, systems and processors,
//! behind the `serde` feature.
//!
//! Every type of the crate that holds data implements `Serialize` and
//! `Deserialize`, so any self-describing format works; JSON is the one the
//! tests and the examples use. Four types are documents on their own and
//! start with a format version, `{ "format": 3, .. }`: [`TimePointSequence`],
//! [`TimeIntervalSequence`], [`StreamSystem`] (in either mode) and
//! [`Processor`]. Everything nested inside them (observation times, events,
//! formulas) carries no version of its own, so the version belongs to the
//! document and a nested value is the same in every document.
//!
//! ```
//! use chronoloom::{
//!     Condition, Formula, Pattern, Processor, StreamSystem, TimePointEvent, TimePointSequence,
//! };
//!
//! let mut system = StreamSystem::batch();
//! system.insert_stream(TimePointSequence::from_events("count", vec![
//!     TimePointEvent::new(3, 4_i64),
//!     TimePointEvent::new(9, 8_i64),
//! ]))?;
//!
//! let saved = serde_json::to_string(&system)?;
//! let loaded: StreamSystem = serde_json::from_str(&saved)?;
//! assert_eq!(loaded, system);
//!
//! // A processor is a document of its own, and a loaded one has been checked.
//! let processor = Processor::new(
//!     "busy",
//!     "busy",
//!     Formula::occurs(Pattern::new("count", Condition::Greater(5_i64))),
//! );
//! let rules = serde_json::to_string(&processor)?;
//! let rules: Processor = serde_json::from_str(&rules)?;
//! assert_eq!(rules, processor);
//!
//! // A reader refuses any format version it does not know.
//! let future = saved.replacen(r#""format":3"#, r#""format":4"#, 1);
//! assert!(serde_json::from_str::<StreamSystem>(&future).is_err());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! A timeline, as the format writes it:
//!
//! ```
//! use chronoloom::{TimeIntervalEvent, TimeIntervalSequence};
//!
//! let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10).unwrap()]);
//!
//! let text = serde_json::to_string(&up).unwrap();
//! assert_eq!(
//!     text,
//!     r#"{"format":3,"label":"up","observation_time":[0,10],"spans":[[0,10]]}"#
//! );
//! assert_eq!(serde_json::from_str::<TimeIntervalSequence>(&text).unwrap(), up);
//! ```
//!
//! # Validation on read
//!
//! A document that loads always gives values whose invariants hold, however
//! it was written. Loading goes through the same constructors and checks as
//! building the value in code:
//!
//! - A span or an observation time with `start >= end` is refused. Spans
//!   that are unsorted, overlapping or touching are normalized, as
//!   [`TimeIntervalSequence::from_spans`] does.
//! - Point events are sorted by timestamp, events at one instant keeping the
//!   order they were stored in.
//! - Data lies inside the observation time of its sequence, and a document
//!   that places a span or an event outside it is refused, bar one documented
//!   exception: a point stamped `i64::MAX` (see [`ObservationTime`]).
//! - A processor passes [`Processor::check`], no label appears twice in a
//!   system, and no stream twice among the inputs a processor declares. A `While` timeout is
//!   positive.
//! - A system is loaded as it is built in code: its streams are inserted, each
//!   under its label. Every stream's observation time is the system's, and a
//!   document in which one differs is refused, naming the stream's label and
//!   both observation times.
//!
//! A refusal is the error of the format in use, and its message says what was
//! wrong and, for a stream of a system, under which label.
//!
//! # The closed set of value types
//!
//! Point sequences of a system and the patterns of a processor are generic over
//! a value type that the document cannot name by itself, so it is tagged with a
//! `"type"`: the [`DType`] of the values, written as a `DType` is saved, so a
//! declared input `{"points": "float"}` and a stream tagged `"float"` name the
//! same dtype. The set of dtypes is closed:
//!
//! | tag | dtype | Rust type |
//! |---|---|---|
//! | `"bool"` | [`DType::Bool`] | `bool` |
//! | `"integer"` | [`DType::Integer`] | `i64` |
//! | `"float"` | [`DType::Float`] | `f64` |
//! | `"text"` | [`DType::Text`] | `String` |
//!
//! A float is a JSON number when it is finite, `-0.0` included. JSON has no
//! number for the others (RFC 8259, section 6), so a NaN, `inf` and `-inf` are
//! written as the text `"NaN"`, `"Infinity"` and `"-Infinity"`, as OPC UA
//! writes them, in the points of a system and the constants of a pattern
//! alike, and read back as [`f64::NAN`], [`f64::INFINITY`] and
//! [`f64::NEG_INFINITY`]; a NaN keeps neither its sign nor its payload. Any
//! other text where a float is read is refused, naming it.
//!
//! A finite float is written with the shortest digits that read back as it,
//! and loads back bit for bit with a correctly rounded parser. The parser is
//! the caller's: a caller reading documents with `serde_json` needs its
//! `float_roundtrip` feature. The `serde` feature of this crate does not turn
//! it on, so that `serde` users of other formats do not get `serde_json` (the
//! `serde_json` that the `json-schema` feature adds, and this crate's tests,
//! have it on). Without it, some values load one unit in the last place off,
//! for example `3e-300` and `0.9856906946328695`.
//!
//! These are the [`PointValue`] types, so every point stream of a system and
//! every pattern of a processor has one of them. A document with another tag
//! is an error naming the tag, the dtypes the format reads, and the stream; a
//! tag that is not text, a number included, is an error naming the `type`
//! field and the stream. A tag or a key given as bytes that are valid UTF-8, as
//! some formats write strings, reads as the same text. A timeline stream is
//! tagged `"intervals"`. A sequence that is a document on its own is typed by
//! the caller, `TimePointSequence<T>` for any serialisable `T` that borrows
//! nothing (`T: 'static`), and carries no tag.
//! Its values are written as `serde` writes `T`, but for an `f64`, written and
//! read as in a system, a NaN or an infinity as text. A float nested in another
//! `T`, such as an `Option<f64>`, is written as `serde` writes it, which
//! `serde_json` writes as `null` when it is not finite.
//!
//! # Shapes
//!
//! - An [`ObservationTime`] is one `[start, end]` pair, and the spans of a
//!   timeline are a list of them. The open last span of a timeline is written
//!   with the end `null`, from the instant it was (re-)opened, and read back as
//!   open, as a start reads it: covering the observation time past that
//!   instant; the closed spans are cut there, and a closed
//!   span holding that instant is recorded across it, kept when the open span
//!   ends earlier. Every other end is a number, an end of `i64::MAX` included,
//!   which is a closed span to the end of time. Names are lower case with
//!   underscores, and an enum is a string when it holds nothing and a one-key
//!   object when it does: `"any"`, `{"equals": 5}`.
//! - A sequence is its `label`, its `unit` when it has one, `"seconds"` or
//!   `"milliseconds"` (the key is left out when it has none, and a document
//!   without it loads with none), its `observation_time` (left out when the
//!   sequence was observed over no instant; a document without it loads with
//!   the observation time its data grows, as built in code), and its `events`
//!   or `spans`. A `null` observation time is read by document kind: in a
//!   timeline document it means observed over no instant, which is how a timeline observed over no instant that
//!   holds an open span is written, so a closed span beside it is refused; in a
//!   point document it reads as a missing key, and the observation time grows
//!   from the events.
//! - A system is `{ "format": 3, "mode": "batch", .. }`, its mode `"batch"` or
//!   `"live"` ([`DatasetMode`](crate::DatasetMode)), its `observation_time`
//!   (left out when it is `None`, and a document without it loads observed
//!   over no instant), and its `streams` in label order:
//!   `{ "format": 3, "mode", "observation_time", "streams" }`. A stream
//!   is a sequence tagged with its `type`, its `label` its key in the system;
//!   a label that appears twice is refused, naming it. A document of another `mode`
//!   is refused. A processor is not part of a system: it is a document of its
//!   own, its `id`, its `output` id, its `formula` and, when it declares any,
//!   its `inputs`. A system is saved without processors, and a `processors`
//!   field in a system document is ignored on load.
//!
//! # JSON Schema
//!
//! With the `json-schema` feature, [`processor_json_schema`] returns the JSON
//! Schema (draft 2020-12) of the processor document, so an editor or a server
//! can check a document without knowing the types of the crate. Most schemas
//! are derived with `schemars` from the same `serde` attributes as the JSON;
//! [`Pattern`] and the processor document, which are written by hand, have
//! hand-written schemas that describe what is actually written. A
//! system document has no schema yet. The descriptions in it come from the
//! documentation of the types.
//!
//! ```
//! # #[cfg(feature = "json-schema")]
//! # {
//! use chronoloom::serialisation::processor_json_schema;
//! use chronoloom::{DType, Formula, Input, Processor};
//!
//! let processor = Processor::new("open", "open", Formula::state("door").or(Formula::state("shut")))
//!     .with_input("door", Input::Timeline)
//!     .with_input("temperature", Input::Points(DType::Float));
//!
//! // Once inputs are declared, `shut` must be one of them.
//! assert_eq!(processor.validate().unwrap_err().len(), 1);
//!
//! // The schema describes the document that is saved, `inputs` included.
//! let schema = processor_json_schema();
//! assert_eq!(schema["properties"]["format"]["const"], 3);
//! assert!(schema["properties"]["inputs"].is_object());
//! # }
//! ```
//!
//! The schema is kept in `tests/fixtures/processor.schema.json`, without its
//! descriptions, and a test fails on any difference. When a change to the
//! format is intended, decide first whether the format number must change (see
//! below), then run the tests with `CHRONOLOOM_UPDATE_SCHEMA=1` to rewrite the
//! fixture and review the difference.
//!
//! # Format versions
//!
//! The format number changes only when a document written by one version of the
//! crate can no longer be read by the next, and a reader refuses any number it
//! does not know. Fields that are added with a default do not change it.
//!
//! | format | change |
//! |---|---|
//! | 1 | the first version; a processor is one recipe (`output`, `formula`) and lists its declared `inputs`, left out when there are none; a system is its streams and processors |
//! | 2 | a system is its `mode`, `"batch"` or `"live"`, and its streams, without processors (a `processors` field is ignored on load); processor ids; point streams and patterns tagged with their [`DType`]; no transforms, entities, records, metadata, edges or live state; open spans written with a null end; floats that are not finite written as `"NaN"`, `"Infinity"` and `"-Infinity"` |
//! | 3 | a sequence carries its `label`, a plain string, in place of its `attribute` expression and a timeline's `transformation`, and its `unit` when it has one; a system's `streams` are sequence documents keyed by their `label`, without the `stream` id |
//!
//! A format 1 or 2 document is refused, as any number this version does not know.
//!
//! [`ObservationTime`]: crate::ObservationTime
//! [`DType`]: crate::DType
//! [`DType::Bool`]: crate::DType::Bool
//! [`DType::Integer`]: crate::DType::Integer
//! [`DType::Float`]: crate::DType::Float
//! [`DType::Text`]: crate::DType::Text
//! [`Pattern`]: crate::Pattern
//! [`PointValue`]: crate::PointValue
//! [`Processor`]: crate::Processor
//! [`Processor::check`]: crate::Processor::check
//! [`StreamSystem`]: crate::StreamSystem
//! [`TimeIntervalSequence`]: crate::TimeIntervalSequence
//! [`TimeIntervalSequence::from_spans`]: crate::TimeIntervalSequence::from_spans
//! [`TimePointSequence`]: crate::TimePointSequence

use core::fmt;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::primitives::Timestamp;

mod observation_time;
mod point_values;
mod processor;
#[cfg(feature = "json-schema")]
mod schema;
mod sequences;
mod stream_system;
mod type_tag;

pub(crate) use point_values::{DocumentValue, DocumentValueRef};
#[cfg(feature = "json-schema")]
pub use schema::processor_json_schema;
pub(crate) use type_tag::{supported_value_types, TextTagged, TypeTag};

/// The format number of the documents this version of the crate writes and
/// reads. See the [module documentation](self) for what each number means.
pub const FORMAT_VERSION: u32 = 3;

/// The `"format"` field of a document: writes [`FORMAT_VERSION`], and refuses
/// any other number as soon as it is read.
pub(crate) struct Format;

impl Serialize for Format {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(FORMAT_VERSION)
    }
}

impl<'de> Deserialize<'de> for Format {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let found = u32::deserialize(deserializer)?;
        if found == FORMAT_VERSION {
            Ok(Self)
        } else {
            Err(de::Error::custom(format_args!(
                "unsupported format version {found}: this version of chronoloom reads version \
                 {FORMAT_VERSION}"
            )))
        }
    }
}

/// A body with the format number of a document in front of it.
#[derive(Serialize, Deserialize)]
pub(crate) struct Document<B> {
    pub(crate) format: Format,
    #[serde(flatten)]
    pub(crate) body: B,
}

/// Reads the timeout of a `While` formula, refusing one that holds nothing.
pub(crate) fn positive_timeout<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Timestamp>, D::Error> {
    match Option::<Timestamp>::deserialize(deserializer)? {
        Some(timeout) if timeout <= 0 => Err(de::Error::custom(format_args!(
            "a timeout holds at least one tick, got {timeout}"
        ))),
        timeout => Ok(timeout),
    }
}

/// A message for an error that names a stream of a system.
pub(crate) fn stream_error(id: impl fmt::Display, problem: impl fmt::Display) -> String {
    format!("stream `{id}`: {problem}")
}
