//! Parquet stream files: every type of sequence written to a file and read
//! back, chunk for chunk and floats bit for bit, the format on disk, folders
//! of stream files, and what the sink and the source refuse. And sequences and
//! systems saved and loaded in one call, equal, with what loading refuses.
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
use chronoloom::io::{
    self, Chunk, ImportError, MemorySink, ParquetFileError, ParquetSink, ParquetSource, Sink,
    Source,
};
use chronoloom::{
    DType, DatasetMode, Event, ObservationTime, RecordError, Sequence, SequenceDescription,
    SequenceError, StreamSystem, SystemDescription, TimePointEvent, Unit, Value,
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

/// A path in the temporary folder, whose folder is removed when it is dropped.
struct TemporaryFolder(PathBuf);

impl TemporaryFolder {
    /// A path named after `test`, with nothing there yet.
    fn new(test: &str) -> Self {
        let name = format!("chronoloom-parquet-{test}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The names in the folder, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("the folder is listed")
            .map(|entry| entry.expect("the entry is read").file_name())
            .map(|name| name.into_string().expect("the name is text"))
            .collect();
        names.sort();
        names
    }
}

impl AsRef<Path> for TemporaryFolder {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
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
fn write(path: impl AsRef<Path>, description: &SequenceDescription, chunks: &[Chunk]) {
    let mut sink = ParquetSink::create_file(path, description).expect("the file is created");
    for chunk in chunks {
        sink.write_chunk(chunk.clone())
            .expect("the chunk is written");
    }
    sink.finish().expect("the file is finished");
}

/// A finished folder at `path` holding `chunks`.
fn write_folder(path: &TemporaryFolder, descriptions: &[SequenceDescription], chunks: &[Chunk]) {
    let mut sink = ParquetSink::create_folder(path, descriptions).expect("the folder is created");
    for chunk in chunks {
        sink.write_chunk(chunk.clone())
            .expect("the chunk is written");
    }
    sink.finish().expect("the files are finished");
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
    assert_same_sequence(&back, sequence, context);
}

/// Asserts that `back` is equal to `sequence`, floats by their bits, so that a
/// NaN is the same as itself.
fn assert_same_sequence(back: &Sequence, sequence: &Sequence, context: &str) {
    assert_eq!(back.description(), sequence.description(), "{context}");
    assert!(
        same_events(&back.events(), &sequence.events()),
        "{context}: {back:?} is not {sequence:?}"
    );
    let holds_nan = sequence != &sequence.clone();
    assert!(holds_nan || back == sequence, "{context}");
}

/// A Parquet file written without `chronoloom`, with `metadata` and one
/// non-null column of each of `columns`.
fn write_foreign(path: impl AsRef<Path>, metadata: Option<&str>, columns: Vec<(&str, ArrayRef)>) {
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

// Folders

/// The chunks `system` exports to memory.
fn exported(system: &StreamSystem) -> Vec<Chunk> {
    let mut sink = MemorySink::new();
    match io::export_system(system, &mut sink) {
        Ok(()) => sink.into_chunks(),
        Err(never) => match never {},
    }
}

/// The error of opening the folder at `path`, which names `named`.
fn open_folder_error(path: &TemporaryFolder, named: &Path) -> ParquetFileError {
    let error = ParquetSource::open_folder(path).expect_err("the folder is refused");
    assert_names(&error, named);
    error
}

#[test]
fn a_system_round_trips_through_a_folder() {
    // Equality holds without a NaN; with one, the events say the same.
    for reading in [21.5, f64::NAN] {
        let streams = [
            (
                described("temperature", Some(DType::Float)),
                vec![point(1, reading), point(4, f64::INFINITY)],
            ),
            (
                described("door/open", None),
                vec![interval(0, Some(2)), interval(5, None)],
            ),
            (
                SequenceDescription::new(
                    "motion",
                    Some(DType::Text),
                    Some(Unit::Milliseconds),
                    None,
                ),
                vec![point(3, "idle")],
            ),
            (described("empty", Some(DType::Bool)), Vec::new()),
        ];
        let mut system = StreamSystem::batch();
        for (description, events) in streams {
            let mut sequence = Sequence::from_description(&description);
            sequence.record_batch(events).expect("the events fit");
            system
                .insert_stream(sequence)
                .expect("the labels are distinct");
        }
        system
            .set_observation_time(ObservationTime::new(-10, 20).expect("the span is not empty"))
            .expect("the span covers the system");
        let description = system.description();

        let folder = TemporaryFolder::new("system");
        let mut sink = ParquetSink::create_folder(&folder, description.streams())
            .expect("the folder is created");
        io::export_system(&system, &mut sink).expect("the system is exported");
        sink.finish().expect("the files are finished");

        assert_eq!(
            folder.names(),
            [
                "door%2Fopen.parquet",
                "empty.parquet",
                "motion.parquet",
                "temperature.parquet"
            ]
        );
        let empty = File::open(folder.join("empty.parquet")).expect("the file opens");
        let empty = ParquetRecordBatchReaderBuilder::try_new(empty).expect("the file is Parquet");
        assert_eq!(empty.metadata().num_row_groups(), 0);

        let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
        assert_eq!(source.descriptions(), description.streams());
        assert_same_chunks(&read(&mut source), &exported(&system), "the chunks");

        let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
        let back = io::import_system(&description, &mut source).expect("the system is imported");
        assert_eq!(back.description(), description);
        assert_same_chunks(&exported(&back), &exported(&system), "the system");
        assert!(reading.is_nan() || back == system);
    }
}

#[test]
fn a_folder_gives_its_streams_in_label_order_and_their_chunks_in_file_order() {
    let folder = TemporaryFolder::new("label-order");
    let integers = Some(DType::Integer);
    // Labels sort by their bytes, so `B` comes before `a/`, and the empty label
    // first; the sink takes them in another order.
    let descriptions = ["c", "a0", "B", "a/", ""].map(|label| described(label, integers));
    let both = Chunk::from([
        ("B".to_owned(), vec![point(2, 2_i64)]),
        ("c".to_owned(), vec![point(3, 3_i64)]),
        ("a0".to_owned(), Vec::new()),
    ]);
    let chunks = [
        chunk("c", vec![point(9, 1_i64)]),
        both,
        chunk("a/", vec![point(4, 4_i64)]),
        chunk("c", vec![point(1, 5_i64)]),
    ];
    write_folder(&folder, &descriptions, &chunks);

    let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
    assert_eq!(
        source.descriptions(),
        ["", "B", "a/", "a0", "c"].map(|label| described(label, integers))
    );
    assert_eq!(
        read(&mut source),
        [
            chunk("B", vec![point(2, 2_i64)]),
            chunk("a/", vec![point(4, 4_i64)]),
            chunk("c", vec![point(9, 1_i64)]),
            chunk("c", vec![point(3, 3_i64)]),
            chunk("c", vec![point(1, 5_i64)]),
        ]
    );
    assert!(matches!(source.next_chunk(), Ok(None)));
}

#[test]
fn a_file_is_named_after_its_label_and_read_back_under_it() {
    let cases = [
        ("motion_2-B", "motion_2-B.parquet"),
        ("door/open", "door%2Fopen.parquet"),
        ("50%", "50%25.parquet"),
        ("%2F", "%252F.parquet"),
        ("é", "%C3%A9.parquet"),
        ("a b.c\n", "a%20b%2Ec%0A.parquet"),
        ("..", "%2E%2E.parquet"),
        ("%", "%25.parquet"),
        ("", "%.parquet"),
    ];
    for (label, name) in cases {
        let folder = TemporaryFolder::new("file-name");
        let chunks = [chunk(label, vec![interval(1, Some(2))])];
        write_folder(&folder, &[described(label, None)], &chunks);
        assert_eq!(folder.names(), [name], "{label:?}");

        let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
        assert_eq!(source.descriptions(), [described(label, None)]);
        assert_eq!(read(&mut source), chunks);
    }
}

#[test]
fn a_folder_of_no_stream_gives_nothing() {
    let folder = TemporaryFolder::new("no-stream");
    write_folder(&folder, &[], &[]);
    let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
    assert_eq!(source.descriptions(), []);
    assert_eq!(read(&mut source), []);
}

#[test]
fn an_empty_folder_is_written_to() {
    let folder = TemporaryFolder::new("empty-folder");
    fs::create_dir(&folder).expect("the folder is created");
    write_folder(&folder, &[described("x", None)], &[]);
    assert_eq!(folder.names(), ["x.parquet"]);
}

#[test]
fn files_that_are_not_parquet_and_subfolders_are_ignored() {
    let folder = TemporaryFolder::new("other-files");
    write_folder(&folder, &[described("x", None)], &[]);
    for name in ["description.json", "notes.txt", "parquet"] {
        fs::write(folder.join(name), "not a stream").expect("the file is written");
    }
    // A folder is not a file, whatever its name and what it holds.
    let inner = folder.join("inner.parquet");
    fs::create_dir(&inner).expect("the folder is created");
    write(inner.join("y.parquet"), &described("y", None), &[]);

    let source = ParquetSource::open_folder(&folder).expect("the folder opens");
    assert_eq!(source.descriptions(), [described("x", None)]);
}

#[test]
fn a_folder_that_is_not_empty_is_left_unchanged() {
    let folder = TemporaryFolder::new("not-empty");
    fs::create_dir(&folder).expect("the folder is created");
    let kept = folder.join("notes.txt");
    fs::write(&kept, "kept").expect("the file is written");

    // The folder itself, and a file where the folder would be.
    for path in [&folder.0, &kept] {
        let error =
            ParquetSink::create_folder(path, &[described("x", None)]).expect_err("it exists");
        assert!(
            matches!(&error, ParquetFileError::AlreadyExists { path: named } if named == path),
            "{error:?}"
        );
        assert_names(&error, path);
    }
    assert_eq!(folder.names(), ["notes.txt"]);
    assert_eq!(fs::read(&kept).expect("the file is read"), b"kept");
}

#[test]
fn a_folder_in_a_missing_folder_is_an_io_error() {
    let missing = TemporaryFolder::new("missing-parent");
    let path = missing.join("inner");
    let error = ParquetSink::create_folder(&path, &[]).expect_err("no folder above");
    assert!(matches!(&error, ParquetFileError::Io { path: named, .. } if *named == path));

    let error = open_folder_error(&missing, &missing.0);
    assert!(matches!(&error, ParquetFileError::Io { path: named, .. } if *named == missing.0));
}

#[test]
fn two_descriptions_of_one_label_are_refused_before_writing() {
    let folder = TemporaryFolder::new("duplicate-description");
    let descriptions = [
        described("x", None),
        described("y", None),
        described("x", Some(DType::Bool)),
    ];
    let error = ParquetSink::create_folder(&folder, &descriptions).expect_err("`x` is there twice");
    let file = folder.join("x.parquet");
    assert!(
        matches!(&error, ParquetFileError::DuplicateLabel { path, label, first: None } if *path == file && label == "x"),
        "{error:?}"
    );
    assert_names(&error, &file);
    assert!(!folder.0.exists());
}

#[test]
fn two_labels_sharing_a_file_name_are_refused_before_writing() {
    let folder = TemporaryFolder::new("file-name-taken");
    let descriptions = [described("motion", None), described("Motion", None)];
    let error = ParquetSink::create_folder(&folder, &descriptions).expect_err("one file for two");
    let file = folder.join("Motion.parquet");
    assert!(
        matches!(
            &error,
            ParquetFileError::FileNameTaken { path, label, taken_by }
                if *path == file && label == "Motion" && taken_by == "motion"
        ),
        "{error:?}"
    );
    assert_names(&error, &file);
    assert!(!folder.0.exists());

    // Only ASCII letters share a name: these are `%C3%A9` and `%C3%89`.
    write_folder(&folder, &[described("é", None), described("É", None)], &[]);
    assert_eq!(folder.names(), ["%C3%89.parquet", "%C3%A9.parquet"]);
}

#[test]
fn a_chunk_refused_writes_to_no_file_of_the_folder() {
    let folder = TemporaryFolder::new("refused-chunk");
    let descriptions = [described("a", None), described("b", None)];
    let mut sink = ParquetSink::create_folder(&folder, &descriptions).expect("it is created");

    let mut unknown = chunk("a", vec![interval(1, Some(2))]);
    unknown.insert("c".to_owned(), vec![interval(1, Some(2))]);
    let error = sink.write_chunk(unknown).expect_err("`c` is not declared");
    assert!(
        matches!(&error, ParquetFileError::UnknownLabel { path, label } if *path == folder.0 && label == "c"),
        "{error:?}"
    );

    let mut unfit = chunk("a", vec![interval(1, Some(2))]);
    unfit.insert("b".to_owned(), vec![point(1, true)]);
    let error = sink.write_chunk(unfit).expect_err("`b` holds intervals");
    let file = folder.join("b.parquet");
    assert!(
        matches!(&error, ParquetFileError::EventsDoNotFit { path, label, .. } if *path == file && label == "b"),
        "{error:?}"
    );

    sink.finish().expect("the files are finished");
    let mut source = ParquetSource::open_folder(&folder).expect("the folder opens");
    assert_eq!(read(&mut source), []);
}

#[test]
fn a_foreign_parquet_file_in_a_folder_is_refused() {
    let folder = TemporaryFolder::new("foreign-file");
    write_folder(&folder, &[described("x", None)], &[]);
    let foreign = folder.join("foreign.parquet");
    write_foreign(&foreign, None, vec![("timestamp", integers(&[1]))]);

    let error = open_folder_error(&folder, &foreign);
    assert!(
        matches!(&error, ParquetFileError::NotAStreamFile { path, .. } if *path == foreign),
        "{error:?}"
    );
}

#[test]
fn two_files_of_one_label_are_refused() {
    let folder = TemporaryFolder::new("duplicate-file");
    write_folder(&folder, &[described("x", None), described("y", None)], &[]);
    let (copy, original) = (folder.join("copy.parquet"), folder.join("x.parquet"));
    fs::copy(&original, &copy).expect("the file is copied");

    let error = open_folder_error(&folder, &original);
    assert_names(&error, &copy);
    assert!(
        matches!(
            &error,
            ParquetFileError::DuplicateLabel { path, label, first: Some(first) }
                if *path == original && label == "x" && *first == copy
        ),
        "{error:?}"
    );
}

#[test]
fn a_truncated_file_in_a_folder_is_named() {
    let folder = TemporaryFolder::new("truncated-in-folder");
    write_folder(&folder, &[described("x", None), described("y", None)], &[]);
    let truncated = folder.join("y.parquet");
    let whole = fs::read(&truncated).expect("the file is read");
    fs::write(&truncated, &whole[..100]).expect("the file is truncated");

    let error = open_folder_error(&folder, &truncated);
    assert!(
        matches!(&error, ParquetFileError::Parquet { path, .. } if *path == truncated),
        "{error:?}"
    );
}

// Saving and loading in one call

/// The sequence `description` describes, holding `events`.
fn holding(description: &SequenceDescription, events: Vec<Event>) -> Sequence {
    let mut sequence = Sequence::from_description(description);
    sequence.record_batch(events).expect("the events fit");
    sequence
}

fn observed(start: i64, end: i64) -> ObservationTime {
    ObservationTime::new(start, end).expect("the span is not empty")
}

/// A sequence of each type and an empty one, out of label order, some with a
/// unit or an observation time wider than their data, no two alike; `reading`
/// is among the floats.
fn sequences(reading: f64) -> Vec<Sequence> {
    let describe = SequenceDescription::new;
    vec![
        holding(
            &describe(
                "temperature",
                Some(DType::Float),
                None,
                Some(observed(-10, 20)),
            ),
            vec![point(1, reading), point(4, f64::INFINITY)],
        ),
        holding(
            &describe("door/open", None, None, Some(observed(-5, 40))),
            vec![interval(0, Some(2)), interval(5, None)],
        ),
        holding(
            &describe("motion", Some(DType::Text), Some(Unit::Milliseconds), None),
            vec![point(3, "idle"), point(3, "")],
        ),
        holding(
            &described("lamp", Some(DType::Bool)),
            vec![point(7, true), point(8, false)],
        ),
        holding(
            &described("count", Some(DType::Integer)),
            vec![point(2, i64::MIN)],
        ),
        Sequence::from_description(&described("empty", Some(DType::Float))),
        Sequence::from_description(&describe(
            "silent",
            None,
            Some(Unit::Seconds),
            Some(observed(0, 3)),
        )),
    ]
}

/// A system of [`sequences`], observed over more than they are.
fn system(reading: f64) -> StreamSystem {
    let mut system = StreamSystem::batch();
    for sequence in sequences(reading) {
        system
            .insert_stream(sequence)
            .expect("the labels are distinct");
    }
    system
        .set_observation_time(observed(-100, 100))
        .expect("the span covers the system");
    system
}

/// Asserts that `back` is equal to `system`, floats by their bits.
fn assert_same_system(back: &StreamSystem, system: &StreamSystem, context: &str) {
    assert_eq!(back.description(), system.description(), "{context}");
    for label in system.labels() {
        let (back, stream) = (back.get(label), system.get(label));
        let (back, stream) = back.zip(stream).expect("both hold the stream");
        assert_same_sequence(back, stream, context);
    }
    let holds_nan = system != &system.clone();
    assert!(holds_nan || back == system, "{context}");
}

/// The error of the files behind a load that failed.
fn source_error<T: std::fmt::Debug>(
    loaded: Result<T, ImportError<ParquetFileError>>,
) -> ParquetFileError {
    match loaded.expect_err("the load is refused") {
        ImportError::Source(error) => error,
        other => panic!("{other:?} is an error of the files"),
    }
}

/// Asserts that loading the system in `folder` fails, naming the stream
/// `label`.
fn assert_differs(folder: &TemporaryFolder, label: &str) {
    let error = source_error(io::load_system(folder));
    assert!(
        matches!(
            &error,
            ParquetFileError::DescriptionDiffers { path, label: named }
                if *path == folder.0 && named == label
        ),
        "{error:?} names `{label}`"
    );
    assert_names(&error, &folder.0);
}

/// Change the `description.json` of `folder` with `edit`.
fn edit_description(folder: &TemporaryFolder, edit: impl FnOnce(&mut serde_json::Value)) {
    let path = folder.join("description.json");
    let document = fs::read(&path).expect("the description is read");
    let mut document = serde_json::from_slice(&document).expect("the description is JSON");
    edit(&mut document);
    fs::write(&path, document.to_string()).expect("the description is written");
}

fn labels(sequences: &[Sequence]) -> Vec<&str> {
    sequences.iter().map(Sequence::label).collect()
}

#[test]
fn a_sequence_of_every_type_saves_and_loads_equal() {
    for reading in [21.5, f64::from_bits(0x7ff8_0000_dead_beef)] {
        for sequence in sequences(reading) {
            let path = TemporaryFile::new("save-sequence");
            io::save_sequence(&sequence, &path).expect("the sequence is saved");
            let back = io::load_sequence(&path).expect("the sequence is loaded");
            assert_same_sequence(&back, &sequence, sequence.label());
        }
    }
}

#[test]
fn sequences_save_in_any_order_and_load_equal_in_label_order() {
    for reading in [21.5, f64::from_bits(0x7ff8_0000_dead_beef)] {
        let folder = TemporaryFolder::new("save-sequences");
        let mut saved = sequences(reading);
        io::save_sequences(&saved, &folder).expect("the sequences are saved");
        assert!(!folder.join("description.json").exists());

        // Each keeps its own observation time, or has none, as it was saved.
        let back = io::load_sequences(&folder).expect("the sequences are loaded");
        saved.sort_by(|left, right| left.label().cmp(right.label()));
        assert_eq!(labels(&back), labels(&saved));
        for (back, saved) in back.iter().zip(&saved) {
            assert_same_sequence(back, saved, saved.label());
        }
    }
}

#[test]
fn a_stream_written_in_several_chunks_loads_whole() {
    let folder = TemporaryFolder::new("load-several-chunks");
    write_folder(
        &folder,
        &[described("a", None), described("b", Some(DType::Integer))],
        &[
            chunk("b", vec![point(5, 1)]),
            chunk("a", vec![interval(0, None)]),
            chunk("b", vec![point(2, 2)]),
            chunk("a", vec![interval(0, Some(4))]),
        ],
    );
    let back = io::load_sequences(&folder).expect("the sequences are loaded");
    assert_eq!(labels(&back), ["a", "b"]);
    assert_eq!(back[0].events(), [interval(0, Some(4))]);
    assert_eq!(back[1].events(), [point(2, 2), point(5, 1)]);
}

#[test]
fn no_sequence_saves_as_an_empty_folder() {
    let folder = TemporaryFolder::new("save-no-sequence");
    io::save_sequences([], &folder).expect("nothing is saved");
    assert!(folder.names().is_empty());
    let back = io::load_sequences(&folder).expect("the folder is loaded");
    assert_eq!(back, []);
}

#[test]
fn a_system_saves_and_loads_equal_and_as_a_set_of_sequences() {
    for reading in [21.5, f64::from_bits(0x7ff8_0000_dead_beef)] {
        let folder = TemporaryFolder::new("save-system");
        let mut saved = system(reading);
        saved.set_mode(DatasetMode::Live);
        io::save_system(&saved, &folder).expect("the system is saved");
        assert_eq!(
            folder.names(),
            [
                "count.parquet",
                "description.json",
                "door%2Fopen.parquet",
                "empty.parquet",
                "lamp.parquet",
                "motion.parquet",
                "silent.parquet",
                "temperature.parquet"
            ]
        );
        let document = fs::read(folder.join("description.json")).expect("the file is read");
        let description: SystemDescription =
            serde_json::from_slice(&document).expect("the description parses");
        assert_eq!(description, saved.description());

        let back = io::load_system(&folder).expect("the system is loaded");
        assert_same_system(&back, &saved, "the system");

        let streams = io::load_sequences(&folder).expect("the sequences are loaded");
        assert!(saved.labels().eq(labels(&streams)));
        for stream in &streams {
            let held = saved.get(stream.label()).expect("the system holds it");
            assert_same_sequence(stream, held, stream.label());
        }
    }
}

#[test]
fn a_drawn_system_saves_and_loads_equal() {
    for_each_seed(property_cases(), |random, seed| {
        let mut system = StreamSystem::batch();
        for label in ["temperature (°C)", "door/open", "", "log"] {
            if random.chance(2, 3) {
                system
                    .insert_stream(events::sequence(random, label))
                    .expect("the labels are distinct");
            }
        }
        let folder = TemporaryFolder::new("save-drawn-system");
        io::save_system(&system, &folder).expect("the system is saved");
        let back = io::load_system(&folder).expect("the system is loaded");
        assert_same_system(&back, &system, &format!("seed {seed}"));
    });
}

#[test]
fn a_system_with_no_stream_saves_as_its_description_alone() {
    let mut observing = StreamSystem::live();
    observing
        .set_observation_time(observed(0, 10))
        .expect("nothing was observed yet");
    for system in [StreamSystem::batch(), observing] {
        let folder = TemporaryFolder::new("save-empty-system");
        io::save_system(&system, &folder).expect("the system is saved");
        assert_eq!(folder.names(), ["description.json"]);
        let back = io::load_system(&folder).expect("the system is loaded");
        assert_eq!(back, system);
    }
}

#[test]
fn saving_never_overwrites() {
    let folder = TemporaryFolder::new("save-twice");
    io::save_system(&system(21.5), &folder).expect("the system is saved");
    let contents = || -> Vec<(String, Vec<u8>)> {
        folder
            .names()
            .into_iter()
            .map(|name| {
                let bytes = fs::read(folder.join(&name)).expect("the file is read");
                (name, bytes)
            })
            .collect()
    };
    let before = contents();

    let other = holding(&described("other", None), vec![interval(0, Some(1))]);
    let file = folder.join("lamp.parquet");
    for (saved, path) in [
        (io::save_system(&StreamSystem::batch(), &folder), &folder.0),
        (io::save_sequences([&other], &folder), &folder.0),
        (io::save_sequence(&other, &file), &file),
    ] {
        let error = saved.expect_err("there is something there");
        assert!(
            matches!(&error, ParquetFileError::AlreadyExists { path: named } if named == path),
            "{error:?}"
        );
    }
    assert!(contents() == before, "the folder is unchanged");
}

#[test]
fn two_sequences_of_one_label_are_refused_before_writing() {
    let folder = TemporaryFolder::new("save-duplicate");
    let sequence = Sequence::from_description(&described("x", None));
    let error = io::save_sequences([&sequence, &sequence], &folder).expect_err("`x` is twice");
    assert!(
        matches!(&error, ParquetFileError::DuplicateLabel { label, .. } if label == "x"),
        "{error:?}"
    );
    assert!(!folder.0.exists());
}

#[test]
fn loading_what_is_not_there_is_an_error_naming_it() {
    let missing = TemporaryFolder::new("load-missing");
    for error in [
        source_error(io::load_sequence(&missing)),
        source_error(io::load_sequences(&missing)),
    ] {
        assert!(
            matches!(&error, ParquetFileError::Io { path, .. } if *path == missing.0),
            "{error:?}"
        );
    }
}

#[test]
fn a_missing_or_broken_description_is_refused() {
    let folder = TemporaryFolder::new("broken-description");
    io::save_system(&system(21.5), &folder).expect("the system is saved");
    let path = folder.join("description.json");
    let refused = || {
        let error = source_error(io::load_system(&folder));
        assert!(
            matches!(&error, ParquetFileError::Description { path: named, .. } if *named == path),
            "{error:?}"
        );
        assert_names(&error, &path);
        assert!(error.source().is_some(), "{error:?} has a source");
    };

    let twice =
        br#"{"mode":"batch","streams":[{"type":"bool","label":"x"},{"type":"bool","label":"x"}]}"#;
    for broken in [&b""[..], b"{", b"[]", b"\xff", twice] {
        fs::write(&path, broken).expect("the description is written");
        refused();
    }
    fs::remove_file(&path).expect("the description is removed");
    refused();

    let back = io::load_sequences(&folder).expect("the sequences are loaded");
    assert_eq!(back.len(), sequences(21.5).len());
}

#[test]
fn a_system_whose_stream_has_no_file_is_refused() {
    let folder = TemporaryFolder::new("deleted-stream");
    let saved = system(21.5);
    io::save_system(&saved, &folder).expect("the system is saved");
    fs::remove_file(folder.join("motion.parquet")).expect("the file is removed");
    assert_differs(&folder, "motion");

    let back = io::load_sequences(&folder).expect("the sequences are loaded");
    assert!(saved
        .labels()
        .filter(|label| *label != "motion")
        .eq(labels(&back)));
}

#[test]
fn a_file_that_is_not_a_stream_of_the_system_is_refused() {
    let folder = TemporaryFolder::new("added-stream");
    let saved = system(21.5);
    io::save_system(&saved, &folder).expect("the system is saved");
    let added = holding(&described("window", None), vec![interval(0, Some(1))]);
    io::save_sequence(&added, folder.join("window.parquet")).expect("the file is added");
    assert_differs(&folder, "window");

    let back = io::load_sequences(&folder).expect("the sequences are loaded");
    assert!(saved.labels().chain(["window"]).eq(labels(&back)));
    assert_eq!(back.last(), Some(&added));
}

#[test]
fn the_first_label_that_differs_is_named() {
    let folder = TemporaryFolder::new("first-difference");
    io::save_system(&system(21.5), &folder).expect("the system is saved");
    // A file without a stream comes after a stream without a file, then before.
    fs::remove_file(folder.join("lamp.parquet")).expect("the file is removed");
    write(
        folder.join("window.parquet"),
        &described("window", None),
        &[],
    );
    assert_differs(&folder, "lamp");
    write(folder.join("alarm.parquet"), &described("alarm", None), &[]);
    assert_differs(&folder, "alarm");
}

#[test]
fn a_description_edited_away_from_the_files_is_refused() {
    type Edit = fn(&mut serde_json::Value);

    let saved = system(21.5);
    // The streams are in label order: "motion" is at 4, "count" is the first.
    let edits: [(&str, Edit); 4] = [
        ("motion", |document| {
            document["streams"][4]["unit"] = "seconds".into();
        }),
        ("motion", |document| {
            document["streams"][4]["type"] = "integer".into();
        }),
        ("motion", |document| {
            document["streams"][4]["label"] = "movement".into();
        }),
        // Every stream is observed over the system's observation time.
        ("count", |document| {
            document["observation_time"] = vec![-100, 101].into();
        }),
    ];
    for (label, edit) in edits {
        let folder = TemporaryFolder::new("edited-description");
        io::save_system(&saved, &folder).expect("the system is saved");
        edit_description(&folder, edit);
        assert_differs(&folder, label);
    }
}

#[test]
fn the_order_of_the_streams_in_a_description_does_not_matter() {
    let folder = TemporaryFolder::new("reordered-description");
    let saved = system(21.5);
    io::save_system(&saved, &folder).expect("the system is saved");
    edit_description(&folder, |document| {
        document["streams"]
            .as_array_mut()
            .expect("the streams are a list")
            .reverse();
    });
    let back = io::load_system(&folder).expect("the system is loaded");
    assert_eq!(back, saved);
}

#[test]
fn data_outside_the_observation_time_of_its_file_is_refused() {
    let path = TemporaryFile::new("load-not-covering");
    let description = SequenceDescription::new("x", None, None, Some(observed(0, 5)));
    write(
        &path,
        &description,
        &[chunk("x", vec![interval(3, Some(9))])],
    );
    let error = io::load_sequence(&path).expect_err("the data is outside");
    assert!(
        matches!(&error, ImportError::Record(RecordError::NotCovering { .. })),
        "{error:?}"
    );
}
