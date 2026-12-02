//! `State`: a timeline stream, as it is, an open span included.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;
use crate::stream_system::StreamId;

#[derive(Debug, Clone)]
pub(super) struct State {
    stream: StreamId,
}

impl State {
    pub(super) fn new(stream: StreamId) -> Self {
        Self { stream }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        match inputs.get(self.stream.as_str()) {
            Some(Sequence::TimeInterval(timeline)) => Ok(timeline.clone()),
            Some(Sequence::TimePoint(_)) => Err(ProcessError::NotATimeline {
                stream: self.stream.clone(),
            }),
            None => Err(ProcessError::UnknownStream {
                stream: self.stream.clone(),
            }),
        }
    }
}
