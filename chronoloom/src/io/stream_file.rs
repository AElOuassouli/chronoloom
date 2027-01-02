//! The format of a stream file: the columns of each type of sequence, the
//! description in the file's metadata, and events to and from record batches.
//! It is documented for users on [`ParquetSink`](crate::io::ParquetSink).

use std::path::Path;
use std::sync::Arc;

use arrow_array::cast::AsArray;
use arrow_array::types::{Float64Type, Int64Type};
use arrow_array::{
    Array, ArrayRef, BooleanArray, Float64Array, Int64Array, RecordBatch, StringArray,
};
use arrow_schema::{DataType, Field, Schema};
use parquet::file::metadata::KeyValue;

use crate::io::parquet_error::Cause;
use crate::io::ParquetFileError;
use crate::primitives::{DType, Event, TimePointEvent, Value};
use crate::sequences::{SequenceDescription, SequenceError};

/// The key of the file's metadata that holds the stream's description.
const DESCRIPTION_KEY: &str = "chronoloom.description";

/// The events one record batch holds at most, when writing and when reading.
/// A row group is written and read as several batches: a batch of text holds
/// at most 2 GiB, which a whole row group may exceed.
pub(super) const EVENTS_PER_BATCH: usize = 1024;

/// The extension of a stream file in a folder.
pub(super) const EXTENSION: &str = "parquet";

/// The name of the file, in a folder, of the stream labelled `label`: every
/// byte but the ASCII letters, the digits, `_` and `-` is written `%XX`, and
/// an empty label is `%`. Two labels never have the same name, but two names
/// may differ by the case of their letters alone.
pub(super) fn file_name(label: &str) -> String {
    let stem: String = if label.is_empty() {
        "%".to_owned()
    } else {
        label
            .bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' => {
                    char::from(byte).to_string()
                }
                _ => format!("%{byte:02X}"),
            })
            .collect()
    };
    format!("{stem}.{EXTENSION}")
}

/// The columns of a stream of points of `dtype`, or of intervals when it is
/// `None`.
pub(super) fn schema(dtype: Option<DType>) -> Schema {
    let points_of = |values| {
        vec![
            Field::new("timestamp", DataType::Int64, false),
            Field::new("value", values, false),
        ]
    };
    Schema::new(match dtype {
        Some(DType::Bool) => points_of(DataType::Boolean),
        Some(DType::Integer) => points_of(DataType::Int64),
        Some(DType::Float) => points_of(DataType::Float64),
        Some(DType::Text) => points_of(DataType::Utf8),
        None => vec![
            Field::new("start", DataType::Int64, false),
            Field::new("end", DataType::Int64, true),
        ],
    })
}

/// The entry of a file's metadata that holds `description`.
pub(super) fn description_metadata(description: &SequenceDescription) -> KeyValue {
    let document = serde_json::to_string(description)
        .expect("a description is text, names and integers, which JSON always holds");
    KeyValue::new(DESCRIPTION_KEY.to_owned(), document)
}

/// The description held by the file at `path`, whose columns and metadata are
/// `found`, with the columns checked against its type.
pub(super) fn read_description(
    path: &Path,
    found: &Schema,
) -> Result<SequenceDescription, ParquetFileError> {
    let refused = |reason: String, cause| ParquetFileError::NotAStreamFile {
        path: path.to_owned(),
        reason,
        cause,
    };
    let document = found
        .metadata()
        .get(DESCRIPTION_KEY)
        .ok_or_else(|| refused(format!("its metadata has no key `{DESCRIPTION_KEY}`"), None))?;
    let description: SequenceDescription = serde_json::from_str(document).map_err(|error| {
        refused(
            format!("its `{DESCRIPTION_KEY}` does not parse"),
            Some(Cause::new(error)),
        )
    })?;
    let (expected, found) = (columns(&schema(description.dtype())), columns(found));
    if expected != found {
        return Err(refused(
            format!("its type has the columns ({expected}), and the file ({found})"),
            None,
        ));
    }
    Ok(description)
}

/// The name, the type and the nullability of each column of `schema`, as
/// text: what makes two files hold the same type of stream.
fn columns(schema: &Schema) -> String {
    let columns: Vec<String> = schema
        .fields()
        .iter()
        .map(|field| {
            let nullable = if field.is_nullable() { " nullable" } else { "" };
            format!("{:?}: {}{nullable}", field.name(), field.data_type())
        })
        .collect();
    columns.join(", ")
}

/// `events` in record batches of a stream of `dtype`, in order; the error
/// names how an event does not fit the stream.
pub(super) fn to_batches(
    dtype: Option<DType>,
    events: &[Event],
) -> Result<Vec<RecordBatch>, SequenceError> {
    let schema = Arc::new(schema(dtype));
    events
        .chunks(EVENTS_PER_BATCH)
        .map(|events| {
            let columns = match dtype {
                Some(dtype) => point_columns(dtype, events)?,
                None => interval_columns(events)?,
            };
            Ok(RecordBatch::try_new(Arc::clone(&schema), columns)
                .expect("the columns are of the schema's types and of one length"))
        })
        .collect()
}

fn point_columns(dtype: DType, events: &[Event]) -> Result<Vec<ArrayRef>, SequenceError> {
    let points: Vec<&TimePointEvent<Value>> = events
        .iter()
        .map(|event| match event {
            Event::Point(point) => Ok(point),
            Event::Interval { .. } => Err(SequenceError::ShapeMismatch),
        })
        .collect::<Result<_, _>>()?;
    let timestamps: Int64Array = points
        .iter()
        .map(|point| point.timestamp())
        .collect::<Vec<_>>()
        .into();
    let values = match dtype {
        DType::Bool => value_column::<_, BooleanArray>(dtype, &points, |value| match value {
            Value::Bool(value) => Some(*value),
            _ => None,
        }),
        DType::Integer => value_column::<_, Int64Array>(dtype, &points, |value| match value {
            Value::Integer(value) => Some(*value),
            _ => None,
        }),
        DType::Float => value_column::<_, Float64Array>(dtype, &points, |value| match value {
            Value::Float(value) => Some(*value),
            _ => None,
        }),
        DType::Text => value_column::<_, StringArray>(dtype, &points, |value| match value {
            Value::Text(value) => Some(value.as_str()),
            _ => None,
        }),
    }?;
    Ok(vec![Arc::new(timestamps), values])
}

/// The values of `points` as one column, each read by `typed`, which gives
/// `None` for a value that is not of `dtype`.
fn value_column<'a, T, A: Array + From<Vec<T>> + 'static>(
    dtype: DType,
    points: &[&'a TimePointEvent<Value>],
    typed: impl Fn(&'a Value) -> Option<T>,
) -> Result<ArrayRef, SequenceError> {
    let values: Vec<T> = points
        .iter()
        .map(|point| {
            typed(point.value()).ok_or_else(|| SequenceError::DTypeMismatch {
                expected: dtype,
                found: point.value().dtype(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Arc::new(A::from(values)))
}

fn interval_columns(events: &[Event]) -> Result<Vec<ArrayRef>, SequenceError> {
    let (starts, ends): (Vec<i64>, Vec<Option<i64>>) = events
        .iter()
        .map(|event| match event {
            Event::Interval { start, end } => Ok((*start, *end)),
            Event::Point(_) => Err(SequenceError::ShapeMismatch),
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .unzip();
    Ok(vec![
        Arc::new(Int64Array::from(starts)),
        Arc::new(Int64Array::from(ends)),
    ])
}

/// The events of `batch`, of a stream of `dtype`, in order.
///
/// # Panics
///
/// Panics if the columns of `batch` are not those of `dtype`:
/// [`read_description`] checks them when a file is opened.
pub(super) fn to_events(dtype: Option<DType>, batch: &RecordBatch) -> Vec<Event> {
    let instants = batch.column(0).as_primitive::<Int64Type>().values();
    let second = batch.column(1);
    match dtype {
        Some(DType::Bool) => {
            let values = second.as_boolean();
            points(instants, |row| Value::Bool(values.value(row)))
        }
        Some(DType::Integer) => {
            let values = second.as_primitive::<Int64Type>();
            points(instants, |row| Value::Integer(values.value(row)))
        }
        Some(DType::Float) => {
            let values = second.as_primitive::<Float64Type>();
            points(instants, |row| Value::Float(values.value(row)))
        }
        Some(DType::Text) => {
            let values = second.as_string::<i32>();
            points(instants, |row| Value::Text(values.value(row).to_owned()))
        }
        None => instants
            .iter()
            .zip(second.as_primitive::<Int64Type>())
            .map(|(&start, end)| Event::Interval { start, end })
            .collect(),
    }
}

/// A point at each of `timestamps`, its value the one `value` gives for its
/// row.
fn points(timestamps: &[i64], value: impl Fn(usize) -> Value) -> Vec<Event> {
    timestamps
        .iter()
        .enumerate()
        .map(|(row, &timestamp)| Event::Point(TimePointEvent::new(timestamp, value(row))))
        .collect()
}
