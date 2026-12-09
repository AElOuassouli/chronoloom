# Saving and loading

Behind the `serde` feature, which is off by default and adds the `serde`
dependency (`cargo add chronoloom --features serde`), every type that holds data
implements `Serialize` and `Deserialize`, for any self-describing format. The
examples use JSON, and need the feature, so the guide does not compile them: the
same examples run as doctests of the `serialisation` module. A
`TimePointSequence`, a `TimeIntervalSequence`, a `StreamSystem` and a
`Processor` are documents that start with a format version,
`{ "format": 3, .. }`; what is nested in them carries none, and a reader refuses
any version it does not know. A sequence is saved with its `label` and, when it
has one, its `unit` (`"unit": "milliseconds"`; the key is left out when there is
none). A system is saved as its mode (`"mode": "batch"` or `"live"`) and its
streams, each a sequence document whose label is its key; a processor is a
document of its own. An `Expression` is saved as its tree, with no format
version, and reads back to the same expression (see
[Expressions](expressions.md)).

```rust,ignore
use chronoloom::{
    Condition, Formula, Pattern, Processor, StreamSystem, TimePointEvent, TimePointSequence,
};

let mut system = StreamSystem::batch();
system.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(3, 4_i64),
    TimePointEvent::new(9, 8_i64),
]))?;

let saved = serde_json::to_string(&system)?;
let loaded: StreamSystem = serde_json::from_str(&saved)?;
assert_eq!(loaded, system);

// A processor is a document of its own, and a loaded one has been checked.
let processor = Processor::new(
    "busy",
    "busy",
    Formula::occurs(Pattern::new("count", Condition::Greater(5_i64))),
);
let rules = serde_json::to_string(&processor)?;
let rules: Processor = serde_json::from_str(&rules)?;
assert_eq!(rules, processor);

// A reader refuses any format version it does not know.
let future = saved.replacen(r#""format":3"#, r#""format":4"#, 1);
assert!(serde_json::from_str::<StreamSystem>(&future).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Loading validates

A document that loads gives values whose invariants hold, as though they had
been built in code: spans that overlap, touch or come unsorted are normalized,
and one that ends before it starts is refused; point events are sorted, ties
keeping their stored order; an observation time that ends before it starts is
refused, and so is data outside the observation time of its sequence (a point
stamped `i64::MAX` excepted, as documented), and a sequence saved without its
observation time loads with the one its data grows, or, as a stream of a
system, with the system's; and a processor must pass
`Processor::check`, so a stored processor that loads is a valid one. A refusal says what was wrong and names the stream's label, and
a label that appears twice in a system is refused.

## Value types

The point streams of a system and the patterns of a processor are tagged with
the `DType` of their values, as a `DType` is saved: `"bool"`, `"integer"` (for
`i64`), `"float"` (for `f64`) or `"text"` (for `String`): a closed set, the
value types a system accepts, so loading a document with another tag is an
error naming the tag and the stream's label. A tag is read as text only: a number
(which `serde` would otherwise read as the index of a tag), or any other value
that is not text, is an error naming the `type` field and the stream's label. A tag
or a key given as bytes that are valid UTF-8, as some formats write strings,
reads as the same text.

## Floats

A float is a JSON number when it is finite; JSON has no number for the others,
so a NaN, `inf` and `-inf` are written as the text `"NaN"`, `"Infinity"` and
`"-Infinity"` and load back as they were saved (a NaN as `f64::NAN`). This
holds in a system, in a processor's patterns, and in a `TimePointSequence<f64>`
saved as a document of its own; a float nested in another value type of such a
sequence, such as an `Option<f64>`, is written as `serde` writes it, which
`serde_json` writes as `null` when it is not finite. So is the float of a
`Value` or an `Event`: a `Value::Float` of a NaN saved with `serde_json` reads
`{"float": null}`, and does not load back. A finite float is written with the shortest digits that read back as it, and loads back
bit for bit when the parser rounds correctly. The parser is yours: with
`serde_json`, turn on its `float_roundtrip` feature
(`cargo add serde_json --features float_roundtrip`). The `serde` feature of
this crate does not turn it on, so that `serde` users of other formats do not
get `serde_json` (the `json-schema` feature does, through the `serde_json` it
adds). Without it, some values load one unit in the last place off, for
example `3e-300` and `0.9856906946328695`.

The version history and the shapes are in the `serialisation` module
documentation.

## A JSON Schema

The declarations of a processor (see [Declared inputs](processors.md#declared-inputs)) are saved in an `inputs`
array of its document. Behind the `json-schema` feature, which implies `serde`
and adds `schemars` and `serde_json`,
`chronoloom::serialisation::processor_json_schema()` returns the JSON Schema of
the processor document for editors and servers.

```rust,ignore
use chronoloom::serialisation::processor_json_schema;
use chronoloom::{DType, Formula, Input, Processor};

let processor = Processor::new("open", "open", Formula::state("door").or(Formula::state("shut")))
    .with_input("door", Input::Timeline)
    .with_input("temperature", Input::Points(DType::Float));

// Once inputs are declared, `shut` must be one of them.
assert_eq!(processor.validate().unwrap_err().len(), 1);

// The schema describes the document that is saved, `inputs` included.
let schema = processor_json_schema();
assert_eq!(schema["properties"]["format"]["const"], 3);
assert!(schema["properties"]["inputs"].is_object());
```
