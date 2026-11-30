//! `Or`: active where at least one input is.

use crate::processing::ProcessError;
use crate::sequences::TimeIntervalSequence;
use crate::store::Store;

use super::plan::Node;

#[derive(Debug, Clone)]
pub(super) struct Or {
    parts: Vec<Node>,
}

impl Or {
    pub(super) fn new(parts: Vec<Node>) -> Self {
        Self { parts }
    }

    pub(super) fn batch(&self, inputs: &Store) -> Result<TimeIntervalSequence, ProcessError> {
        let mut parts = self.parts.iter();
        let Some(first) = parts.next() else {
            // The identity of the union: active nowhere.
            return Ok(TimeIntervalSequence::new("⊥"));
        };

        let mut timeline = first.batch(inputs)?;
        for part in parts {
            timeline = timeline.union(&part.batch(inputs)?);
        }
        Ok(timeline)
    }
}
