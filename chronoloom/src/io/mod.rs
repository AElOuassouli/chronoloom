//! Data in and out of sequences and systems, in chunks of events by stream
//! label.
//!
//! A [`Source`] gives [`Chunk`]s and a [`Sink`] takes them; [`import_system`]
//! and [`import_sequence`] build what a description describes and record a
//! source's chunks into it, [`export_system`] and [`export_sequence`] write
//! the data to a sink. [`MemorySource`] and [`MemorySink`] keep the chunks in
//! memory; see [`Source`] for a round trip. With the `parquet` feature,
//! `ParquetSink` writes a stream to a Parquet file, or several to a folder of
//! them, and `ParquetSource` reads them back; `save_system`, `save_sequence`
//! and `save_sequences`, and the `load_` function of each, do it in one call.
//! `save_system` documents the layouts on disk.

mod chunk;
mod import_error;
#[cfg(feature = "parquet")]
mod parquet_error;
#[cfg(feature = "parquet")]
mod parquet_sink;
#[cfg(feature = "parquet")]
mod parquet_source;
#[cfg(feature = "parquet")]
mod save_and_load;
mod sink;
mod source;
#[cfg(feature = "parquet")]
mod stream_file;
mod transfer;

pub use chunk::Chunk;
pub use import_error::ImportError;
#[cfg(feature = "parquet")]
pub use parquet_error::ParquetFileError;
#[cfg(feature = "parquet")]
pub use parquet_sink::ParquetSink;
#[cfg(feature = "parquet")]
pub use parquet_source::ParquetSource;
#[cfg(feature = "parquet")]
pub use save_and_load::{
    load_sequence, load_sequences, load_system, save_sequence, save_sequences, save_system,
};
pub use sink::{MemorySink, Sink};
pub use source::{MemorySource, Source};
pub use transfer::{export_sequence, export_system, import_sequence, import_system};
