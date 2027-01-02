//! [`MemorySource`], over chunks held in memory.

use core::convert::Infallible;

use crate::io::{Chunk, Source};

/// A [`Source`] over chunks held in memory, a `Vec<Chunk>` or any iterator
/// of chunks, given in order; it never fails.
///
/// ```
/// use chronoloom::io::{Chunk, MemorySource, Source};
///
/// let mut source = MemorySource::new(vec![Chunk::new()]);
/// assert_eq!(source.next_chunk(), Ok(Some(Chunk::new())));
/// assert_eq!(source.next_chunk(), Ok(None));
/// ```
#[derive(Debug, Clone)]
pub struct MemorySource<I = std::vec::IntoIter<Chunk>> {
    chunks: I,
}

impl<I: Iterator<Item = Chunk>> MemorySource<I> {
    /// A source giving `chunks`, in order.
    #[must_use]
    pub fn new(chunks: impl IntoIterator<Item = Chunk, IntoIter = I>) -> Self {
        Self {
            chunks: chunks.into_iter(),
        }
    }
}

impl From<Vec<Chunk>> for MemorySource {
    fn from(chunks: Vec<Chunk>) -> Self {
        Self::new(chunks)
    }
}

impl<I: Iterator<Item = Chunk>> Source for MemorySource<I> {
    type Error = Infallible;

    fn next_chunk(&mut self) -> Result<Option<Chunk>, Infallible> {
        Ok(self.chunks.next())
    }
}
