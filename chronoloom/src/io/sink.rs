//! Where data goes: [`Sink`], and [`MemorySink`], which keeps the chunks in
//! memory.

use core::convert::Infallible;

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
/// trip), and `ParquetSink`, behind the `parquet` feature, writes a stream to a
/// Parquet file, or several to a folder of them, their descriptions included.
///
/// [`export_sequence`]: crate::io::export_sequence
/// [`export_system`]: crate::io::export_system
/// [`import_sequence`]: crate::io::import_sequence
/// [`import_system`]: crate::io::import_system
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

/// A [`Sink`] that keeps the chunks it takes, in order, and gives them back;
/// it never fails. [`into_chunks`](MemorySink::into_chunks) gives them to a
/// [`MemorySource`](crate::io::MemorySource).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemorySink {
    chunks: Vec<Chunk>,
}

impl MemorySink {
    /// A sink holding no chunk yet.
    #[must_use]
    pub const fn new() -> Self {
        Self { chunks: Vec::new() }
    }

    /// The chunks taken so far, in order.
    #[must_use]
    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    /// The chunks taken, in order, giving up the sink.
    #[must_use]
    pub fn into_chunks(self) -> Vec<Chunk> {
        self.chunks
    }
}

impl Sink for MemorySink {
    type Error = Infallible;

    fn write_chunk(&mut self, chunk: Chunk) -> Result<(), Infallible> {
        self.chunks.push(chunk);
        Ok(())
    }
}
