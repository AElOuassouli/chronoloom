//! Giving a sequence a drawn observation time, `None` included.
#![allow(dead_code, reason = "each test file uses some of these")]

use chronoloom::{ObservationTime, TimeIntervalSequence, TimePointSequence};

/// Setting or narrowing the observation time of a sequence to a drawn one,
/// `None` included, which leaves the sequence observed over no instant and so
/// empty, with its label and unit.
pub trait ObservedOver: Sized {
    /// The sequence emptied, its label and unit kept.
    fn emptied(&self) -> Self;

    /// The sequence observed over `observation_time` instead.
    fn with_observed_over(self, observation_time: Option<ObservationTime>) -> Self;

    /// The sequence narrowed to its overlap with `observation_time`.
    fn narrow_to(&mut self, observation_time: Option<ObservationTime>);
}

impl ObservedOver for TimeIntervalSequence {
    fn emptied(&self) -> Self {
        let mut emptied = Self::new(self.label());
        emptied.set_unit(self.unit());
        emptied
    }

    fn with_observed_over(self, observation_time: Option<ObservationTime>) -> Self {
        match observation_time {
            Some(observation_time) => self.with_observation_time(observation_time),
            None => self.emptied(),
        }
    }

    fn narrow_to(&mut self, observation_time: Option<ObservationTime>) {
        match observation_time {
            Some(observation_time) => self.observe(&observation_time),
            None => *self = self.emptied(),
        }
    }
}

impl<T> ObservedOver for TimePointSequence<T> {
    fn emptied(&self) -> Self {
        let mut emptied = Self::new(self.label());
        emptied.set_unit(self.unit());
        emptied
    }

    fn with_observed_over(self, observation_time: Option<ObservationTime>) -> Self {
        match observation_time {
            Some(observation_time) => self.with_observation_time(observation_time),
            None => self.emptied(),
        }
    }

    fn narrow_to(&mut self, observation_time: Option<ObservationTime>) {
        match observation_time {
            Some(observation_time) => self.observe(&observation_time),
            None => *self = self.emptied(),
        }
    }
}
