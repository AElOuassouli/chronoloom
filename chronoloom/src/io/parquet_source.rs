//! Reading streams from Parquet files.

use std::fs::File;
use std::path::{Path, PathBuf};

use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};

use crate::io::stream_file;
use crate::io::{Chunk, ParquetFileError, Source};
use crate::primitives::Event;
use crate::sequences::SequenceDescription;

/// A [`Source`] that reads a stream from a Parquet file a [`ParquetSink`]
/// wrote. It needs the `parquet` feature.
///
/// Opening a file reads its metadata alone, and
/// [`descriptions`](Self::descriptions) gives the description it holds, for
/// [`import_sequence`]. Each chunk is then read as it is asked for: one per
/// row group, in the order of the file, under the label of the description, so
/// the chunks are those the sink took. The label comes from the file's
/// metadata, never from its name.
///
/// A file must hold `chronoloom`'s own metadata and the columns of its type:
/// [`ParquetSink`] documents both, and shows a round trip.
///
/// [`ParquetSink`]: crate::io::ParquetSink
/// [`import_sequence`]: crate::io::import_sequence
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
        let (file, description) = StreamFile::open(path.as_ref())?;
        Ok(Self {
            files: vec![file],
            descriptions: vec![description],
            file: 0,
            row_group: 0,
        })
    }

    /// The descriptions of the streams the source reads: the one its file
    /// holds.
    #[must_use]
    pub fn descriptions(&self) -> &[SequenceDescription] {
        &self.descriptions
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
