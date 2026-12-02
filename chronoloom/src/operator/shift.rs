//! `Shift`: the timeline of the inner node, moved and widened.

use std::collections::BTreeMap;

use crate::primitives::Timestamp;
use crate::processing::ProcessError;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;
use crate::stream_system::StreamId;

use super::plan::Node;

#[derive(Debug, Clone)]
pub(super) struct Shift {
    inner: Box<Node>,
    alpha: Timestamp,
    beta: Timestamp,
}

impl Shift {
    pub(super) fn new(inner: Node, alpha: Timestamp, beta: Timestamp) -> Self {
        Self {
            inner: Box::new(inner),
            alpha,
            beta,
        }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        Ok(self
            .inner
            .batch(inputs)?
            .transform_unbounded(self.alpha, self.beta))
    }
}
