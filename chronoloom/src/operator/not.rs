//! `Not`: the observed instants where the input is not active.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;
use crate::stream_system::StreamId;

use super::plan::Node;

#[derive(Debug, Clone)]
pub(super) struct Not {
    input: Box<Node>,
}

impl Not {
    pub(super) fn new(input: Node) -> Self {
        Self {
            input: Box::new(input),
        }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        Ok(self.input.batch(inputs)?.complement())
    }
}
