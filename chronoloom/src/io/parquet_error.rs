//! The failures of reading and writing Parquet files.

use core::fmt;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

use crate::sequences::SequenceError;

/// Why a [`ParquetSink`] or a [`ParquetSource`] failed, or a function that
/// saves or loads with them, such as [`save_system`] and [`load_system`].
///
/// Every variant names the path it concerns, and the label of the stream
/// where there is one. An error of the operating system, or of a library
/// that reads the file, is kept as the [`source`](Error::source) of this one,
/// so that no type of those libraries is part of this crate's interface.
///
/// More variants may be added in a later version, so a `match` outside the
/// crate needs a wildcard arm.
///
/// [`ParquetSink`]: crate::io::ParquetSink
/// [`ParquetSource`]: crate::io::ParquetSource
/// [`load_system`]: crate::io::load_system
/// [`save_system`]: crate::io::save_system
#[derive(Debug)]
#[non_exhaustive]
pub enum ParquetFileError {
    /// The operating system refused to create, read or write a file or a
    /// folder: a path that does not exist, a permission, a full disk.
    Io {
        /// The file or the folder.
        path: PathBuf,
        /// The error of the operating system, given by [`Error::source`].
        cause: Cause,
    },

    /// A sink was asked to create a file that exists, or to write to a folder
    /// that is not empty: nothing is ever overwritten.
    AlreadyExists {
        /// The file or the folder.
        path: PathBuf,
    },

    /// The file could not be read or written as Parquet: it is truncated or
    /// corrupt, or not a Parquet file at all. A failure of the operating
    /// system in the middle of reading a row group is reported here too, its
    /// text in the message: the library that reads the file keeps only that.
    Parquet {
        /// The file.
        path: PathBuf,
        /// What was wrong, given by [`Error::source`].
        cause: Cause,
    },

    /// The file is a Parquet file, but not one holding a stream: its
    /// description is missing or does not parse, or its columns are not those
    /// of the description's type.
    NotAStreamFile {
        /// The file.
        path: PathBuf,
        /// What is missing or does not match.
        reason: String,
        /// Why the description does not parse, given by [`Error::source`];
        /// `None` when it is missing or the columns do not match it.
        cause: Option<Cause>,
    },

    /// A chunk named a label the sink was not created with.
    UnknownLabel {
        /// The file or the folder the sink writes to.
        path: PathBuf,
        /// The label the chunk named.
        label: String,
    },

    /// A chunk held events that are not of the stream's type: an interval for
    /// a stream of points, a point for a stream of intervals, or a point of
    /// another dtype.
    EventsDoNotFit {
        /// The file of the stream.
        path: PathBuf,
        /// The label of the stream.
        label: String,
        /// How the first event refused differs, a
        /// [`SequenceError::ShapeMismatch`] or a
        /// [`SequenceError::DTypeMismatch`].
        error: SequenceError,
    },

    /// Two streams of one folder would be written to the same file: their
    /// file names are equal, ignoring the case of ASCII letters.
    FileNameTaken {
        /// The file both would be written to.
        path: PathBuf,
        /// The label of the stream refused.
        label: String,
        /// The label of the stream that has the file name.
        taken_by: String,
    },

    /// Two streams of one folder have the same label: two files describe it,
    /// or two of the descriptions a sink was asked to write.
    DuplicateLabel {
        /// The second file, or the file both descriptions would be written
        /// to.
        path: PathBuf,
        /// The label both have.
        label: String,
        /// The first file; `None` when the label is twice among the
        /// descriptions given to a sink.
        first: Option<PathBuf>,
    },

    /// The description of a system, `description.json`, is missing from its
    /// folder or does not parse.
    Description {
        /// The path of the description.
        path: PathBuf,
        /// Why it could not be read, given by [`Error::source`].
        cause: Cause,
    },

    /// The description of a system and the stream files beside it do not
    /// agree on a stream: one of them does not have it, or they describe it
    /// differently.
    DescriptionDiffers {
        /// The folder of the system.
        path: PathBuf,
        /// The label of the stream.
        label: String,
    },
}

/// The error behind a [`ParquetFileError`], its type kept private: it is read
/// through [`Error::source`].
#[derive(Debug)]
pub struct Cause(Box<dyn Error + Send + Sync>);

impl Cause {
    pub(super) fn new(error: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self(error.into())
    }
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl ParquetFileError {
    /// The operating system's `error` on `path`.
    pub(super) fn io(path: &Path, error: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            cause: Cause::new(error),
        }
    }

    /// An `error` of the Parquet or the Arrow layer on `path`:
    /// [`Io`](Self::Io) when the operating system's error is in its chain of
    /// sources, [`Parquet`](Self::Parquet) otherwise. An `ArrowError` made from
    /// a Parquet error holds its text alone, so it is always `Parquet`.
    pub(super) fn parquet(path: &Path, error: impl Error + Send + Sync + 'static) -> Self {
        let path = path.to_owned();
        let system_failed = is_system_failure(&error);
        let cause = Cause::new(error);
        if system_failed {
            Self::Io { path, cause }
        } else {
            Self::Parquet { path, cause }
        }
    }
}

/// Whether `error`, or an error behind it, was given by the operating system.
///
/// Reading past the end of a truncated file is no error of the system, and an
/// invalid argument comes from seeking to an offset a corrupt file holds: both
/// are the file's fault.
fn is_system_failure(error: &(dyn Error + 'static)) -> bool {
    core::iter::successors(Some(error), |&error| error.source())
        .filter_map(|error| error.downcast_ref::<io::Error>())
        .any(|error| error.raw_os_error().is_some() && error.kind() != io::ErrorKind::InvalidInput)
}

impl fmt::Display for ParquetFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, cause } => {
                write!(f, "`{}` cannot be read or written: {cause}", path.display())
            }
            Self::AlreadyExists { path } => write!(
                f,
                "`{}` already exists, and is not overwritten",
                path.display()
            ),
            Self::Parquet { path, cause } => {
                write!(f, "`{}` failed as Parquet: {cause}", path.display())
            }
            Self::NotAStreamFile {
                path,
                reason,
                cause,
            } => {
                write!(f, "`{}` holds no stream: {reason}", path.display())?;
                match cause {
                    Some(cause) => write!(f, ": {cause}"),
                    None => Ok(()),
                }
            }
            Self::UnknownLabel { path, label } => write!(
                f,
                "the sink writing to `{}` has no stream `{label}`",
                path.display()
            ),
            Self::EventsDoNotFit { path, label, error } => write!(
                f,
                "events do not fit the stream `{label}` of `{}`: {error}",
                path.display()
            ),
            Self::FileNameTaken {
                path,
                label,
                taken_by,
            } => write!(
                f,
                "the streams `{taken_by}` and `{label}` would share the file `{}`",
                path.display()
            ),
            Self::DuplicateLabel {
                path,
                label,
                first: Some(first),
            } => write!(
                f,
                "`{}` and `{}` both describe the stream `{label}`",
                first.display(),
                path.display()
            ),
            Self::DuplicateLabel {
                path,
                label,
                first: None,
            } => write!(
                f,
                "two descriptions of the stream `{label}` were given for `{}`",
                path.display()
            ),
            Self::Description { path, cause } => write!(
                f,
                "the description `{}` cannot be read: {cause}",
                path.display()
            ),
            Self::DescriptionDiffers { path, label } => write!(
                f,
                "the description of `{}` and its files differ on the stream `{label}`",
                path.display()
            ),
        }
    }
}

impl Error for ParquetFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { cause, .. }
            | Self::Parquet { cause, .. }
            | Self::Description { cause, .. }
            | Self::NotAStreamFile {
                cause: Some(cause), ..
            } => Some(&*cause.0),
            Self::EventsDoNotFit { error, .. } => Some(error),
            Self::NotAStreamFile { cause: None, .. }
            | Self::AlreadyExists { .. }
            | Self::UnknownLabel { .. }
            | Self::FileNameTaken { .. }
            | Self::DuplicateLabel { .. }
            | Self::DescriptionDiffers { .. } => None,
        }
    }
}
