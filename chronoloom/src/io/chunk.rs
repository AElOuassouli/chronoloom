//! A chunk of data: events by stream label.

use std::collections::BTreeMap;

use crate::primitives::Event;

/// Events by stream label, what [`StreamSystem::record_batch`] records at
/// once: a [`Source`] gives data in chunks and a [`Sink`] takes it in chunks.
///
/// [`Sink`]: crate::io::Sink
/// [`Source`]: crate::io::Source
/// [`StreamSystem::record_batch`]: crate::StreamSystem::record_batch
pub type Chunk = BTreeMap<String, Vec<Event>>;
