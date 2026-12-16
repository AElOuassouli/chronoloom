//! Configuration: what a sequence or a system is, without its data, in its
//! `serde` form, behind the `serde` feature.
//!
//! The configuration of a sequence is its label, the dtype of its points (or
//! that it is an interval sequence), its unit and its observation time: a
//! [`SequenceDescription`]. The configuration of a system is its mode, its
//! observation time and the descriptions of its streams: a
//! [`SystemDescription`]. Both are saved and loaded with any self-describing
//! format; JSON is the one the tests and the examples use. The data, the
//! events and spans the sequences hold, is not configuration and is not
//! saved with it: sequences and systems have no `serde` form of their own.
//!
//! A document is its body alone, with no format version. A field the reader
//! does not know, such as the `format` of older documents, is ignored.
//!
//! A plain `derive` of `Serialize`, `Deserialize` or `JsonSchema` stays on its
//! type; a hand-written implementation of one of them, and the machinery the
//! implementations share, live in this module.
//!
//! ```
//! use chronoloom::{StreamSystem, SystemDescription, TimePointEvent, TimePointSequence};
//!
//! let mut system = StreamSystem::batch();
//! system.insert_stream(TimePointSequence::from_events("count", vec![
//!     TimePointEvent::new(3, 4_i64),
//!     TimePointEvent::new(9, 8_i64),
//! ]))?;
//!
//! let saved = serde_json::to_string(&system.description())?;
//! assert_eq!(
//!     saved,
//!     r#"{"mode":"batch","observation_time":[3,10],"streams":[{"type":"integer","label":"count"}]}"#
//! );
//! let loaded: SystemDescription = serde_json::from_str(&saved)?;
//! let empty = StreamSystem::from_description(&loaded)?;
//! assert_eq!(empty.description(), system.description());
//! assert!(empty.get("count").is_some_and(|stream| stream.is_empty()));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Shapes
//!
//! - An [`ObservationTime`] is one `[start, end]` pair. Names are lower case
//!   with underscores, and an enum is a string when it holds nothing, as a
//!   system's mode `"batch"`, and a one-key object when it does, as an
//!   expression's shape `{"points": "float"}`.
//! - A sequence description is its `label`, its `type` (see below), its
//!   `unit` when it has one, `"seconds"` or `"milliseconds"`, and its
//!   `observation_time` when it has one. A key left out, or `null`, reads as
//!   `None`; `null` is never written.
//! - A system description is its `mode`, `"batch"` or `"live"`
//!   ([`DatasetMode`](crate::DatasetMode)), its `observation_time` (left out
//!   when it is `None`), and its `streams`, each a sequence description
//!   written without its `observation_time`, which is the system's: a stream
//!   that leaves the key out reads with the system's, and one that gives it
//!   must give the system's or is refused, naming its label. A label that
//!   appears twice is refused, naming it.
//!
//! # The closed set of types
//!
//! A sequence description is tagged with a `"type"`: the [`DType`] of the
//! values of its points, written as a `DType` is saved, or `"intervals"` for
//! an interval sequence. The set is closed:
//!
//! | tag | dtype | sequence |
//! |---|---|---|
//! | `"bool"` | [`DType::Bool`] | points of `bool` |
//! | `"integer"` | [`DType::Integer`] | points of `i64` |
//! | `"float"` | [`DType::Float`] | points of `f64` |
//! | `"text"` | [`DType::Text`] | points of `String` |
//! | `"intervals"` | none | an interval sequence |
//!
//! A description with another tag is an error naming the tag and the tags the
//! format reads; a tag that is not text, a number included, is an error
//! naming the `type` field. A tag or a key given as bytes that are valid
//! UTF-8, as some formats write strings, reads as the same text. In a system,
//! these errors name the stream's label too.
//!
//! # Validation on read
//!
//! A document that loads gives a description that can be built: an
//! observation time with `start >= end` is refused, and so are an unknown
//! unit, an unknown mode and, in a system, a label given twice or a stream
//! observed otherwise than the system. A refusal is the error of the format
//! in use, and its message says what was wrong and, for a stream of a
//! system, under which label.
//!
//! # Other values
//!
//! Every other type of the crate with a `serde` form derives it, but for
//! [`TimeIntervalEvent`](crate::TimeIntervalEvent), whose `start` and `end`
//! are checked on read. A float of a [`Value`](crate::Value) or an
//! [`Event`](crate::Event) is written as `serde` writes an `f64`, which
//! `serde_json` writes as `null` when it is not finite.
//!
//! # JSON Schema
//!
//! Behind the `json-schema` feature, [`sequence_description_json_schema`] and
//! [`system_description_json_schema`] give the JSON Schema (draft 2020-12) of
//! both documents. A schema cannot compare two values, so the system's does
//! not check that a stream observed over an observation time is observed over
//! the system's, nor that `start` comes before `end`; reading does.
//!
//! [`ObservationTime`]: crate::ObservationTime
//! [`DType`]: crate::DType
//! [`DType::Bool`]: crate::DType::Bool
//! [`DType::Integer`]: crate::DType::Integer
//! [`DType::Float`]: crate::DType::Float
//! [`DType::Text`]: crate::DType::Text
//! [`SequenceDescription`]: crate::SequenceDescription
//! [`SystemDescription`]: crate::SystemDescription

mod observation_time;
#[cfg(feature = "json-schema")]
mod schema;
mod sequence_description;
mod system_description;
mod type_tag;

#[cfg(feature = "json-schema")]
pub use schema::{sequence_description_json_schema, system_description_json_schema};
