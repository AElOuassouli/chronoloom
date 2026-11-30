//! Changing a stream system: recording, adding and removing streams and
//! processors, each all or nothing, with the derived streams it affects
//! evaluated again.

use std::collections::BTreeSet;

use crate::sequences::Extent;
use crate::store::{Key, RecordError, Sequence, Store};
use crate::values::Schema;

use crate::processing::Recipe;
use crate::processor::Processor;

use super::pipeline::{writes, Pipeline};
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
            pipeline: Pipeline::default(),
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
    /// unknown key, another shape or value type, a schema mismatch), and [`UpdateError::Process`]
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
    /// [`UpdateError::Derived`] if `key` is a derived stream, the output of a
    /// processor or a key under its per-entity output, and [`UpdateError::Process`] if a processor that reads it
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
        if let Some(by) = self.reader_of(&key) {
            return Err(UpdateError::Read {
                key,
                by: by.clone(),
            });
        }

        Ok(self.members.remove(key.as_str()))
    }

    /// Add a processor at the end of the list and evaluate its output.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Process`] with [`ProcessError::Cycle`] if it reads its
    /// own output (or, for a per-entity output, a member under it): a stream
    /// is never rewritten in place, so cleaning one is a processor writing a
    /// new derived stream. [`UpdateError::Taken`] if its output key is already
    /// a stream, a derived stream or another processor's output, if it lies
    /// under the per-entity output of another processor, or if it is a
    /// per-entity output over keys the system already holds, and
    /// [`UpdateError::Process`] if it fails: it reads a key the system does
    /// not hold, or a member of another shape or value type than its formula
    /// or its declarations say. Nothing changes in any case.
    ///
    /// [`ProcessError::Cycle`]: crate::processing::ProcessError::Cycle
    pub fn add_processor(&mut self, processor: Processor) -> Result<Report, UpdateError> {
        let output = processor.output().clone();
        let under = matches!(processor.recipe(), Recipe::PerEntity { .. })
            && self.members.keys().any(|key| writes(&processor, key));
        let mut pipeline = self.pipeline.clone();
        pipeline.push(processor)?;
        if self.members.contains(output.as_str()) || under {
            return Err(UpdateError::Taken { key: output });
        }

        // Nothing reads the new output yet, so it is the only one to evaluate.
        let mut members = self.members.clone();
        let last = pipeline.processors().len() - 1;
        let report = evaluate(&pipeline, &[last], &mut members, None)?;

        self.members = members;
        self.pipeline = pipeline;
        Ok(report)
    }

    /// Take the processor producing `output` out of the list, and its derived
    /// streams with it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::UnknownProcessor`] if no processor produces `output`,
    /// and [`UpdateError::Read`] if another processor reads what it produces.
    /// Nothing changes in either case.
    pub fn remove_processor(&mut self, output: &str) -> Result<Processor, UpdateError> {
        let mut pipeline = self.pipeline.clone();
        let processor = pipeline.remove(output)?;
        let written: Vec<Key> = self
            .members
            .keys()
            .filter(|key| writes(&processor, key) && self.members.is_derived(key.as_str()))
            .cloned()
            .collect();
        for key in &written {
            self.members.remove(key.as_str());
        }
        self.pipeline = pipeline;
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

    /// Give the stream under `key` a schema, which its records and every later
    /// update must fit.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Derived`] for a derived stream, and
    /// [`UpdateError::Record`] if the stream is not of record values or holds
    /// one that does not have the shape.
    pub fn set_schema(&mut self, key: &str, schema: Schema) -> Result<(), UpdateError> {
        let key = Key::from(key);
        self.writable(&key)?;
        Ok(self.members.set_schema(key.as_str(), schema)?)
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
        let indices = changed.as_ref().map_or_else(
            || (0..self.pipeline.processors().len()).collect(),
            |changed| self.pipeline.affected(changed),
        );
        let report = evaluate(&self.pipeline, &indices, &mut members, changed.as_ref())?;

        self.members = members;
        Ok(report)
    }
}
