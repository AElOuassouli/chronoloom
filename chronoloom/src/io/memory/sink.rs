//! [`MemorySink`], which keeps the chunks in memory.

use core::convert::Infallible;

use crate::io::{Chunk, Sink};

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
