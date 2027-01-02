//! Data in and out of sequences and systems, in chunks of events by stream
//! label.
//!
//! A [`Source`] gives [`Chunk`]s and a [`Sink`] takes them; [`import_system`]
//! and [`import_sequence`] build what a description describes and record a
//! source's chunks into it, [`export_system`] and [`export_sequence`] write
//! the data to a sink. [`MemorySource`] and [`MemorySink`] keep the chunks in
//! memory; see [`Source`] for a round trip. With the `parquet` feature, the
//! `io::parquet` module keeps them in Parquet files, and saves and loads a
//! sequence or a system in one call.

mod chunk;
mod import_error;
mod memory;
#[cfg(feature = "parquet")]
pub mod parquet;
mod sink;
mod source;
mod transfer;

pub use chunk::Chunk;
pub use import_error::ImportError;
pub use memory::{MemorySink, MemorySource};
pub use sink::Sink;
pub use source::Source;
pub use transfer::{export_sequence, export_system, import_sequence, import_system};
