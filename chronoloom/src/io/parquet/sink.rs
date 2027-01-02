//! Writing streams to Parquet files.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::parquet::arrow::arrow_writer::{ArrowWriter, ArrowWriterOptions};
use ::parquet::basic::Compression;
use ::parquet::file::properties::WriterProperties;
use arrow_array::RecordBatch;

use crate::io::parquet::{stream_file, ParquetFileError};
use crate::io::{Chunk, Sink};
use crate::primitives::DType;
use crate::sequences::SequenceDescription;

/// A [`Sink`] that writes a stream to a Parquet file, or several to a folder
/// with a file for each, which a [`ParquetSource`] reads back. It needs the
/// `parquet` feature.
///
/// The sink is created with the description of every stream it takes, takes
/// their chunks, and writes the end of each file in [`finish`](Self::finish).
/// A Parquet file is read from its end, so **a sink dropped without `finish`
/// leaves files that cannot be read**; dropping it finishes nothing. The same
/// holds after an [`Io`](ParquetFileError::Io) or a
/// [`Parquet`](ParquetFileError::Parquet) error: what the files hold is not
/// known, so delete them. Nothing is ever overwritten: a file that exists is
/// refused, and so is a folder that is not empty.
///
/// ```
/// use chronoloom::io;
/// use chronoloom::io::parquet::{ParquetSink, ParquetSource};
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
/// the file says nothing. The metadata holds no Arrow schema (the
/// `ARROW:schema` key other writers add): the types of the columns are those of
/// Parquet alone, and pyarrow shows the description in a table's metadata and
/// keeps it when it writes the table back.
///
/// The events of one chunk are one row group, whatever their number, so a
/// [`ParquetSource`] gives back the chunks that were written, and an interval
/// not closed is never separated from a closed one at the same start (see
/// [`Source`](crate::io::Source)). A stream never written to is a file with no
/// row group. The columns are compressed with Snappy.
///
/// # The folder
///
/// [`create_folder`](Self::create_folder) writes one such file per stream,
/// directly in the folder. Every stream described gets its file when the sink
/// is created, so a stream without events is in the folder too.
///
/// A file is named after the label of its stream, followed by `.parquet`.
/// Every byte of the label other than an ASCII letter, a digit, `_` and `-` is
/// written as `%` and two uppercase hexadecimal digits, and an empty label as
/// `%` alone:
///
/// | label | file |
/// |---|---|
/// | `motion` | `motion.parquet` |
/// | `door/open` | `door%2Fopen.parquet` |
/// | `é` | `%C3%A9.parquet` |
/// | the empty label | `%.parquet` |
///
/// The name only keeps the files apart: reading takes the label from the
/// metadata. Labels such as `motion` and `Motion`, whose files would be one
/// where the file system ignores case, are refused together.
///
/// Every file stays open until `finish`, so the operating system's limit on
/// open files bounds the number of streams. The file system's limit on the
/// length of a name, often 255 bytes, bounds the label, each byte written as
/// `%XX` counting for three: a longer one is an [`Io`](ParquetFileError::Io)
/// error, which may leave the files of other streams behind.
///
/// [`ParquetSource`]: crate::io::parquet::ParquetSource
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

    /// A sink writing the streams `descriptions` describe to the folder at
    /// `path`, one file each; the folder is created if it is missing, but not
    /// the folders above it.
    ///
    /// # Errors
    ///
    /// Nothing is written on any of these:
    ///
    /// - [`ParquetFileError::DuplicateLabel`] when two descriptions have the
    ///   same label;
    /// - [`ParquetFileError::FileNameTaken`] when the files of two labels have
    ///   the same name, ignoring the case of ASCII letters;
    /// - [`ParquetFileError::AlreadyExists`] when `path` is a folder that is
    ///   not empty, or is not a folder.
    ///
    /// On these, the folder may hold some of the files:
    ///
    /// - [`ParquetFileError::Io`] when the folder or a file cannot be created;
    /// - [`ParquetFileError::Parquet`] when the start of a file cannot be
    ///   written.
    pub fn create_folder(
        path: impl AsRef<Path>,
        descriptions: &[SequenceDescription],
    ) -> Result<Self, ParquetFileError> {
        let folder = path.as_ref();
        let files = stream_paths(folder, descriptions)?;
        create_empty_folder(folder)?;
        let writers = files
            .into_iter()
            .map(|(path, description)| {
                let writer = StreamWriter::create(&path, description)?;
                Ok((description.label().to_owned(), writer))
            })
            .collect::<Result<_, ParquetFileError>>()?;
        Ok(Self {
            path: folder.to_owned(),
            writers,
        })
    }

    /// Write the end of every file, which makes it readable.
    ///
    /// # Errors
    ///
    /// [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when one
    /// cannot be written: the first failure, in label order, once every file
    /// was tried.
    pub fn finish(self) -> Result<(), ParquetFileError> {
        self.writers
            .into_values()
            .map(StreamWriter::finish)
            .fold(Ok(()), Result::and)
    }
}

impl Sink for ParquetSink {
    type Error = ParquetFileError;

    /// Write the events of each label of `chunk` as one row group of its
    /// file; a label without events writes nothing.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::UnknownLabel`] when the chunk names a label the
    ///   sink was not created with, and [`ParquetFileError::EventsDoNotFit`]
    ///   when events are not of their stream's type: nothing of the chunk
    ///   is written, and the sink can take others;
    /// - [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when a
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

/// The path in `folder` of the file of each of `descriptions`, in their
/// order, no two of them equal ignoring case.
fn stream_paths<'a>(
    folder: &Path,
    descriptions: &'a [SequenceDescription],
) -> Result<Vec<(PathBuf, &'a SequenceDescription)>, ParquetFileError> {
    let mut labels: BTreeMap<String, &str> = BTreeMap::new();
    descriptions
        .iter()
        .map(|description| {
            let label = description.label();
            let name = stream_file::file_name(label);
            let path = folder.join(&name);
            match labels.insert(name.to_ascii_lowercase(), label) {
                None => Ok((path, description)),
                Some(taken_by) if taken_by == label => Err(ParquetFileError::DuplicateLabel {
                    path,
                    label: label.to_owned(),
                    first: None,
                }),
                Some(taken_by) => Err(ParquetFileError::FileNameTaken {
                    path,
                    label: label.to_owned(),
                    taken_by: taken_by.to_owned(),
                }),
            }
        })
        .collect()
}

/// Create the folder at `path`, or accept the empty one that is there.
fn create_empty_folder(path: &Path) -> Result<(), ParquetFileError> {
    let failed = |error| ParquetFileError::io(path, error);
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_dir() && fs::read_dir(path).map_err(failed)?.next().is_none() {
                Ok(())
            } else {
                Err(ParquetFileError::AlreadyExists {
                    path: path.to_owned(),
                })
            }
        }
        Err(error) => Err(failed(error)),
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
        // An embedded Arrow schema would hide the description from pyarrow, which
        // then takes a table's metadata from that schema alone.
        let options = ArrowWriterOptions::new()
            .with_properties(properties)
            .with_skip_arrow_metadata(true);
        let schema = Arc::new(stream_file::schema(description.dtype()));
        let writer = ArrowWriter::try_new_with_options(file, schema, options)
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
