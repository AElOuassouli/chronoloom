//! Sequences and systems in Parquet files, behind the `parquet` feature.
//!
//! [`save_system`], [`save_sequence`] and [`save_sequences`], and the `load_`
//! function of each, save and load in one call; [`save_system`] compares their
//! layouts on disk. [`ParquetSink`] and [`ParquetSource`] write and read the
//! same files chunk by chunk; [`ParquetSink`] documents the format of a file
//! and of a folder. What fails gives a [`ParquetFileError`].

mod error;
mod save_and_load;
mod sink;
mod source;
mod stream_file;

pub use error::ParquetFileError;
pub use save_and_load::{
    load_sequence, load_sequences, load_system, save_sequence, save_sequences, save_system,
};
pub use sink::ParquetSink;
pub use source::ParquetSource;
