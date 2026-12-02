//! The processor half of a stream system as it was before the processors left
//! it: the processors, their evaluation order, and the changes that evaluate
//! them again over the streams of a system, given as a map.

use std::collections::BTreeSet;

use crate::processing::ProcessError;
use crate::processor::{Processor, ProcessorId};
use crate::sequences::Extent;
use crate::sequences::Sequence;
use crate::stream_system::streams::{self, Streams};
use crate::stream_system::Update;
use crate::stream_system::{RecordError, StreamId};

use super::order::{affected, evaluate, evaluation_order, producer, readers, Processors};
use super::{Report, UpdateError};

/// The processors of a stream system, kept apart from its streams, which every
/// method takes as a map.
///
/// A processor's output is a derived stream: read-only, and evaluated again
/// whenever a stream it reads changes, then every processor that reads its
/// output, if that output changed. Its label is its formula written out, and
/// labels are unique among derived streams. Every change is all or nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Orchestration {
    /// The processors, by id.
    processors: Processors,
    /// The ids of the processors in evaluation order, each after the producers
    /// of what it reads, ties by id: computed from `processors` whenever it
    /// changes.
    order: Vec<ProcessorId>,
}

impl Orchestration {
    /// Record `update` into `streams`, then evaluate again the processors that
    /// read what it changed, directly or through the output of a processor
    /// that changed.
    pub(crate) fn update(
        &self,
        streams: &mut Streams,
        update: Update,
    ) -> Result<Report, UpdateError> {
        let ids: BTreeSet<StreamId> = update.chunks.iter().map(|(id, _)| id.clone()).collect();
        if let Some(id) = ids.iter().find(|id| self.is_derived(id.as_str())) {
            return Err(UpdateError::Derived { stream: id.clone() });
        }

        self.change(streams, Some(ids), |streams| {
            streams::record_update(streams, update)
        })
    }

    /// Add or replace the stream under `id`, then evaluate again the
    /// processors that read it.
    pub(crate) fn insert_stream(
        &self,
        streams: &mut Streams,
        id: StreamId,
        sequence: Sequence,
    ) -> Result<Report, UpdateError> {
        self.writable(&id)?;
        self.change(streams, Some(BTreeSet::from([id.clone()])), |streams| {
            streams.insert(id, sequence);
            Ok(())
        })
    }

    /// Take the stream under `id` out of `streams`, unless it is derived or
    /// read by a processor.
    pub(crate) fn remove_stream(
        &self,
        streams: &mut Streams,
        id: &str,
    ) -> Result<Option<Sequence>, UpdateError> {
        let id = StreamId::from(id);
        self.writable(&id)?;
        if let Some(by) = self.reader_of(id.as_str()) {
            let by = by.id().clone();
            return Err(UpdateError::Read { stream: id, by });
        }

        Ok(streams.remove(id.as_str()))
    }

    /// Add a processor under its id and evaluate its output.
    pub(crate) fn add_processor(
        &mut self,
        streams: &mut Streams,
        processor: Processor,
    ) -> Result<Report, UpdateError> {
        let id = processor.id().clone();
        let output = processor.output().clone();
        let cycle = |streams| UpdateError::Process {
            processor: id.clone(),
            error: ProcessError::Cycle { streams },
        };
        if processor.inputs().contains(&output) {
            return Err(cycle(vec![output]));
        }
        if self.processors.contains_key(&id) {
            return Err(UpdateError::ProcessorTaken { id });
        }
        if streams.contains_key(output.as_str()) || self.producer(output.as_str()).is_some() {
            return Err(UpdateError::Taken { stream: output });
        }
        let label = processor.recipe().to_string();
        if let Some(other) = self
            .processors
            .values()
            .find(|other| other.recipe().to_string() == label)
        {
            return Err(UpdateError::LabelTaken {
                label,
                by: other.id().clone(),
            });
        }

        let mut processors = self.processors.clone();
        processors.insert(id.clone(), processor);
        let order = evaluation_order(&processors).map_err(cycle)?;

        // Nothing reads the new output yet, so it is the only one to evaluate.
        let mut changed = streams.clone();
        let report = evaluate(&processors, &[id], &mut changed, None)?;

        *streams = changed;
        self.processors = processors;
        self.order = order;
        Ok(report)
    }

    /// Take the processor `id` out, and its derived stream with it.
    pub(crate) fn remove_processor(
        &mut self,
        streams: &mut Streams,
        id: &str,
    ) -> Result<Processor, UpdateError> {
        let processor = self
            .processors
            .get(id)
            .ok_or_else(|| UpdateError::UnknownProcessor { id: id.into() })?;
        let output = processor.output();
        if let Some(reader) = self.reader_of(output.as_str()) {
            return Err(UpdateError::Read {
                stream: output.clone(),
                by: reader.id().clone(),
            });
        }

        let processor = self
            .processors
            .remove(id)
            .expect("the processor was just found");
        self.order = evaluation_order(&self.processors)
            .expect("taking a processor out of an order without cycles leaves none");
        streams.remove(processor.output().as_str());
        Ok(processor)
    }

    /// Replace the attribute of the stream under `id`, unless it is derived.
    pub(crate) fn relabel(
        &self,
        streams: &mut Streams,
        id: &str,
        attribute: String,
    ) -> Result<(), UpdateError> {
        let id = StreamId::from(id);
        self.writable(&id)?;
        Ok(streams::relabel(streams, id.as_str(), attribute)?)
    }

    /// Narrow every stream but the derived ones to `extent`, then evaluate
    /// every processor again.
    pub(crate) fn observe(
        &self,
        streams: &mut Streams,
        extent: &Extent,
    ) -> Result<Report, UpdateError> {
        let derived: BTreeSet<StreamId> = self.derived(streams).cloned().collect();
        self.change(streams, None, |streams| {
            // Derived streams are left as they were, so that evaluating their
            // processors again compares the new outputs with the old ones.
            for (id, stream) in streams.iter_mut() {
                if derived.contains(id) {
                    continue;
                }
                match stream {
                    Sequence::TimePoint(points) => points.as_erased_mut().observe(extent),
                    Sequence::TimeInterval(timeline) => timeline.observe(extent),
                }
            }
            Ok(())
        })
    }

    /// The ids of the derived streams of `streams`, in id order.
    pub(crate) fn derived<'a>(
        &'a self,
        streams: &'a Streams,
    ) -> impl Iterator<Item = &'a StreamId> + 'a {
        streams.keys().filter(|id| self.is_derived(id.as_str()))
    }

    /// Whether `id` is a derived stream: the output of a processor.
    pub(crate) fn is_derived(&self, id: &str) -> bool {
        self.producer(id).is_some()
    }

    /// The processor that produces the derived stream under `id`.
    pub(crate) fn producer(&self, id: &str) -> Option<&Processor> {
        producer(&self.processors, id)
    }

    /// The processor `id`.
    pub(crate) fn processor(&self, id: &str) -> Option<&Processor> {
        self.processors.get(id)
    }

    /// The processors, in the order they are evaluated in: each after the
    /// processors whose outputs it reads, and otherwise by id.
    pub(crate) fn processors(&self) -> impl ExactSizeIterator<Item = &Processor> {
        self.order.iter().map(|id| &self.processors[id])
    }

    /// Apply `edit` to a copy of `streams`, evaluate the processors it
    /// affects (`None`: all of them), and keep the result only if both succeed.
    fn change(
        &self,
        streams: &mut Streams,
        changed: Option<BTreeSet<StreamId>>,
        edit: impl FnOnce(&mut Streams) -> Result<(), RecordError>,
    ) -> Result<Report, UpdateError> {
        let mut edited = streams.clone();
        edit(&mut edited)?;
        let ids = changed.as_ref().map_or_else(
            || self.order.clone(),
            |changed| affected(&self.processors, &self.order, changed),
        );
        let report = evaluate(&self.processors, &ids, &mut edited, changed.as_ref())?;

        *streams = edited;
        Ok(report)
    }

    /// Refuse to write into `id` if it is derived or a processor's output.
    fn writable(&self, id: &StreamId) -> Result<(), UpdateError> {
        if self.is_derived(id.as_str()) {
            return Err(UpdateError::Derived { stream: id.clone() });
        }
        Ok(())
    }

    /// A processor that reads `id`, the first by id, if any does.
    fn reader_of<'a>(&'a self, id: &'a str) -> Option<&'a Processor> {
        readers(&self.processors, id).next()
    }
}
