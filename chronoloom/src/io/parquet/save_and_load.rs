//! Saving sequences and systems to Parquet files, and loading them back, in
//! one call each.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use crate::io::parquet::{ParquetFileError, ParquetSink, ParquetSource};
use crate::io::{export_sequence, export_system, import_sequence, import_system, ImportError};
use crate::sequences::{Sequence, SequenceDescription};
use crate::stream_system::{StreamSystem, SystemDescription};

/// The name of the file that holds the description of a system, in its
/// folder.
const DESCRIPTION_FILE: &str = "description.json";

/// Save `system` to a folder at `path`: a Parquet file per stream, and its
/// description in `description.json`. It needs the `parquet` feature.
///
/// This is one of three pairs of functions, each saving to one layout:
///
/// | save | load | on disk |
/// |---|---|---|
/// | [`save_sequence`] | [`load_sequence`] | one file |
/// | [`save_sequences`] | [`load_sequences`] | a folder of such files |
/// | `save_system` | [`load_system`] | a folder of such files, with `description.json` |
///
/// ```text
/// temperature.parquet           one stream, its description in the file's metadata
///
/// readings/                     a set of streams
/// ├── motion.parquet            points of text
/// └── temperature.parquet       points of float
///
/// room/                         a system
/// ├── description.json          its mode, its observation time and its streams
/// ├── door%2Fopen.parquet       intervals, labelled "door/open"
/// ├── motion.parquet
/// └── temperature.parquet
/// ```
///
/// What is loaded is equal to what was saved: labels, units, observation
/// times, streams without events and intervals not closed included. A float
/// NaN comes back bit for bit, but what holds one is not equal even to itself,
/// as [`Sequence`] equality says. Nothing is ever overwritten.
///
/// ```
/// use chronoloom::io;
/// use chronoloom::{StreamSystem, TimeIntervalSequence, TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream(TimePointSequence::from_events("temperature", vec![
///     TimePointEvent::new(3, 21.5),
///     TimePointEvent::new(9, 22.0),
/// ]))?;
/// let mut door = TimeIntervalSequence::new("door/open");
/// door.record_interval(0, Some(4))?;
/// door.record_interval(6, None)?;
/// room.insert_stream(door)?;
///
/// let folder = std::env::temp_dir().join(format!("room-{}", std::process::id()));
/// io::parquet::save_system(&room, &folder)?;
/// assert_eq!(io::parquet::load_system(&folder)?, room);
///
/// // The folder of a system is also a set of streams.
/// let streams = io::parquet::load_sequences(&folder)?;
/// assert_eq!(streams[0].label(), "door/open");
/// assert_eq!(Some(&streams[1]), room.get("temperature"));
/// # std::fs::remove_dir_all(&folder)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// `description.json` is the [`SystemDescription`] as the
/// [`configuration`](crate::configuration) module documents it. Each stream
/// file holds its stream's own description too, and [`load_system`] refuses a
/// folder where the two disagree. [`ParquetSink`] documents the stream files,
/// their names, and the limit on the length of a label.
///
/// Every stream file stays open until the last is written, and [`load_system`]
/// keeps them all open too, so the operating system's limit on the files a
/// process has open bounds the number of streams: it is 256 by default on
/// macOS, for about 250 streams. A save that reaches it fails with
/// [`ParquetFileError::Io`] and leaves files that cannot be read in the folder.
/// Delete the folder before trying again: a second save to it fails with
/// [`ParquetFileError::AlreadyExists`].
///
/// These functions write and read everything in one call. To write or read
/// chunk by chunk, use [`ParquetSink`] and [`ParquetSource`].
///
/// # Errors
///
/// - Those of [`ParquetSink::create_folder`]:
///   [`ParquetFileError::AlreadyExists`] when `path` is a folder that is not
///   empty, or is not a folder, and [`ParquetFileError::FileNameTaken`] when
///   the files of two labels would have the same name; nothing is written on
///   either;
/// - [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when a file
///   cannot be written. The folder may then hold some of the files, but not a
///   whole system: `description.json` is written last.
pub fn save_system(system: &StreamSystem, path: impl AsRef<Path>) -> Result<(), ParquetFileError> {
    let folder = path.as_ref();
    let description = system.description();
    let mut sink = ParquetSink::create_folder(folder, description.streams())?;
    export_system(system, &mut sink)?;
    sink.finish()?;

    let document = serde_json::to_vec_pretty(&description)
        .expect("a description is text, names and integers, which JSON always holds");
    let file = folder.join(DESCRIPTION_FILE);
    fs::write(&file, document).map_err(|error| ParquetFileError::io(&file, error))
}

/// The system [`save_system`] saved to the folder at `path`.
///
/// # Errors
///
/// - [`ImportError::Source`] holding
///   - [`ParquetFileError::Description`] when `description.json` is missing or
///     does not parse;
///   - [`ParquetFileError::DescriptionDiffers`] when the stream files are not
///     exactly the streams it describes, naming the first label, in label
///     order, that has no file, is not in the description, or is described
///     differently by the two;
///   - the errors of [`ParquetSource::open_folder`], and of reading a file;
/// - [`ImportError::Record`] when a file's data is refused, as
///   [`import_system`] refuses it.
pub fn load_system(path: impl AsRef<Path>) -> Result<StreamSystem, ImportError<ParquetFileError>> {
    let folder = path.as_ref();
    let description = read_description(folder).map_err(ImportError::Source)?;
    let mut source = ParquetSource::open_folder(folder).map_err(ImportError::Source)?;
    if let Some(label) = first_difference(description.streams(), source.descriptions()) {
        return Err(ImportError::Source(ParquetFileError::DescriptionDiffers {
            path: folder.to_owned(),
            label: label.to_owned(),
        }));
    }
    import_system(&description, &mut source)
}

/// Save `sequence` to a new Parquet file at `path`, with its description:
/// [`save_system`] compares the layouts.
///
/// # Errors
///
/// - [`ParquetFileError::AlreadyExists`] when there is something at `path`;
/// - [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when the file
///   cannot be written.
pub fn save_sequence(sequence: &Sequence, path: impl AsRef<Path>) -> Result<(), ParquetFileError> {
    let mut sink = ParquetSink::create_file(path, &sequence.description())?;
    export_sequence(sequence, &mut sink)?;
    sink.finish()
}

/// The sequence in the Parquet file at `path`, one [`save_sequence`] saved or
/// one of a folder.
///
/// # Errors
///
/// - [`ImportError::Source`] holding the error of [`ParquetSource::open_file`],
///   or of reading the file;
/// - [`ImportError::Record`] when the file's data is refused, as
///   [`import_sequence`] refuses it.
pub fn load_sequence(path: impl AsRef<Path>) -> Result<Sequence, ImportError<ParquetFileError>> {
    let mut source = ParquetSource::open_file(path).map_err(ImportError::Source)?;
    let description = source.descriptions()[0].clone();
    import_sequence(&description, &mut source)
}

/// Save `sequences`, in any order, to a folder at `path`, a Parquet file for
/// each: [`save_system`] compares the layouts.
///
/// # Errors
///
/// - Those of [`ParquetSink::create_folder`]:
///   [`ParquetFileError::DuplicateLabel`] when two sequences have the same
///   label, [`ParquetFileError::FileNameTaken`] when their files would have
///   the same name, and [`ParquetFileError::AlreadyExists`] when `path` is a
///   folder that is not empty, or is not a folder; nothing is written on any;
/// - [`ParquetFileError::Io`] or [`ParquetFileError::Parquet`] when a file
///   cannot be written; the folder may then hold some of the files.
pub fn save_sequences<'a>(
    sequences: impl IntoIterator<Item = &'a Sequence>,
    path: impl AsRef<Path>,
) -> Result<(), ParquetFileError> {
    let (descriptions, sequences): (Vec<SequenceDescription>, Vec<&Sequence>) = sequences
        .into_iter()
        .map(|sequence| (sequence.description(), sequence))
        .unzip();
    let mut sink = ParquetSink::create_folder(path, &descriptions)?;
    for sequence in sequences {
        export_sequence(sequence, &mut sink)?;
    }
    sink.finish()
}

/// The sequences in the `*.parquet` files of the folder at `path`, in label
/// order, each with its own observation time. The folder is one
/// [`save_sequences`] or [`save_system`] saved; a `description.json` is not
/// read.
///
/// # Errors
///
/// - [`ImportError::Source`] holding the error of
///   [`ParquetSource::open_folder`], or of reading a file;
/// - [`ImportError::Record`] when a file's data is refused, as
///   [`import_sequence`] refuses it.
pub fn load_sequences(
    path: impl AsRef<Path>,
) -> Result<Vec<Sequence>, ImportError<ParquetFileError>> {
    ParquetSource::open_folder(path)
        .map_err(ImportError::Source)?
        .into_streams()
        .map(|(description, mut source)| import_sequence(&description, &mut source))
        .collect()
}

/// The description of the system saved in `folder`.
fn read_description(folder: &Path) -> Result<SystemDescription, ParquetFileError> {
    let path = folder.join(DESCRIPTION_FILE);
    let parse = || -> Result<SystemDescription, Box<dyn Error + Send + Sync>> {
        Ok(serde_json::from_slice(&fs::read(&path)?)?)
    };
    parse().map_err(|cause| ParquetFileError::Description { path, cause })
}

/// The first label, in label order, that only one of `left` and `right`
/// describes, or that they describe differently. No label is twice in either.
fn first_difference<'a>(
    left: &'a [SequenceDescription],
    right: &'a [SequenceDescription],
) -> Option<&'a str> {
    let by_label = |descriptions: &'a [SequenceDescription]| -> BTreeMap<&'a str, _> {
        descriptions
            .iter()
            .map(|description| (description.label(), description))
            .collect()
    };
    let (left, right) = (by_label(left), by_label(right));
    left.keys()
        .chain(right.keys())
        .filter(|label| left.get(*label) != right.get(*label))
        .min()
        .copied()
}
