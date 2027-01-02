//! Parquet stream files: every type of sequence written to a file and read
//! back, chunk for chunk and floats bit for bit, the format on disk, and what
//! the sink and the source refuse.
#![cfg(feature = "parquet")]

#[path = "common/random.rs"]
mod common;
#[path = "common/events.rs"]
mod events;

use std::error::Error as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
use arrow_schema::{DataType, Field, Schema};
use chronoloom::io::{self, Chunk, ParquetFileError, ParquetSink, ParquetSource, Sink, Source};
use chronoloom::{
    DType, Event, ObservationTime, Sequence, SequenceDescription, SequenceError, TimePointEvent,
    Unit, Value,
};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::KeyValue;

use common::{for_each_seed, property_cases, Random};
use events::same_events;

/// The metadata key that holds a stream's description.
const DESCRIPTION_KEY: &str = "chronoloom.description";

/// The type of every stream: points of each dtype, and intervals.
const TYPES: [Option<DType>; 5] = [
    Some(DType::Bool),
    Some(DType::Integer),
    Some(DType::Float),
    Some(DType::Text),
    None,
];

/// A path in the temporary folder, whose file is removed when it is dropped.
struct TemporaryFile(PathBuf);

impl TemporaryFile {
    /// A path named after `test`, with no file there yet.
    fn new(test: &str) -> Self {
        let name = format!("chronoloom-parquet-{test}-{}.parquet", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        Self(path)
    }
}

impl AsRef<Path> for TemporaryFile {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

fn described(label: &str, dtype: Option<DType>) -> SequenceDescription {
    SequenceDescription::new(label, dtype, None, None)
}

fn chunk(label: &str, events: Vec<Event>) -> Chunk {
    Chunk::from([(label.to_owned(), events)])
}

/// A finished file at `path` holding `chunks`.
fn write(path: &TemporaryFile, description: &SequenceDescription, chunks: &[Chunk]) {
    let mut sink = ParquetSink::create_file(path, description).expect("the file is created");
    for chunk in chunks {
        sink.write_chunk(chunk.clone())
            .expect("the chunk is written");
    }
    sink.finish().expect("the file is finished");
}

/// Every chunk left in `source`.
fn read(source: &mut ParquetSource) -> Vec<Chunk> {
    std::iter::from_fn(|| source.next_chunk().expect("the chunk is read")).collect()
}

/// Asserts that `back` holds the chunks of `written`, floats by their bits.
fn assert_same_chunks(back: &[Chunk], written: &[Chunk], context: &str) {
    assert_eq!(back.len(), written.len(), "{context}");
    for (back, written) in back.iter().zip(written) {
        assert!(
            back.keys().eq(written.keys())
                && back
                    .values()
                    .zip(written.values())
                    .all(|(back, written)| same_events(back, written)),
            "{context}: {back:?} is not {written:?}"
        );
    }
}

/// Asserts that `sequence`, exported to a file and imported back with the
/// description the file holds, is the same, floats by their bits.
fn assert_round_trips(path: &TemporaryFile, sequence: &Sequence, context: &str) {
    let mut sink =
        ParquetSink::create_file(path, &sequence.description()).expect("the file is created");
    io::export_sequence(sequence, &mut sink).expect("the sequence is exported");
    sink.finish().expect("the file is finished");

    let mut source = ParquetSource::open_file(path).expect("the file opens");
    assert_eq!(source.descriptions(), [sequence.description()], "{context}");
    let description = source.descriptions()[0].clone();
    let back = io::import_sequence(&description, &mut source).expect("the sequence is imported");
    assert_eq!(back.description(), sequence.description(), "{context}");
    assert!(
        same_events(&back.events(), &sequence.events()),
        "{context}: {back:?} is not {sequence:?}"
    );
    let holds_nan = sequence != &sequence.clone();
    assert!(holds_nan || back == *sequence, "{context}");
}

/// A Parquet file written without `chronoloom`, with `metadata` and one
/// non-null column of each of `columns`.
fn write_foreign(path: &TemporaryFile, metadata: Option<&str>, columns: Vec<(&str, ArrayRef)>) {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, column)| Field::new(*name, column.data_type().clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let arrays = columns.into_iter().map(|(_, column)| column).collect();
    let batch = RecordBatch::try_new(Arc::clone(&schema), arrays).expect("the columns fit");
    let file = File::create(path).expect("the file is created");
    let mut writer = ArrowWriter::try_new(file, schema, None).expect("the writer starts");
    writer.write(&batch).expect("the batch is written");
    if let Some(metadata) = metadata {
        writer.append_key_value_metadata(KeyValue::new(
            DESCRIPTION_KEY.to_owned(),
            metadata.to_owned(),
        ));
    }
    writer.close().expect("the file is finished");
}

fn integers(values: &[i64]) -> ArrayRef {
    Arc::new(Int64Array::from(values.to_vec()))
}

/// The error of opening `path`, which names it.
fn open_error(path: &Path) -> ParquetFileError {
    let error = ParquetSource::open_file(path).expect_err("the file is refused");
    assert_names(&error, path);
    error
}

fn assert_names(error: &ParquetFileError, path: &Path) {
    let message = error.to_string();
    assert!(
        message.contains(&path.display().to_string()),
        "`{message}` names {}",
        path.display()
    );
}

// Round trips

#[test]
fn a_drawn_sequence_of_every_type_round_trips() {
    for_each_seed(property_cases(), |random, seed| {
        for (index, dtype) in TYPES.into_iter().enumerate() {
            let path = TemporaryFile::new("drawn-sequence");
            let label = format!("stream/{index} é");
            let mut sequence = events::empty_sequence(random, &label, dtype);
            let drawn = events::accepted(random, dtype, common::DOMAIN_START, common::DOMAIN_END);
            sequence
                .record_batch(drawn)
                .expect("the events are accepted");
            assert_round_trips(&path, &sequence, &format!("seed {seed}, {dtype:?}"));
        }
    });
}

#[test]
fn a_unit_and_an_observation_time_round_trip() {
    for dtype in TYPES {
        let path = TemporaryFile::new("unit-and-observation-time");
        let observed = ObservationTime::new(-50, 1_000).expect("the span is not empty");
        let description =
            SequenceDescription::new("observed", dtype, Some(Unit::Milliseconds), Some(observed));
        let sequence = Sequence::from_description(&description);
        assert_round_trips(&path, &sequence, &format!("{dtype:?}"));
    }
}

#[test]
fn an_empty_stream_is_a_file_with_no_row_group() {
    for dtype in TYPES {
        let path = TemporaryFile::new("empty-stream");
        let sequence = Sequence::from_description(&described("empty", dtype));
        assert_round_trips(&path, &sequence, &format!("{dtype:?}"));

        let mut source = ParquetSource::open_file(&path).expect("the file opens");
        assert_eq!(read(&mut source), []);
    }
}

#[test]
fn floats_keep_their_bits() {
    let path = TemporaryFile::new("float-bits");
    let floats = [
        f64::from_bits(0x7ff8_0000_dead_beef),
        f64::from_bits(0xfff0_0000_0000_0001),
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -0.0,
        f64::MIN_POSITIVE / 2.0,
    ];
    let events: Vec<Event> = (0..)
        .zip(floats)
        .map(|(at, value)| point(at, value))
        .collect();
    let mut sequence = Sequence::from_description(&described("x", Some(DType::Float)));
    sequence.record_batch(events).expect("the events fit");
    assert_round_trips(&path, &sequence, "floats");

    let mut source = ParquetSource::open_file(&path).expect("the file opens");
    let bits: Vec<u64> = read(&mut source)[0]["x"]
        .iter()
        .map(|event| match event {
            Event::Point(point) => match point.value() {
                Value::Float(value) => value.to_bits(),
                other => panic!("{other:?} is a float"),
            },
            Event::Interval { .. } => panic!("{event:?} is a point"),
        })
        .collect();
    assert_eq!(bits, floats.map(f64::to_bits));
}

#[test]
fn the_ends_of_the_timestamp_range_round_trip() {
    for dtype in events::DTYPES {
        let path = TemporaryFile::new("timestamp-range-points");
        let mut sequence = Sequence::from_description(&described("x", Some(dtype)));
        let value = events::value(&mut Random::new(1), dtype);
        sequence
            .record_batch(vec![point(i64::MIN, value.clone()), point(i64::MAX, value)])
            .expect("the events fit");
        assert_round_trips(&path, &sequence, &format!("{dtype:?}"));
    }

    let path = TemporaryFile::new("timestamp-range-intervals");
    let mut sequence = Sequence::from_description(&described("x", None));
    sequence
        .record_batch(vec![interval(i64::MIN, Some(i64::MAX))])
        .expect("the interval fits");
    assert_round_trips(&path, &sequence, "intervals");
}

#[test]
fn an_interval_not_closed_has_a_null_end() {
    let path = TemporaryFile::new("null-end");
    let mut sequence = Sequence::from_description(&described("door", None));
    sequence
        .record_batch(vec![interval(0, Some(4)), interval(6, None)])
        .expect("the intervals fit");
    assert_round_trips(&path, &sequence, "door");

    let file = File::open(&path).expect("the file opens");
    let batch = ParquetRecordBatchReaderBuilder::try_new(file)
        .and_then(ParquetRecordBatchReaderBuilder::build)
        .expect("the file is Parquet")
        .next()
        .expect("the file holds a row group")
        .expect("the row group is read");
    let ends: &Int64Array = batch
        .column_by_name("end")
        .and_then(|column| column.as_any().downcast_ref())
        .expect("the ends are integers");
    assert_eq!(ends.iter().collect::<Vec<_>>(), [Some(4), None]);
}

// The format

#[test]
fn a_file_has_the_columns_of_its_type_and_its_description() {
    let value = |data_type| {
        vec![
            Field::new("timestamp", DataType::Int64, false),
            Field::new("value", data_type, false),
        ]
    };
    let expected = [
        ("bool", value(DataType::Boolean)),
        ("integer", value(DataType::Int64)),
        ("float", value(DataType::Float64)),
        ("text", value(DataType::Utf8)),
        (
            "intervals",
            vec![
                Field::new("start", DataType::Int64, false),
                Field::new("end", DataType::Int64, true),
            ],
        ),
    ];
    for (dtype, (tag, fields)) in TYPES.into_iter().zip(expected) {
        let path = TemporaryFile::new("format");
        write(&path, &described("x", dtype), &[]);
        let file = File::open(&path).expect("the file opens");
        let reader = ParquetRecordBatchReaderBuilder::try_new(file).expect("the file is Parquet");
        assert_eq!(
            **reader.schema().fields(),
            *Schema::new(fields).fields,
            "{tag}"
        );

        let metadata = reader.metadata().file_metadata().key_value_metadata();
        let description = metadata
            .into_iter()
            .flatten()
            .find(|entry| entry.key == DESCRIPTION_KEY)
            .and_then(|entry| entry.value.clone());
        assert_eq!(
            description,
            Some(format!(r#"{{"type":"{tag}","label":"x"}}"#))
        );
    }
}

// Chunks

#[test]
fn the_chunks_read_are_the_chunks_written() {
    for_each_seed(property_cases(), |random, seed| {
        let dtype = events::shape(random);
        let path = TemporaryFile::new("drawn-chunks");
        let chunks: Vec<Chunk> = (0..random.below(6))
            .map(|_| events::accepted(random, dtype, common::DOMAIN_START, common::DOMAIN_END))
            .filter(|events| !events.is_empty())
            .map(|events| chunk("x", events))
            .collect();
        write(&path, &described("x", dtype), &chunks);

        let file = File::open(&path).expect("the file opens");
        let reader = ParquetRecordBatchReaderBuilder::try_new(file).expect("the file is Parquet");
        assert_eq!(
            reader.metadata().num_row_groups(),
            chunks.len(),
            "seed {seed}"
        );

        let mut source = ParquetSource::open_file(&path).expect("the file opens");
        assert_same_chunks(&read(&mut source), &chunks, &format!("seed {seed}"));
        assert!(
            matches!(source.next_chunk(), Ok(None)),
            "seed {seed}: the source stays at its end"
        );
    });
}

#[test]
fn an_interval_not_closed_and_a_closed_one_at_its_start_stay_in_one_chunk() {
    let path = TemporaryFile::new("same-start");
    let chunks = [
        chunk("door", vec![interval(0, Some(2))]),
        chunk("door", vec![interval(5, None), interval(5, Some(8))]),
    ];
    write(&path, &described("door", None), &chunks);

    let mut source = ParquetSource::open_file(&path).expect("the file opens");
    assert_eq!(read(&mut source), chunks);
}

#[test]
fn a_chunk_larger_than_the_default_row_group_is_one_row_group() {
    let path = TemporaryFile::new("large-chunk");
    // One more than the rows the writer puts in a row group by default.
    let events: Vec<Event> = (0..=1024 * 1024).map(|at| point(at, at % 7)).collect();
    let chunks = [chunk("x", events), chunk("x", vec![point(-1, 0)])];
    write(&path, &described("x", Some(DType::Integer)), &chunks);

    let mut source = ParquetSource::open_file(&path).expect("the file opens");
    let back = read(&mut source);
    assert!(back == chunks, "the two chunks come back as they were");
}

#[test]
fn a_chunk_without_events_writes_nothing() {
    let path = TemporaryFile::new("empty-chunks");
    let chunks = [Chunk::new(), chunk("x", Vec::new())];
    write(&path, &described("x", Some(DType::Bool)), &chunks);

    let mut source = ParquetSource::open_file(&path).expect("the file opens");
    assert_eq!(read(&mut source), []);
}

// What the sink refuses

#[test]
fn an_existing_file_is_not_overwritten() {
    let path = TemporaryFile::new("already-exists");
    fs::write(&path, "kept").expect("the file is written");

    let error = ParquetSink::create_file(&path, &described("x", None)).expect_err("it exists");
    assert!(matches!(&error, ParquetFileError::AlreadyExists { path: named } if *named == path.0));
    assert_names(&error, &path.0);
    assert!(error.source().is_none());
    assert_eq!(fs::read(&path).expect("the file is read"), b"kept");
}

#[test]
fn a_file_in_a_missing_folder_is_an_io_error() {
    let path = TemporaryFile::new("missing-folder").0.join("x.parquet");
    let error = ParquetSink::create_file(&path, &described("x", None)).expect_err("no folder");
    assert!(matches!(&error, ParquetFileError::Io { path: named, .. } if *named == path));
    assert_names(&error, &path);
    assert!(error
        .source()
        .is_some_and(|source| source.is::<std::io::Error>()));
}

#[test]
fn a_chunk_naming_another_label_is_refused_whole() {
    let path = TemporaryFile::new("unknown-label");
    let description = described("x", Some(DType::Integer));
    let mut sink = ParquetSink::create_file(&path, &description).expect("the file is created");

    // `x` comes first, and is not written either.
    let mut refused = chunk("x", vec![point(1, 1_i64)]);
    refused.insert("y".to_owned(), Vec::new());
    let error = sink.write_chunk(refused).expect_err("`y` is not declared");
    assert!(
        matches!(&error, ParquetFileError::UnknownLabel { path: named, label } if *named == path.0 && label == "y")
    );
    assert_names(&error, &path.0);

    let accepted = chunk("x", vec![point(2, 2_i64)]);
    sink.write_chunk(accepted.clone())
        .expect("the sink takes other chunks");
    sink.finish().expect("the file is finished");
    let mut source = ParquetSource::open_file(&path).expect("the file opens");
    assert_eq!(read(&mut source), [accepted]);
}

#[test]
fn events_of_another_type_are_refused() {
    let interval = || interval(3, Some(4));
    let mismatch = |expected, found| SequenceError::DTypeMismatch { expected, found };
    let cases = [
        (Some(DType::Float), interval(), SequenceError::ShapeMismatch),
        (None, point(3, true), SequenceError::ShapeMismatch),
        (
            Some(DType::Bool),
            point(3, "on"),
            mismatch(DType::Bool, DType::Text),
        ),
        (
            Some(DType::Integer),
            point(3, 1.0),
            mismatch(DType::Integer, DType::Float),
        ),
        (
            Some(DType::Float),
            point(3, 1_i64),
            mismatch(DType::Float, DType::Integer),
        ),
        (
            Some(DType::Text),
            point(3, false),
            mismatch(DType::Text, DType::Bool),
        ),
    ];
    for (dtype, event, expected) in cases {
        let path = TemporaryFile::new("events-do-not-fit");
        let mut sink =
            ParquetSink::create_file(&path, &described("x", dtype)).expect("the file is created");
        // After an event that fits.
        let fitting = match dtype {
            Some(dtype) => point(1, events::value(&mut Random::new(1), dtype)),
            None => interval(),
        };
        let refused = sink
            .write_chunk(chunk("x", vec![fitting, event]))
            .expect_err("the event does not fit");
        assert_names(&refused, &path.0);
        assert!(refused.source().is_some());
        match refused {
            ParquetFileError::EventsDoNotFit {
                path: named,
                label,
                error,
            } => assert_eq!(
                (named, label, error),
                (path.0.clone(), "x".into(), expected)
            ),
            other => panic!("{other:?} is not about the events"),
        }

        sink.finish().expect("the file is finished");
        let mut source = ParquetSource::open_file(&path).expect("the file opens");
        assert_eq!(read(&mut source), []);
    }
}

// What the source refuses

#[test]
fn a_path_that_cannot_be_read_is_an_io_error() {
    let missing = TemporaryFile::new("missing-file");
    for path in [missing.as_ref(), &std::env::temp_dir()] {
        let error = open_error(path);
        assert!(matches!(&error, ParquetFileError::Io { path: named, .. } if named == path));
        assert!(error.source().is_some());
    }
}

#[test]
fn a_parquet_file_without_a_description_is_refused() {
    let path = TemporaryFile::new("no-description");
    let columns = vec![("timestamp", integers(&[1])), ("value", integers(&[2]))];
    write_foreign(&path, None, columns);

    let error = open_error(&path.0);
    assert!(
        matches!(&error, ParquetFileError::NotAStreamFile { path: named, .. } if *named == path.0)
    );
    assert!(error.source().is_none());
}

#[test]
fn a_description_that_does_not_parse_is_refused() {
    for broken in [
        "{",
        r#"{"label":"x"}"#,
        r#"{"label":"x","type":"decimal"}"#,
        r#"{"label":"x","type":"integer","observation_time":[5,5]}"#,
    ] {
        let path = TemporaryFile::new("broken-description");
        let columns = vec![("timestamp", integers(&[1])), ("value", integers(&[2]))];
        write_foreign(&path, Some(broken), columns);

        let error = open_error(&path.0);
        assert!(
            matches!(&error, ParquetFileError::NotAStreamFile { path: named, .. } if *named == path.0)
        );
        assert!(
            error
                .source()
                .is_some_and(|source| source.is::<serde_json::Error>()),
            "{broken}"
        );
    }
}

#[test]
fn columns_that_are_not_those_of_the_type_are_refused() {
    let text = || -> ArrayRef { Arc::new(StringArray::from(vec!["2"])) };
    let integer = r#"{"label":"x","type":"integer"}"#;
    let cases = [
        // Another type, another name, another order, one too few, one too many.
        (
            integer,
            vec![("timestamp", integers(&[1])), ("value", text())],
        ),
        (
            integer,
            vec![("timestamp", integers(&[1])), ("values", integers(&[2]))],
        ),
        (
            integer,
            vec![("value", integers(&[2])), ("timestamp", integers(&[1]))],
        ),
        (integer, vec![("timestamp", integers(&[1]))]),
        (
            integer,
            vec![
                ("timestamp", integers(&[1])),
                ("value", integers(&[2])),
                ("other", integers(&[3])),
            ],
        ),
        // An `end` that is not nullable.
        (
            r#"{"label":"x","type":"intervals"}"#,
            vec![("start", integers(&[1])), ("end", integers(&[2]))],
        ),
    ];
    for (description, columns) in cases {
        let path = TemporaryFile::new("other-columns");
        let names: Vec<&str> = columns.iter().map(|(name, _)| *name).collect();
        let context = format!("{description}, {names:?}");
        write_foreign(&path, Some(description), columns);

        let error = open_error(&path.0);
        assert!(
            matches!(&error, ParquetFileError::NotAStreamFile { path: named, .. } if *named == path.0),
            "{context}: {error}"
        );
        assert!(error.source().is_none(), "{context}");
    }
}

#[test]
fn a_truncated_file_is_refused() {
    let path = TemporaryFile::new("truncated");
    let description = described("x", Some(DType::Integer));
    write(&path, &description, &[chunk("x", vec![point(1, 1_i64)])]);
    let whole = fs::read(&path).expect("the file is read");

    for length in [0, 3, 100, whole.len() - 1] {
        fs::write(&path, &whole[..length]).expect("the file is truncated");
        let error = open_error(&path.0);
        assert!(
            matches!(&error, ParquetFileError::Parquet { path: named, .. } if *named == path.0),
            "{length} bytes: {error:?}"
        );
        assert!(error.source().is_some(), "{length} bytes");
    }
}

#[test]
fn a_sink_dropped_without_finish_leaves_a_file_that_cannot_be_read() {
    let path = TemporaryFile::new("not-finished");
    let mut sink = ParquetSink::create_file(&path, &described("x", Some(DType::Integer)))
        .expect("the file is created");
    sink.write_chunk(chunk("x", vec![point(1, 1_i64)]))
        .expect("the chunk is written");
    drop(sink);

    assert!(matches!(
        open_error(&path.0),
        ParquetFileError::Parquet { .. }
    ));
}

#[test]
fn a_corrupt_row_group_fails_at_its_chunk() {
    let path = TemporaryFile::new("corrupt-row-group");
    let chunks = [
        chunk("x", vec![point(1, "one")]),
        chunk("x", vec![point(2, "two")]),
    ];
    write(&path, &described("x", Some(DType::Text)), &chunks);

    let file = File::open(&path).expect("the file opens");
    let reader = ParquetRecordBatchReaderBuilder::try_new(file).expect("the file is Parquet");
    let (start, length) = reader.metadata().row_group(1).column(0).byte_range();
    let mut bytes = fs::read(&path).expect("the file is read");
    bytes[start as usize..(start + length) as usize].fill(0xff);
    fs::write(&path, bytes).expect("the file is corrupted");

    let mut source = ParquetSource::open_file(&path).expect("the metadata is whole");
    assert_eq!(
        source.next_chunk().expect("the first chunk is whole"),
        Some(chunks[0].clone())
    );
    // Asked again, the source fails again rather than skip the chunk.
    for _ in 0..2 {
        let error = source
            .next_chunk()
            .expect_err("the second chunk is corrupt");
        assert!(
            matches!(&error, ParquetFileError::Parquet { path: named, .. } if *named == path.0),
            "{error:?}"
        );
        assert_names(&error, &path.0);
        assert!(error.source().is_some());
    }
}
