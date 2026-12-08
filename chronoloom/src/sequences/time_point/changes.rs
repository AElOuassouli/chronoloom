//! The points of a sequence where its value changes.

use crate::primitives::TimePointEvent;

use super::TimePointSequence;

impl<T: Clone + PartialEq> TimePointSequence<T> {
    /// The sequence without the points equal to the sample before them, the
    /// first sample of the observation time kept.
    ///
    /// Of the points sharing an instant, only the last recorded is a sample:
    /// the others are dropped. The label, the observation time and the unit are kept.
    pub(crate) fn changes(&self) -> Self {
        let events: Vec<&TimePointEvent<T>> = self.iter().collect();
        let mut kept = Vec::new();
        let mut previous: Option<&T> = None;

        for (index, event) in events.iter().enumerate() {
            if !self.is_observed(event.timestamp()) {
                continue;
            }
            // Of the points sharing an instant, the last recorded is the sample.
            let is_sample = events
                .get(index + 1)
                .is_none_or(|next| next.timestamp() != event.timestamp());
            if !is_sample {
                continue;
            }
            if previous != Some(event.value()) {
                kept.push((*event).clone());
            }
            previous = Some(event.value());
        }

        Self {
            unit: self.unit,
            ..Self::from_parts(self.label.clone(), kept, self.observation_time)
        }
    }
}
