//! `State`: a timeline stream, as it is, closed.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::TimeIntervalSequence;
use crate::store::{Sequence, StreamId};

#[derive(Debug, Clone)]
pub(super) struct State {
    key: StreamId,
}

impl State {
    pub(super) fn new(key: StreamId) -> Self {
        Self { key }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        match inputs.get(self.key.as_str()) {
            Some(Sequence::TimeInterval(timeline)) => Ok(timeline.clone().into_closed()),
            Some(Sequence::TimePoint(_)) => Err(ProcessError::NotATimeline {
                key: self.key.clone(),
            }),
            None => Err(ProcessError::UnknownKey {
                key: self.key.clone(),
            }),
        }
    }
}
