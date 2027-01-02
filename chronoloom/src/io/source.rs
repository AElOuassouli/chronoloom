//! Where data comes from: [`Source`].

use crate::io::Chunk;

/// Where data comes from: [`Chunk`]s, one after another, until
/// [`next_chunk`](Source::next_chunk) gives `None`.
///
/// [`import_system`] builds the system a [`SystemDescription`] describes and
/// records every chunk of a source into it, and [`import_sequence`] does the
/// same for one sequence. Each chunk is recorded as
/// [`StreamSystem::record_batch`] records it, all or nothing, so how the data
/// is cut into chunks does not change what is imported, with one exception:
/// an interval not closed and a closed interval at the same start are, in one
/// chunk, one span open since that start, recorded across it up to the
/// closed interval's end. In separate chunks, the open interval's chunk first
/// gives the closed span alone, which the closed interval closes, and the
/// closed interval's chunk first is refused, since the open interval starts
/// before the closed span's end ([`IntervalError::StartBeforeLastEnd`]).
/// [`export_system`] and [`export_sequence`] never separate such a pair.
///
/// [`MemorySource`] is a source over chunks held in memory, and
/// `io::parquet::ParquetSource`, behind the `parquet` feature, reads a
/// Parquet file or a folder of them.
///
/// ```
/// use chronoloom::io::{self, MemorySink, MemorySource};
/// use chronoloom::{StreamSystem, TimeIntervalSequence, TimePointEvent, TimePointSequence};
///
/// let mut room = StreamSystem::batch();
/// room.insert_stream(TimePointSequence::from_events("count", vec![TimePointEvent::new(3, 4_i64)]))?;
/// let mut door = TimeIntervalSequence::new("door");
/// door.start_at(5)?;
/// room.insert_stream(door)?;
///
/// let mut sink = MemorySink::new();
/// io::export_system(&room, &mut sink)?;
///
/// let mut source = MemorySource::new(sink.into_chunks());
/// let imported = io::import_system(&room.description(), &mut source)?;
/// assert_eq!(imported, room);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// [`export_sequence`]: crate::io::export_sequence
/// [`export_system`]: crate::io::export_system
/// [`import_sequence`]: crate::io::import_sequence
/// [`import_system`]: crate::io::import_system
/// [`IntervalError::StartBeforeLastEnd`]: crate::IntervalError::StartBeforeLastEnd
/// [`MemorySource`]: crate::io::MemorySource
/// [`StreamSystem::record_batch`]: crate::StreamSystem::record_batch
/// [`SystemDescription`]: crate::SystemDescription
pub trait Source {
    /// Why the source could not give its next chunk.
    type Error;

    /// The next chunk, or `None` once the source has given them all.
    ///
    /// # Errors
    ///
    /// When the source cannot read its next chunk.
    fn next_chunk(&mut self) -> Result<Option<Chunk>, Self::Error>;
}
