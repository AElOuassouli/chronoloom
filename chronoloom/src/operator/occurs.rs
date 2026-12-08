//! `Occurs`: `[t, t + 1)` for each matching point inside the observation time.

use std::collections::BTreeMap;

use crate::primitives::TimeIntervalEvent;
use crate::processing::{Pattern, ProcessError};
use crate::sequences::interval::normalization::normalize;
use crate::sequences::Sequence;
use crate::sequences::TimeIntervalSequence;

use super::reading::read;

#[derive(Debug, Clone)]
pub(super) struct Occurs {
    pattern: Pattern,
}

impl Occurs {
    pub(super) fn new(pattern: Pattern) -> Self {
        Self { pattern }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<String, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        let marks = read(&self.pattern, inputs)?;
        let spans = marks
            .points
            .iter()
            // An instant the observation time contains is below `i64::MAX`, so
            // `t + 1` holds.
            .filter(|(timestamp, matched)| {
                *matched
                    && marks
                        .observation_time
                        .is_some_and(|observed| observed.contains(*timestamp))
            })
            .map(|(timestamp, _)| TimeIntervalEvent::raw(*timestamp, *timestamp + 1))
            .collect();

        Ok(TimeIntervalSequence::from_parts(
            format!("occurs({})", self.pattern),
            normalize(spans),
            marks.observation_time,
        ))
    }
}
