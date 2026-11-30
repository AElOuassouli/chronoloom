//! `State`: a timeline member, as it is.

use crate::processing::ProcessError;
use crate::sequences::TimeIntervalSequence;
use crate::store::{Key, Sequence, Store};

#[derive(Debug, Clone)]
pub(super) struct State {
    key: Key,
}

impl State {
    pub(super) fn new(key: Key) -> Self {
        Self { key }
    }

    pub(super) fn batch(&self, inputs: &Store) -> Result<TimeIntervalSequence, ProcessError> {
        match inputs.get(self.key.as_str()) {
            Some(Sequence::TimeInterval(timeline)) => Ok(timeline.clone()),
            Some(Sequence::TimePoint(_)) => Err(ProcessError::NotATimeline {
                key: self.key.clone(),
            }),
            None => Err(ProcessError::UnknownKey {
                key: self.key.clone(),
            }),
        }
    }
}
