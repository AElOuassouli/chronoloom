//! `Or`: active where at least one input is.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;
use crate::stream_system::StreamId;

use super::plan::Node;

#[derive(Debug, Clone)]
pub(super) struct Or {
    parts: Vec<Node>,
}

impl Or {
    pub(super) fn new(parts: Vec<Node>) -> Self {
        Self { parts }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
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
