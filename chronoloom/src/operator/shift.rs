//! `Shift`: the timeline of the inner node, moved and widened.

use crate::primitives::Timestamp;
use crate::processing::ProcessError;
use crate::sequences::TimeIntervalSequence;
use crate::store::Store;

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

    pub(super) fn batch(&self, inputs: &Store) -> Result<TimeIntervalSequence, ProcessError> {
        Ok(self
            .inner
            .batch(inputs)?
            .transform_unbounded(self.alpha, self.beta))
    }
}
