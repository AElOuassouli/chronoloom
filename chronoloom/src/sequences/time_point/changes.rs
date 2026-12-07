//! The points of a sequence where its value changes.

use crate::primitives::TimePointEvent;

use super::TimePointSequence;

impl<T: Clone + PartialEq> TimePointSequence<T> {
    /// The sequence without the points equal to the sample before them, the
    /// first sample of each run of the extent kept.
    ///
    /// Of the points sharing an instant, only the last recorded is a sample:
    /// the others are dropped. The label, the extent and the unit are kept.
    pub(crate) fn changes(&self) -> Self {
        let events: Vec<&TimePointEvent<T>> = self.iter().collect();
        let mut kept = Vec::new();
        let mut cursor = 0;

        for run in self.observed().as_slice() {
            let (run_start, run_end) = run.bounds();
            while cursor < events.len() && events[cursor].timestamp() < run_start {
                cursor += 1;
            }

            let mut previous: Option<&T> = None;
            while cursor < events.len() && events[cursor].timestamp() < run_end {
                let event = events[cursor];
                cursor += 1;
                // Of the points sharing an instant, the last recorded is the sample.
                let is_sample = events
                    .get(cursor)
                    .is_none_or(|next| next.timestamp() != event.timestamp());
                if !is_sample {
                    continue;
                }
                if previous != Some(event.value()) {
                    kept.push(event.clone());
                }
                previous = Some(event.value());
            }
        }

        Self {
            unit: self.unit,
            ..Self::from_parts(self.label.clone(), kept, self.observed().clone())
        }
    }
}
