//! Where data goes: [`Sink`].

use crate::io::Chunk;

/// Where data goes: it takes [`Chunk`]s, one after another.
///
/// [`export_system`] writes a system's data to a sink and
/// [`export_sequence`] one sequence's, as the events of
/// [`Sequence::events`]: one chunk per stream that holds data, in label
/// order, so an interval not closed and a closed interval at the same start
/// are always in one chunk. The description is not in the chunks: save
/// it apart, and give it back to [`import_system`] or [`import_sequence`].
///
/// [`MemorySink`] keeps the chunks in memory (see [`Source`] for a round
/// trip), and `io::parquet::ParquetSink`, behind the `parquet` feature, writes
/// a stream to a Parquet file, or several to a folder of them, their
/// descriptions included.
///
/// [`export_sequence`]: crate::io::export_sequence
/// [`export_system`]: crate::io::export_system
/// [`import_sequence`]: crate::io::import_sequence
/// [`import_system`]: crate::io::import_system
/// [`MemorySink`]: crate::io::MemorySink
/// [`Sequence::events`]: crate::Sequence::events
/// [`Source`]: crate::io::Source
pub trait Sink {
    /// Why the sink could not take a chunk.
    type Error;

    /// Take `chunk`, after the chunks taken before it.
    ///
    /// # Errors
    ///
    /// When the sink cannot take the chunk.
    fn write_chunk(&mut self, chunk: Chunk) -> Result<(), Self::Error>;
}
