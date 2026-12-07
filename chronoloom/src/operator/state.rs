//! `State`: a timeline stream, as it is, an open span included.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;

#[derive(Debug, Clone)]
pub(super) struct State {
    stream: String,
}

impl State {
    pub(super) fn new(stream: String) -> Self {
        Self { stream }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<String, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        match inputs.get(self.stream.as_str()) {
            Some(Sequence::Interval(timeline)) => Ok(timeline.clone()),
            Some(_) => Err(ProcessError::NotATimeline {
                stream: self.stream.clone(),
            }),
            None => Err(ProcessError::UnknownStream {
                stream: self.stream.clone(),
            }),
        }
    }
}
