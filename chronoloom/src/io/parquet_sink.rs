//! Writing streams to Parquet files.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow_array::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

use crate::io::stream_file;
use crate::io::{Chunk, ParquetFileError, Sink};
use crate::primitives::DType;
use crate::sequences::SequenceDescription;

/// A [`Sink`] that writes a stream to a Parquet file, which a
/// [`ParquetSource`] reads back. It needs the `parquet` feature.
///
/// The sink is created with the description of its stream, takes its chunks,
/// and writes the end of the file in [`finish`](Self::finish). A Parquet file
/// is read from its end, so **a sink dropped without `finish` leaves a file
/// that cannot be read**; dropping it finishes nothing. The same holds after
/// an [`Io`](ParquetFileError::Io) or a [`Parquet`](ParquetFileError::Parquet)
/// error: what the file holds is not known, so delete it. Nothing is ever
/// overwritten: a file that exists is refused.
///
/// ```
/// use chronoloom::io::{self, ParquetSink, ParquetSource};
/// use chronoloom::{Sequence, TimePointEvent, TimePointSequence};
///
/// let temperature = Sequence::from(TimePointSequence::from_events("temperature", vec![
///     TimePointEvent::new(3, 21.5),
///     TimePointEvent::new(9, f64::INFINITY),
/// ]));
/// let path = std::env::temp_dir().join(format!("temperature-{}.parquet", std::process::id()));
///
/// let mut sink = ParquetSink::create_file(&path, &temperature.description())?;
/// io::export_sequence(&temperature, &mut sink)?;
/// sink.finish()?;
///
/// let mut source = ParquetSource::open_file(&path)?;
/// let description = source.descriptions()[0].clone();
/// assert_eq!(io::import_sequence(&description, &mut source)?, temperature);
/// # std::fs::remove_file(&path)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # The file
///
/// A file holds one stream and describes itself, so any Parquet reader can
/// open it. Its columns depend on the type of the stream, as its description
/// is tagged (see the [`configuration`](crate::configuration) module):
///
/// | type | columns |
/// |---|---|
/// | `bool` | `timestamp: Int64`, `value: Boolean` |
/// | `integer` | `timestamp: Int64`, `value: Int64` |
/// | `float` | `timestamp: Int64`, `value: Float64` |
/// | `text` | `timestamp: Int64`, `value: Utf8` |
/// | `intervals` | `start: Int64`, `end: Int64`, null while the interval is not closed |
///
/// No other column is nullable. Floats are written bit for bit, a NaN and the
/// infinities included. Timestamps are plain integers.
///
/// The key `chronoloom.description` of the file's metadata holds the stream's
/// [`SequenceDescription`] as JSON: its label, its type, its unit and its
/// observation time. It is what says which stream the file holds: the name of
/// the file says nothing.
///
/// The events of one chunk are one row group, whatever their number, so a
/// [`ParquetSource`] gives back the chunks that were written, and an interval
/// not closed is never separated from a closed one at the same start (see
/// [`Source`](crate::io::Source)). A stream never written to is a file with no
/// row group. The columns are compressed with Snappy.
///
/// [`ParquetSource`]: crate::io::ParquetSource
#[derive(Debug)]
pub struct ParquetSink {
    /// What the sink was created on.
    path: PathBuf,
    /// The file of each stream, by label.
    writers: BTreeMap<String, StreamWriter>,
}

impl ParquetSink {
    /// A sink writing the stream `description` describes to a new file at
    /// `path`.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::AlreadyExists`] when there is something at
    ///   `path`;
    /// - [`ParquetFileError::Io`] when the file cannot be created;
    /// - [`ParquetFileError::Parquet`] when its start cannot be written.
    pub fn create_file(
        path: impl AsRef<Path>,
        description: &SequenceDescription,
    ) -> Result<Self, ParquetFileError> {
        let path = path.as_ref();
        let writer = StreamWriter::create(path, description)?;
        Ok(Self {
            path: path.to_owned(),
            writers: BTreeMap::from([(description.label().to_owned(), writer)]),
        })
    }

    /// Write the end of the file, which makes it readable.
    ///
    /// # Errors
    ///
    /// [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when it
    /// cannot be written.
    pub fn finish(self) -> Result<(), ParquetFileError> {
        self.writers
            .into_values()
            .try_for_each(StreamWriter::finish)
    }
}

impl Sink for ParquetSink {
    type Error = ParquetFileError;

    /// Write the events of `chunk` as one row group; a chunk without events
    /// writes nothing.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::UnknownLabel`] when the chunk names a label the
    ///   sink was not created with, and [`ParquetFileError::EventsDoNotFit`]
    ///   when its events are not of the stream's type: nothing of the chunk
    ///   is written, and the sink can take others;
    /// - [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when the
    ///   file cannot be written.
    fn write_chunk(&mut self, chunk: Chunk) -> Result<(), ParquetFileError> {
        // The whole chunk is checked before any of it is written.
        let mut converted = Vec::with_capacity(chunk.len());
        for (label, events) in chunk {
            let Some(writer) = self.writers.get(&label) else {
                return Err(ParquetFileError::UnknownLabel {
                    path: self.path.clone(),
                    label,
                });
            };
            match stream_file::to_batches(writer.dtype, &events) {
                Ok(batches) => converted.push((label, batches)),
                Err(error) => {
                    return Err(ParquetFileError::EventsDoNotFit {
                        path: writer.path.clone(),
                        label,
                        error,
                    })
                }
            }
        }
        for (label, batches) in converted {
            self.writers
                .get_mut(&label)
                .expect("every label of the chunk was found above")
                .write_row_group(&batches)?;
        }
        Ok(())
    }
}

/// The file of one stream, being written.
#[derive(Debug)]
struct StreamWriter {
    path: PathBuf,
    /// The dtype of the stream's points, `None` for intervals.
    dtype: Option<DType>,
    writer: ArrowWriter<File>,
}

impl StreamWriter {
    fn create(path: &Path, description: &SequenceDescription) -> Result<Self, ParquetFileError> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| match error.kind() {
                ErrorKind::AlreadyExists => ParquetFileError::AlreadyExists {
                    path: path.to_owned(),
                },
                _ => ParquetFileError::io(path, error),
            })?;
        // No limit on a row group: it ends where its chunk ends.
        let properties = WriterProperties::builder()
            .set_max_row_group_row_count(None)
            .set_max_row_group_bytes(None)
            .set_compression(Compression::SNAPPY)
            .set_key_value_metadata(Some(vec![stream_file::description_metadata(description)]))
            .build();
        let schema = Arc::new(stream_file::schema(description.dtype()));
        let writer = ArrowWriter::try_new(file, schema, Some(properties))
            .map_err(|error| ParquetFileError::parquet(path, error))?;
        Ok(Self {
            path: path.to_owned(),
            dtype: description.dtype(),
            writer,
        })
    }

    /// Write `batches` as one row group, or nothing when there are none.
    fn write_row_group(&mut self, batches: &[RecordBatch]) -> Result<(), ParquetFileError> {
        batches
            .iter()
            .try_for_each(|batch| self.writer.write(batch))
            .and_then(|()| self.writer.flush())
            .map_err(|error| ParquetFileError::parquet(&self.path, error))
    }

    fn finish(self) -> Result<(), ParquetFileError> {
        match self.writer.close() {
            Ok(_) => Ok(()),
            Err(error) => Err(ParquetFileError::parquet(&self.path, error)),
        }
    }
}
