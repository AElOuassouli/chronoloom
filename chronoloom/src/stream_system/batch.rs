//! Changing a stream system: recording, adding and removing streams and
//! processors, each all or nothing, with the derived streams it affects
//! evaluated again.

use std::collections::{BTreeMap, BTreeSet};

use crate::processing::ProcessError;
use crate::sequences::Extent;
use crate::store::{Key, RecordError, Sequence, Store};

use crate::processor::Processor;

use super::order::{affected, evaluation_order};
use super::shared::evaluate;
use super::{Report, StreamSystem, Update, UpdateError};

impl Default for StreamSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamSystem {
    /// An empty system.
    #[must_use]
    pub fn new() -> Self {
        Self {
            members: Store::new(),
            processors: BTreeMap::new(),
            order: Vec::new(),
        }
    }

    /// Record `update` into the streams, then evaluate again the processors
    /// that read what it changed, directly or through the output of a
    /// processor that changed.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if it records into
    /// a derived stream, [`UpdateError::Record`] if recording fails (an
    /// unknown key, another shape or value type), and [`UpdateError::Process`]
    /// if a processor it affects fails. Nothing changes in any case.
    pub fn update(&mut self, update: Update) -> Result<Report, UpdateError> {
        let keys: BTreeSet<Key> = update.chunks.iter().map(|(key, _)| key.clone()).collect();
        if let Some(key) = keys.iter().find(|key| self.is_derived(key.as_str())) {
            return Err(UpdateError::Derived { key: key.clone() });
        }

        self.change(Some(keys), |members| members.record_update(update))
    }

    /// Add or replace the stream under `key`, then evaluate again the
    /// processors that read it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if `key` is a derived stream or the output of a
    /// processor, and [`UpdateError::Process`] if a processor that reads it
    /// fails over the new stream (another shape or value type, say). Nothing
    /// changes in any case.
    pub fn insert_stream(
        &mut self,
        key: impl Into<Key>,
        sequence: impl Into<Sequence>,
    ) -> Result<Report, UpdateError> {
        let key = key.into();
        self.writable(&key)?;

        let sequence = sequence.into();
        self.change(Some(BTreeSet::from([key.clone()])), |members| {
            members.insert(key, sequence);
            Ok(())
        })
    }

    /// Take the stream under `key` out of the system.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] if `key` is a derived stream, and
    /// [`UpdateError::Read`] if a processor reads it. Nothing changes in either case.
    pub fn remove_stream(&mut self, key: &str) -> Result<Option<Sequence>, UpdateError> {
        let key = Key::from(key);
        self.writable(&key)?;
        if let Some(by) = self.reader_of(key.as_str()) {
            let by = by.id().clone();
            return Err(UpdateError::Read { key, by });
        }

        Ok(self.members.remove(key.as_str()))
    }

    /// Add a processor under its id and evaluate its output.
    ///
    /// It takes its place in the evaluation order from what it reads, not
    /// from when it was added: after the processors whose outputs it reads,
    /// and otherwise by id.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Process`] with [`ProcessError::Cycle`] if it reads its
    /// own output: a stream is never rewritten in place, so cleaning one is a
    /// processor writing a new derived stream. [`UpdateError::ProcessorTaken`]
    /// if the system holds a processor with its id, [`UpdateError::Taken`] if
    /// its output key is already a stream, a derived stream or another
    /// processor's output, [`UpdateError::LabelTaken`] if another processor has
    /// the same formula, so its label is taken, and [`UpdateError::Process`] if
    /// it fails: it reads a key the system does not hold, or a member of
    /// another shape or value type than its formula or its declarations say.
    /// Nothing changes in any case.
    pub fn add_processor(&mut self, processor: Processor) -> Result<Report, UpdateError> {
        let id = processor.id().clone();
        let output = processor.output().clone();
        let cycle = |keys| UpdateError::Process {
            processor: id.clone(),
            error: ProcessError::Cycle { keys },
        };
        if processor.inputs().contains(&output) {
            return Err(cycle(vec![output]));
        }
        if self.processors.contains_key(&id) {
            return Err(UpdateError::ProcessorTaken { id });
        }
        if self.members.contains(output.as_str()) || self.producer(output.as_str()).is_some() {
            return Err(UpdateError::Taken { key: output });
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
        let mut members = self.members.clone();
        let report = evaluate(&processors, &[id], &mut members, None)?;

        self.members = members;
        self.processors = processors;
        self.order = order;
        Ok(report)
    }

    /// Take the processor `id` out of the system, and its derived stream with
    /// it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::UnknownProcessor`] if the system holds no processor
    /// `id`, and [`UpdateError::Read`] if another processor reads its output.
    /// Nothing changes in either case.
    pub fn remove_processor(&mut self, id: &str) -> Result<Processor, UpdateError> {
        let processor = self
            .processors
            .get(id)
            .ok_or_else(|| UpdateError::UnknownProcessor { id: id.into() })?;
        let output = processor.output();
        if let Some(reader) = self.reader_of(output.as_str()) {
            return Err(UpdateError::Read {
                key: output.clone(),
                by: reader.id().clone(),
            });
        }

        let processor = self
            .processors
            .remove(id)
            .expect("the processor was just found");
        self.order = evaluation_order(&self.processors)
            .expect("taking a processor out of an order without cycles leaves none");
        self.members.remove(processor.output().as_str());
        Ok(processor)
    }

    /// Replace the attribute of the stream under `key`, keeping its data.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] for a derived stream, whose label is its
    /// formula, and [`UpdateError::Record`] for an unknown key.
    pub fn relabel(&mut self, key: &str, attribute: impl Into<String>) -> Result<(), UpdateError> {
        let key = Key::from(key);
        self.writable(&key)?;
        Ok(self.members.relabel(key.as_str(), attribute)?)
    }

    /// Narrow every stream to `extent`, then evaluate every processor again.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Process`] if a processor fails. Nothing changes then.
    pub fn observe(&mut self, extent: &Extent) -> Result<Report, UpdateError> {
        self.change(None, |members| {
            members.observe(extent);
            Ok(())
        })
    }

    /// Apply `edit` to a copy of the members, evaluate the processors it
    /// affects (`None`: all of them), and keep the result only if both succeed.
    fn change(
        &mut self,
        changed: Option<BTreeSet<Key>>,
        edit: impl FnOnce(&mut Store) -> Result<(), RecordError>,
    ) -> Result<Report, UpdateError> {
        let mut members = self.members.clone();
        edit(&mut members)?;
        let ids = changed.as_ref().map_or_else(
            || self.order.clone(),
            |changed| affected(&self.processors, &self.order, changed),
        );
        let report = evaluate(&self.processors, &ids, &mut members, changed.as_ref())?;

        self.members = members;
        Ok(report)
    }
}
