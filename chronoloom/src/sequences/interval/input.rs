//! Adding a batch of spans, starts and ends to a timeline in time order, all
//! or nothing.

use crate::primitives::{IntervalError, TimeIntervalEvent, Timestamp};

use super::TimeIntervalSequence;

/// One piece of data for a timeline: a whole span, or a start or an end as it
/// happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineInput {
    Span(TimeIntervalEvent<()>),
    Start(Timestamp),
    End(Timestamp),
}

impl TimelineInput {
    /// Where the input goes in time order: by instant (a span by its start),
    /// and at one instant an end before a span before a start, so an end and a
    /// start at one instant re-open the span, and a span starting where an
    /// open span ends follows it.
    fn order(&self) -> (Timestamp, u8) {
        match self {
            Self::End(at) => (*at, 0),
            Self::Span(span) => (span.start(), 1),
            Self::Start(at) => (*at, 2),
        }
    }
}

/// Put `inputs` in the time order they are applied in. Stable, so inputs at
/// one instant and of one kind keep their order.
pub(crate) fn sort_inputs(inputs: &mut [TimelineInput]) {
    inputs.sort_by_key(TimelineInput::order);
}

impl TimeIntervalSequence {
    /// Add one input, refusing it as [`insert`], [`start_at`] or [`end_at`]
    /// would.
    ///
    /// [`end_at`]: TimeIntervalSequence::end_at
    /// [`insert`]: TimeIntervalSequence::insert
    /// [`start_at`]: TimeIntervalSequence::start_at
    fn add(&mut self, input: TimelineInput) -> Result<(), IntervalError> {
        match input {
            TimelineInput::Span(span) => self.insert(span),
            TimelineInput::Start(at) => self.start_at(at),
            TimelineInput::End(at) => self.end_at(at),
        }
    }

    /// The first refusal that adding `inputs`, already in time order, would
    /// meet, without changing the timeline.
    ///
    /// Every input applies at or after the earliest instant `from`, and can only
    /// reach the spans that end at or after it: a span merges with the spans
    /// ending at or after its start, and a start or an end reads only the last
    /// span. So the inputs are tried on a copy of those spans alone.
    pub(crate) fn check_inputs(&self, inputs: &[TimelineInput]) -> Result<(), IntervalError> {
        let Some(first) = inputs.first() else {
            return Ok(());
        };
        let from = first.order().0;
        let reached = self.spans.partition_point(|span| span.end() < from);

        let mut tail = Self::from_parts(
            self.attribute.clone(),
            self.transformation,
            self.spans[reached..].to_vec(),
            self.observed.clone(),
        );
        tail.open_start = self.open_start;
        inputs.iter().try_for_each(|input| tail.add(*input))
    }

    /// Add `inputs`, already in time order and accepted by [`check_inputs`].
    ///
    /// # Panics
    ///
    /// If an input is refused, which [`check_inputs`] rules out.
    ///
    /// [`check_inputs`]: TimeIntervalSequence::check_inputs
    pub(crate) fn add_inputs(&mut self, inputs: Vec<TimelineInput>) {
        for input in inputs {
            self.add(input)
                .expect("the inputs were checked before anything was recorded");
        }
    }
}
