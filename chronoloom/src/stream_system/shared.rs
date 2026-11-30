//! What a stream system offers besides changes: reading, metadata, the list of
//! processors, and evaluating the processors a change affects.

use std::collections::BTreeSet;
use std::ops::RangeBounds;

use crate::primitives::Timestamp;
use crate::sequences::{TimeIntervalSequence, TimePointSequence};
use crate::store::{Key, Metadata, Sequence, Store};
use crate::values::Schema;

use crate::processor::Processor;

use super::pipeline::{writes, Pipeline};
use super::{Report, StreamSystem, UpdateError};

impl StreamSystem {
    /// The stream or derived stream under `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Sequence> {
        self.members.get(key)
    }

    /// The point sequence under `key`, if it holds `T` values.
    #[must_use]
    pub fn points<T: 'static>(&self, key: &str) -> Option<&TimePointSequence<T>> {
        self.members.points(key)
    }

    /// The timeline under `key`.
    #[must_use]
    pub fn intervals(&self, key: &str) -> Option<&TimeIntervalSequence> {
        self.members.intervals(key)
    }

    /// Whether the system holds a stream or a derived stream under `key`.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.members.contains(key)
    }

    /// The number of streams and derived streams.
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the system holds no stream and no derived stream.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Every key, streams and derived streams, in key order.
    pub fn keys(&self) -> impl Iterator<Item = &Key> {
        self.members.keys()
    }

    /// The keys of the streams, in key order.
    pub fn streams(&self) -> impl Iterator<Item = &Key> {
        self.members
            .keys()
            .filter(|key| !self.is_derived(key.as_str()))
    }

    /// The keys of the derived streams, in key order.
    pub fn derived(&self) -> impl Iterator<Item = &Key> {
        self.members
            .keys()
            .filter(|key| self.is_derived(key.as_str()))
    }

    /// Whether `key` is a derived stream.
    #[must_use]
    pub fn is_derived(&self, key: &str) -> bool {
        let key = Key::from(key);
        self.members.is_derived(key.as_str()) && self.pipeline.producer(&key).is_some()
    }

    /// The processor that produces the derived stream under `key`.
    #[must_use]
    pub fn producer(&self, key: &str) -> Option<&Processor> {
        if !self.members.is_derived(key) {
            return None;
        }
        self.pipeline.producer(&Key::from(key))
    }

    /// The entity the derived stream under `key` is about, for a member of a
    /// per-entity output.
    #[must_use]
    pub fn entity(&self, key: &str) -> Option<&crate::values::Value> {
        self.members.derived_entity(key)
    }

    /// The streams and derived streams together, as a store.
    pub(crate) const fn members(&self) -> &Store {
        &self.members
    }

    /// The processors, in the order they are evaluated in.
    #[must_use]
    pub fn processors(&self) -> &[Processor] {
        self.pipeline.processors()
    }

    /// The metadata of the system itself.
    #[must_use]
    pub const fn metadata(&self) -> &Metadata {
        self.members.metadata()
    }

    /// The metadata of the system itself, to change.
    pub fn metadata_mut(&mut self) -> &mut Metadata {
        self.members.metadata_mut()
    }

    /// The metadata of the stream or derived stream under `key`. A derived
    /// stream keeps its metadata when it is evaluated again.
    #[must_use]
    pub fn member_metadata(&self, key: &str) -> Option<&Metadata> {
        self.members.member_metadata(key)
    }

    /// The metadata of the stream or derived stream under `key`, to change.
    pub fn member_metadata_mut(&mut self, key: &str) -> Option<&mut Metadata> {
        self.members.member_metadata_mut(key)
    }

    /// The schema of the stream under `key`, if it has one.
    #[must_use]
    pub fn schema(&self, key: &str) -> Option<&Schema> {
        self.members.schema(key)
    }

    /// The system cut to `range`: every stream and every
    /// derived stream sliced, keys, labels, metadata and processors kept.
    ///
    /// A derived stream is the whole system's, cut: what the full data says
    /// inside the window, such as a presence that began before it. That can
    /// differ from evaluating the processors over the cut streams alone, and
    /// a later change to the slice evaluates them over its own streams.
    #[must_use]
    pub fn slice(&self, range: impl RangeBounds<Timestamp>) -> Self {
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        Self {
            members: self.members.slice(bounds),
            pipeline: self.pipeline.clone(),
        }
    }

    /// Refuse to write into `key` if it is derived or a processor's output.
    pub(super) fn writable(&self, key: &Key) -> Result<(), UpdateError> {
        if self.pipeline.producer(key).is_some() || self.is_derived(key.as_str()) {
            return Err(UpdateError::Derived { key: key.clone() });
        }
        Ok(())
    }

    /// The output key of a processor that reads `key`, if any does.
    pub(super) fn reader_of(&self, key: &Key) -> Option<&Key> {
        self.pipeline.reader_of(key)
    }
}

/// Evaluate again the processors of `pipeline` at `indices`, in list order.
/// Each processor's members in `members` replace the ones it wrote before,
/// keeping their metadata. Returns the derived streams whose content changed.
///
/// With `updated`, the keys of the streams that were just changed, a processor
/// runs only if one of its inputs is among them or is a stream a processor
/// before it changed. The members of a per-entity output are
/// matched one by one.
///
/// On an error, `members` may be half updated: callers work on a copy.
pub(super) fn evaluate(
    pipeline: &Pipeline,
    indices: &[usize],
    members: &mut Store,
    updated: Option<&BTreeSet<Key>>,
) -> Result<Report, UpdateError> {
    let mut report = Report::default();

    for &index in indices {
        let processor = &pipeline.processors()[index];
        let output = processor.output();
        if let Some(updated) = updated {
            let moved = |key: &Key| updated.contains(key) || report.changed.contains(key);
            if !processor.inputs().into_iter().any(moved) {
                continue;
            }
        }
        report.evaluated.insert(output.clone());
        let failed = |error| UpdateError::Process {
            processor: output.clone(),
            error,
        };

        let mut fresh = processor.run(members).map_err(failed)?;

        let before: BTreeSet<Key> = members
            .keys()
            .filter(|key| writes(processor, key) && members.is_derived(key.as_str()))
            .cloned()
            .collect();
        let after: BTreeSet<Key> = fresh.keys().cloned().collect();
        if let Some(key) = after
            .iter()
            .find(|key| !before.contains(*key) && members.contains(key.as_str()))
        {
            return Err(UpdateError::Taken { key: key.clone() });
        }

        for key in before.difference(&after) {
            members.remove(key.as_str());
            report.changed.insert(key.clone());
        }
        for key in &after {
            let entity = fresh.derived_entity(key.as_str()).cloned();
            let sequence = fresh
                .remove(key.as_str())
                .expect("every key listed is held");
            if members.get(key.as_str()) != Some(&sequence) {
                report.changed.insert(key.clone());
            }

            let metadata = members.member_metadata(key.as_str()).cloned();
            members.insert_derived(key.clone(), sequence, entity);
            if let (Some(metadata), Some(kept)) =
                (metadata, members.member_metadata_mut(key.as_str()))
            {
                *kept = metadata;
            }
        }
    }

    Ok(report)
}
