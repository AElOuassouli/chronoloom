//! `While`: each sample holds until the next one, or until its timeout, within
//! the observation time.

use std::collections::BTreeMap;

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::processing::{Pattern, ProcessError};
use crate::sequences::interval::normalization::normalize;
use crate::sequences::Sequence;
use crate::sequences::{ObservationTime, TimeIntervalSequence};

use super::super::reading::read;

#[derive(Debug, Clone)]
pub(super) struct While {
    pattern: Pattern,
    timeout: Option<Timestamp>,
}

impl While {
    pub(super) const fn new(pattern: Pattern, timeout: Option<Timestamp>) -> Self {
        Self { pattern, timeout }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<String, Sequence>,
    ) -> Result<TimeIntervalSequence, ProcessError> {
        let marks = read(&self.pattern, inputs)?;
        let mut spans = Vec::new();
        let mut known = Vec::new();
        let Some(observed) = marks.observation_time else {
            return Ok(TimeIntervalSequence::from_parts(
                format!("while({})", self.pattern),
                Vec::new(),
                None,
            ));
        };
        let (observed_start, observed_end) = (observed.start(), observed.end());

        let first = marks
            .points
            .partition_point(|point| point.0 < observed_start);
        let last = marks.points.partition_point(|point| point.0 < observed_end);
        let samples = &marks.points[first..last];

        // Before the first sample of the observation time nothing is known.
        let mut index = 0;
        while index < samples.len() {
            // Of the points sharing an instant, the last recorded is the sample.
            let (timestamp, _) = samples[index];
            let mut last = index;
            while samples
                .get(last + 1)
                .is_some_and(|next| next.0 == timestamp)
            {
                last += 1;
            }

            // The sample holds until the next one, or until its timeout.
            let next = samples.get(last + 1).map_or(observed_end, |next| next.0);
            let until = self
                .timeout
                .map_or(next, |timeout| next.min(timestamp.saturating_add(timeout)));
            known.push(TimeIntervalEvent::raw(timestamp, until));
            if samples[last].1 {
                spans.push(TimeIntervalEvent::raw(timestamp, until));
            }
            index = last + 1;
        }

        Ok(TimeIntervalSequence::from_parts(
            format!("while({})", self.pattern),
            normalize(spans),
            // One span from the first sample to the last one's end: between a
            // timeout and the next sample the state reads inactive.
            ObservationTime::hull(None, &known),
        ))
    }
}
