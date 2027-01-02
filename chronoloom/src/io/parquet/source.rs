//! Reading streams from Parquet files.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use ::parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};

use crate::io::parquet::{stream_file, ParquetFileError};
use crate::io::{Chunk, Source};
use crate::primitives::Event;
use crate::sequences::SequenceDescription;

/// A [`Source`] that reads a stream from a Parquet file a [`ParquetSink`]
/// wrote, or several from a folder of them. It needs the `parquet` feature.
///
/// Opening reads the metadata of each file alone, and
/// [`descriptions`](Self::descriptions) gives the descriptions they hold, in
/// label order, for [`import_sequence`] or [`import_system`]. Each chunk is
/// then read as it is asked for: one per row group, holding one stream's
/// events under the label of its description. The label comes from the file's
/// metadata, never from its name.
///
/// The chunks of a file come in the order they were written. Those of a folder
/// come file after file, in label order, whatever the order the sink took the
/// streams in. [`export_system`] writes one chunk per stream in that same
/// order, so a folder gives back exactly the chunks it wrote.
///
/// In a folder, every file named `*.parquet` is a stream, one without events
/// included. Other files, such as a `description.json`, and the folders inside
/// it are ignored. Every file is kept open, so the operating system's limit on
/// open files bounds the number of streams.
///
/// A file must hold `chronoloom`'s own metadata and the columns of its type:
/// [`ParquetSink`] documents both, with the layout of a folder, and shows a
/// round trip.
///
/// [`ParquetSink`]: crate::io::parquet::ParquetSink
/// [`export_system`]: crate::io::export_system
/// [`import_sequence`]: crate::io::import_sequence
/// [`import_system`]: crate::io::import_system
#[derive(Debug)]
pub struct ParquetSource {
    /// The files, in the order they are read.
    files: Vec<StreamFile>,
    /// The description each file holds, in the order of `files`.
    descriptions: Vec<SequenceDescription>,
    /// The index in `files` of the file the next chunk is in.
    file: usize,
    /// The index in that file of the next row group.
    row_group: usize,
}

/// The paths of the `*.parquet` files directly in `folder`, sorted, so that
/// which file an error names does not depend on the file system's order.
fn stream_paths(folder: &Path) -> Result<Vec<PathBuf>, ParquetFileError> {
    let failed = |error| ParquetFileError::io(folder, error);
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.extension() == Some(OsStr::new(stream_file::EXTENSION)) && !path.is_dir() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// The file of one stream, open for reading.
#[derive(Debug)]
struct StreamFile {
    path: PathBuf,
    file: File,
    metadata: ArrowReaderMetadata,
}

impl ParquetSource {
    /// A source reading the stream in the file at `path`.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::Io`] when the file cannot be opened or read;
    /// - [`ParquetFileError::Parquet`] when it is not a Parquet file, or a
    ///   truncated or corrupt one;
    /// - [`ParquetFileError::NotAStreamFile`] when it does not hold a
    ///   description, or its columns are not those of the description's type.
    pub fn open_file(path: impl AsRef<Path>) -> Result<Self, ParquetFileError> {
        StreamFile::open(path.as_ref()).map(|stream| Self::new(vec![stream]))
    }

    /// A source reading the streams in the `*.parquet` files of the folder at
    /// `path`, those of its subfolders left out.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::Io`] when the folder or a file cannot be opened
    ///   or read;
    /// - [`ParquetFileError::Parquet`] and [`ParquetFileError::NotAStreamFile`]
    ///   when a file is refused as [`open_file`](Self::open_file) refuses it;
    /// - [`ParquetFileError::DuplicateLabel`] when two files describe streams
    ///   of the same label.
    pub fn open_folder(path: impl AsRef<Path>) -> Result<Self, ParquetFileError> {
        let mut streams = stream_paths(path.as_ref())?
            .iter()
            .map(|path| StreamFile::open(path))
            .collect::<Result<Vec<_>, _>>()?;
        streams.sort_by(|(_, left), (_, right)| left.label().cmp(right.label()));
        for pair in streams.windows(2) {
            let [(first, description), (second, other)] = pair else {
                continue;
            };
            if description.label() == other.label() {
                return Err(ParquetFileError::DuplicateLabel {
                    path: second.path.clone(),
                    label: other.label().to_owned(),
                    first: Some(first.path.clone()),
                });
            }
        }
        Ok(Self::new(streams))
    }

    /// A source reading `streams`, in order, from the start.
    fn new(streams: Vec<(StreamFile, SequenceDescription)>) -> Self {
        let (files, descriptions) = streams.into_iter().unzip();
        Self {
            files,
            descriptions,
            file: 0,
            row_group: 0,
        }
    }

    /// The descriptions of the streams the source reads, one per file, in
    /// label order.
    #[must_use]
    pub fn descriptions(&self) -> &[SequenceDescription] {
        &self.descriptions
    }

    /// Each stream's description with a source reading that stream alone, from
    /// its start, in label order.
    pub(super) fn into_streams(self) -> impl Iterator<Item = (SequenceDescription, Self)> {
        self.files
            .into_iter()
            .zip(self.descriptions)
            .map(|(file, description)| (description.clone(), Self::new(vec![(file, description)])))
    }
}

impl Source for ParquetSource {
    type Error = ParquetFileError;

    /// The events of the next row group, or `None` after the last.
    ///
    /// # Errors
    ///
    /// - [`ParquetFileError::Parquet`] when reading the row group fails,
    ///   whether the file is corrupt or the operating system failed;
    /// - [`ParquetFileError::Io`] only when the handle of the open file cannot
    ///   be duplicated, before anything is read.
    ///
    /// The source stays at that row group.
    fn next_chunk(&mut self) -> Result<Option<Chunk>, ParquetFileError> {
        while let Some(file) = self.files.get(self.file) {
            if self.row_group < file.metadata.metadata().num_row_groups() {
                let description = &self.descriptions[self.file];
                let events = file.read_row_group(self.row_group, description)?;
                self.row_group += 1;
                return Ok(Some(Chunk::from([(
                    description.label().to_owned(),
                    events,
                )])));
            }
            self.file += 1;
            self.row_group = 0;
        }
        Ok(None)
    }
}

impl StreamFile {
    /// The file at `path`, its metadata read and checked, and the description
    /// it holds.
    fn open(path: &Path) -> Result<(Self, SequenceDescription), ParquetFileError> {
        let file = File::open(path).map_err(|error| ParquetFileError::io(path, error))?;
        let metadata = ArrowReaderMetadata::load(&file, ArrowReaderOptions::new())
            .map_err(|error| ParquetFileError::parquet(path, error))?;
        let description = stream_file::read_description(path, metadata.schema())?;
        let stream = Self {
            path: path.to_owned(),
            file,
            metadata,
        };
        Ok((stream, description))
    }

    /// The events of the row group at `index`, of the stream `description`
    /// describes.
    fn read_row_group(
        &self,
        index: usize,
        description: &SequenceDescription,
    ) -> Result<Vec<Event>, ParquetFileError> {
        let file = self
            .file
            .try_clone()
            .map_err(|error| ParquetFileError::io(&self.path, error))?;
        let batches =
            ParquetRecordBatchReaderBuilder::new_with_metadata(file, self.metadata.clone())
                .with_row_groups(vec![index])
                .with_batch_size(stream_file::EVENTS_PER_BATCH)
                .build()
                .map_err(|error| ParquetFileError::parquet(&self.path, error))?;
        let mut events = Vec::new();
        for batch in batches {
            let batch = batch.map_err(|error| ParquetFileError::parquet(&self.path, error))?;
            events.extend(stream_file::to_events(description.dtype(), &batch));
        }
        Ok(events)
    }
}
