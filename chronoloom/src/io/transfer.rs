//! Import and export: a description and a source give a system or a
//! sequence, and a system or a sequence gives its data to a sink.

use crate::io::{Chunk, ImportError, Sink, Source};
use crate::sequences::{Sequence, SequenceDescription};
use crate::stream_system::{DatasetMode, StreamSystem, SystemDescription};

/// The system `description` describes, with every chunk of `source`
/// recorded into it.
///
/// Every stream is built empty and observed over no instant, each chunk is
/// recorded with [`StreamSystem::record_batch`], all or nothing, and the
/// system is then widened to the description's observation time, if it has
/// one, as [`Sequence::events`] are recorded again. A system exported by
/// [`export_system`] and imported with its own description is equal to it,
/// unless it holds a float NaN: the NaN comes back bit for bit, but equals
/// nothing.
///
/// # Errors
///
/// - [`ImportError::Source`] when the source fails;
/// - [`ImportError::Record`] when [`StreamSystem::from_description`] refuses
///   the description, a chunk is refused as [`StreamSystem::record_batch`]
///   refuses it (a label the description does not declare,
///   [`RecordError::Unknown`], or events a stream does not accept,
///   [`RecordError::Refused`]), or the data reaches outside the
///   description's observation time ([`RecordError::NotCovering`]).
///
/// [`RecordError::NotCovering`]: crate::RecordError::NotCovering
/// [`RecordError::Refused`]: crate::RecordError::Refused
/// [`RecordError::Unknown`]: crate::RecordError::Unknown
pub fn import_system<S: Source + ?Sized>(
    description: &SystemDescription,
    source: &mut S,
) -> Result<StreamSystem, ImportError<S::Error>> {
    StreamSystem::from_description(description)?;
    let unobserved = SystemDescription::new(
        description.mode(),
        None,
        description.streams().iter().map(unobserved).collect(),
    );
    let mut system = StreamSystem::from_description(&unobserved)?;
    while let Some(chunk) = source.next_chunk().map_err(ImportError::Source)? {
        system.record_batch(chunk)?;
    }
    if let Some(observation_time) = description.observation_time() {
        system.set_observation_time(observation_time)?;
    }
    Ok(system)
}

/// The sequence `description` describes, with every chunk of `source`
/// recorded into it, as [`import_system`] records them into a system holding
/// that one sequence. A sequence exported by [`export_sequence`] and imported
/// with its own description is equal to it, a float NaN aside, as for
/// [`import_system`].
///
/// # Errors
///
/// - [`ImportError::Source`] when the source fails;
/// - [`ImportError::Record`] when a chunk names another label than the
///   sequence's ([`RecordError::Unknown`]), the sequence does not accept its
///   events ([`RecordError::Refused`]), or the data reaches outside the
///   description's observation time ([`RecordError::NotCovering`]).
///
/// [`RecordError::NotCovering`]: crate::RecordError::NotCovering
/// [`RecordError::Refused`]: crate::RecordError::Refused
/// [`RecordError::Unknown`]: crate::RecordError::Unknown
pub fn import_sequence<S: Source + ?Sized>(
    description: &SequenceDescription,
    source: &mut S,
) -> Result<Sequence, ImportError<S::Error>> {
    let mut system = import_system(
        &SystemDescription::new(
            DatasetMode::Batch,
            description.observation_time(),
            vec![description.clone()],
        ),
        source,
    )?;
    Ok(system
        .remove_stream(description.label())
        .expect("a system built from one stream's description holds that stream"))
}

/// Write the data of `system` to `sink`: one chunk per stream holding data,
/// in label order, holding the stream's [`Sequence::events`].
///
/// A stream's events all go in one chunk, so an interval not closed and a
/// closed interval at the same start are never separated. An empty stream
/// writes no chunk, and an empty system none at all. The description is not
/// written: [`StreamSystem::description`] gives it, for [`import_system`].
///
/// # Errors
///
/// The sink's error, for the first chunk it fails to take; the chunks before
/// it were taken.
pub fn export_system<S: Sink + ?Sized>(
    system: &StreamSystem,
    sink: &mut S,
) -> Result<(), S::Error> {
    for sequence in system.labels().filter_map(|label| system.get(label)) {
        export_sequence(sequence, sink)?;
    }
    Ok(())
}

/// Write the data of `sequence` to `sink`: one chunk holding its
/// [`Sequence::events`] under its label, or none when it holds no data.
///
/// The description is not written: [`Sequence::description`] gives it, for
/// [`import_sequence`].
///
/// # Errors
///
/// The sink's error, when it fails to take the chunk.
pub fn export_sequence<S: Sink + ?Sized>(
    sequence: &Sequence,
    sink: &mut S,
) -> Result<(), S::Error> {
    let events = sequence.events();
    if events.is_empty() {
        return Ok(());
    }
    sink.write_chunk(Chunk::from([(sequence.label().to_owned(), events)]))
}

/// `description` observed over no instant.
fn unobserved(description: &SequenceDescription) -> SequenceDescription {
    SequenceDescription::new(
        description.label(),
        description.dtype(),
        description.unit(),
        None,
    )
}
