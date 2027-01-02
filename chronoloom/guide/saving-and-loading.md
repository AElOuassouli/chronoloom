# Saving and loading

A sequence or a system is saved in two parts: its configuration, as a
description, and its data, as chunks of events. To save both to files in one
call, see [Parquet files](#parquet-files).

Behind the `serde` feature, which is off by default and adds the `serde`
dependency (`cargo add chronoloom --features serde`), the configuration of a
sequence or a system is saved and loaded with any self-describing format. The
configuration is a description without the data: a `SequenceDescription` is a
sequence's label, the `DType` of its points (or that it is an interval sequence), its
unit and its observation time; a `SystemDescription` is a system's mode, its
observation time and the descriptions of its streams. `description()` reads
one off a `Sequence` or a `StreamSystem`, and `from_description` builds an
empty sequence, or a system with every stream declared and empty, ready to
record into. The data, the events and spans, is not saved with it:
sequences and systems have no `serde` form of their own, and their data
goes through `io` (see [The data](#the-data)). An `Expression` is saved as
its tree, and reads back to the same expression (see
[Expressions](expressions.md)).

The examples use JSON, and need the feature: the guide's examples are
compiled and run when it is on.

```rust
use chronoloom::{StreamSystem, SystemDescription, TimePointEvent, TimePointSequence};

let mut system = StreamSystem::batch();
system.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(3, 4_i64),
    TimePointEvent::new(9, 8_i64),
]))?;

let saved = serde_json::to_string(&system.description())?;
assert_eq!(
    saved,
    r#"{"mode":"batch","observation_time":[3,10],"streams":[{"type":"integer","label":"count"}]}"#
);
let loaded: SystemDescription = serde_json::from_str(&saved)?;
let empty = StreamSystem::from_description(&loaded)?;
assert_eq!(empty.description(), system.description());
assert!(empty.get("count").is_some_and(|stream| stream.is_empty()));
# Ok::<(), Box<dyn std::error::Error>>(())
```

A description is written with its `label`, its `type`, its `unit` when it has
one (`"unit": "milliseconds"`) and its `observation_time` when it has one, as
the pair `[start, end]`. A system's description is written as its mode
(`"mode": "batch"` or `"live"`), its observation time and its streams, each
without its observation time, which is the system's. The full shapes are in
the `configuration` module documentation.

## Loading validates

A description that loads can be built: an observation time that ends before
it starts is refused, and so are an unknown unit or mode. In a system, a
label that appears twice is refused, and so is a stream that gives an
observation time other than the system's; a stream that gives none reads with
the system's. A refusal says what was wrong and names the stream's label.
`StreamSystem::from_description` refuses the same two cases in a description
built in code, with `RecordError::Duplicate` and
`RecordError::ObservationTimeDiffers`.

## Types

A description is tagged with its `type`: the `DType` of the values of its
points, as a `DType` is saved, `"bool"`, `"integer"` (for `i64`), `"float"`
(for `f64`) or `"text"` (for `String`), or `"intervals"` for an interval sequence. The
set is closed, so loading a description with another tag is an error naming
the tag (and, in a system, the stream's label). A tag is read as text only: a
number (which `serde` would otherwise read as the index of a tag), or any
other value that is not text, is an error naming the `type` field. A tag or a
key given as bytes that are valid UTF-8, as some formats write strings, reads
as the same text.

## A JSON Schema

Behind the `json-schema` feature, `sequence_description_json_schema()` and
`system_description_json_schema()`, in the `configuration` module, give the
JSON Schema of each description document.

## Values and events

A `Value` and an `Event` are saved as `serde` derives them. Their float is
written as `serde` writes an `f64`, which `serde_json` writes as `null` when
it is not finite: a `Value::Float` of a NaN saved with `serde_json` reads
`{"float": null}`, and does not load back. [Parquet files](#parquet-files)
keep every float.

## The data

The data goes through the `io` module, in chunks: a `Chunk` is events by
stream label, what `StreamSystem::record_batch` takes. A `Source` gives
chunks until it has none left, and a `Sink` takes them. `io::export_system`
writes a system's data to a sink, one chunk per stream that holds data, in
label order, as the events `Sequence::events` gives; `io::import_system`
builds the system a description describes, records each chunk of a source
into it, all or nothing per chunk, and widens it to the description's
observation time. `io::export_sequence` and `io::import_sequence` do the same
for one sequence. `MemorySink` keeps the chunks in memory and `MemorySource`
gives them back; `io::parquet::ParquetSink` and `io::parquet::ParquetSource` do
so with files (see [Parquet files](#parquet-files)).

```rust
use chronoloom::io::{self, MemorySink, MemorySource};
use chronoloom::{StreamSystem, SystemDescription, TimeIntervalSequence, TimePointEvent, TimePointSequence};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::from_events("count", vec![
    TimePointEvent::new(3, 4_i64),
    TimePointEvent::new(9, 8_i64),
]))?;
let mut door = TimeIntervalSequence::new("door");
door.record_interval(0, Some(4))?;
door.record_interval(6, None)?;
room.insert_stream(door)?;

let saved = serde_json::to_string(&room.description())?;
let mut sink = MemorySink::new();
io::export_system(&room, &mut sink)?;
assert_eq!(sink.chunks().len(), 2);

let description: SystemDescription = serde_json::from_str(&saved)?;
let mut source = MemorySource::new(sink.into_chunks());
let loaded = io::import_system(&description, &mut source)?;
assert_eq!(loaded, room);
# Ok::<(), Box<dyn std::error::Error>>(())
```

How the data is cut into chunks does not change what is imported, with one
exception: an interval not closed and a closed interval at the same start
are, in one chunk, one span open since that start, recorded across it up to
the closed interval's end (see [Recording events](recording-events.md)). In
separate chunks, the open interval's chunk first gives the closed span alone,
and the closed interval's chunk first is refused, with
`IntervalError::StartBeforeLastEnd`. Export writes a stream's events in one
chunk, so it never separates them.

Exported, then imported with its own description, a system or a sequence is
equal to itself, and a float NaN comes back bit for bit. A stream holding a
NaN is not equal even to itself, saved or not: that is how `Sequence`
equality treats a NaN (see its type documentation), not a loss in saving.

An import refuses, with `io::ImportError`, a chunk naming a label the
description does not declare (`RecordError::Unknown`), events a stream does
not accept (`RecordError::Refused`), data outside the description's
observation time (`RecordError::NotCovering`) and a description that
describes no system; a source that fails gives its own error, as
`ImportError::Source`. Nothing is imported then.

## Parquet files

Behind the `parquet` feature, which turns `serde` on
(`cargo add chronoloom --features parquet`), three pairs of functions of
the `io::parquet` module save the description and the data together, and load
them back:

| save | load | on disk |
| --- | --- | --- |
| `save_sequence` | `load_sequence` | one file |
| `save_sequences` | `load_sequences`, in label order | a folder, a file for each sequence |
| `save_system` | `load_system` | a folder, a file for each stream, and `description.json` |

```text
room/
├── description.json          the system's description
├── door%2Fopen.parquet       intervals, labelled "door/open"
├── motion.parquet            points of text
└── temperature.parquet       points of float
```

What is loaded is equal to what was saved, streams without events and
intervals not closed included, and a float NaN comes back bit for bit. The
[`files` example](../examples/files.rs) saves and loads a room in each of the
three ways; it runs with `cargo run --features parquet --example files`.

A stream file is an ordinary Parquet file, which other tools can read. Points
are a `timestamp` and a `value` column, intervals a `start` and an `end`
column, `end` being null while the interval is not closed. The stream's
description is in the file's metadata, as JSON under the key
`chronoloom.description`; pyarrow shows it in a table's metadata, and keeps it
when it writes the table back. It alone says which stream the file holds: the
name of a file in a folder is only the label made safe for a file system, every
byte other than an ASCII letter, a digit, `_` and `-` written as `%` and two
hexadecimal digits.

Nothing is overwritten: saving refuses a file that exists and a folder that is
not empty, with `ParquetFileError::AlreadyExists`. Saving to a folder also
refuses two labels whose file names differ only by case, such as `motion` and
`Motion`. `load_system` refuses a folder whose `description.json` and stream
files do not agree, naming the label; `load_sequences` does not read
`description.json`, so it also loads the folder of a system. The save functions
fail with a `ParquetFileError`, which names the path, and the load functions
with an `ImportError` that holds one when the files are at fault.

Every stream file of a folder stays open until the save or the load ends, so
the operating system's limit on open files bounds the number of streams: it is
256 by default on macOS, for about 250 streams. A save that reaches it fails
with `ParquetFileError::Io` and leaves files that cannot be read in the folder.
Delete the folder before trying again: a second save to it fails with
`ParquetFileError::AlreadyExists`.

`ParquetSink` and `ParquetSource` write and read the same files chunk by chunk.
The sink is created with the descriptions of its streams, writes each stream's
events of a chunk as one row group, and must be ended with `finish`: dropped
without it, it leaves files that cannot be read. The source gives one chunk per
row group, the streams of a folder in label order.
