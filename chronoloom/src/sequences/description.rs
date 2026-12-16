//! A sequence without its data: what it is, not what it holds.

use crate::primitives::DType;
use crate::sequences::{ObservationTime, Sequence, TimeIntervalSequence, TimePointSequence, Unit};

/// A sequence without its data: its label, the [`DType`] of its points
/// (`None` for an interval sequence), its [`Unit`] and its observation time.
///
/// It is the configuration of a sequence, kept apart from the events and
/// spans it holds: [`Sequence::description`] reads it off a sequence, and
/// [`Sequence::from_description`] builds an empty sequence from it, of that
/// dtype or an interval sequence, with the label and the unit, observed over the
/// observation time. Behind the `serde` feature it is saved and loaded as
/// the `configuration` module describes; the data does not go with it.
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::{DType, ObservationTime, SequenceDescription, Unit};
/// use chronoloom::{Sequence, TimePointSequence};
///
/// let mut latency = TimePointSequence::from_events("latency", vec![TimePointEvent::new(4, 12.5_f64)]);
/// latency.set_unit(Some(Unit::Milliseconds));
/// let latency = Sequence::from(latency).with_observation_time(ObservationTime::new(0, 10)?);
///
/// let description = latency.description();
/// assert_eq!(description.label(), "latency");
/// assert_eq!(description.dtype(), Some(DType::Float));
/// assert_eq!(description.unit(), Some(Unit::Milliseconds));
///
/// let empty = Sequence::from_description(&description);
/// assert!(empty.is_empty());
/// assert_eq!(empty.description(), description);
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceDescription {
    label: String,
    dtype: Option<DType>,
    unit: Option<Unit>,
    observation_time: Option<ObservationTime>,
}

impl SequenceDescription {
    /// The description of a sequence labelled `label`, of points of `dtype`
    /// or an interval sequence when it is `None`, in `unit`, observed over
    /// `observation_time` (`None`: over no instant).
    #[must_use]
    pub fn new(
        label: impl Into<String>,
        dtype: Option<DType>,
        unit: Option<Unit>,
        observation_time: Option<ObservationTime>,
    ) -> Self {
        Self {
            label: label.into(),
            dtype,
            unit,
            observation_time,
        }
    }

    /// The label of the sequence, its identity.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The dtype of the values of the points, `None` for an interval sequence.
    #[must_use]
    pub const fn dtype(&self) -> Option<DType> {
        self.dtype
    }

    /// The unit the sequence names, `None` when it does not say.
    #[must_use]
    pub const fn unit(&self) -> Option<Unit> {
        self.unit
    }

    /// The instants the sequence is observed over, `None` for no instant.
    #[must_use]
    pub const fn observation_time(&self) -> Option<ObservationTime> {
        self.observation_time
    }
}

/// An empty sequence of the dtype `$dtype` (an interval sequence for `None`) labelled
/// `$label`, over the listed dtypes.
macro_rules! empty_sequence_with {
    ([$dtype:expr, $label:expr] $($variant:ident($type:ty),)*) => {
        match $dtype {
            $(Some(DType::$variant) => Sequence::$variant(TimePointSequence::<$type>::new($label)),)*
            None => Sequence::Interval(TimeIntervalSequence::new($label)),
        }
    };
}

impl Sequence {
    /// This sequence without its data: its label, dtype, unit and
    /// observation time.
    #[must_use]
    pub fn description(&self) -> SequenceDescription {
        SequenceDescription::new(
            self.label(),
            self.dtype(),
            self.unit(),
            self.observation_time(),
        )
    }

    /// An empty sequence as `description` describes it: points of its dtype,
    /// or an interval sequence, with its label and unit, observed over its observation
    /// time.
    #[must_use]
    pub fn from_description(description: &SequenceDescription) -> Self {
        let label = description.label().to_owned();
        let mut sequence =
            crate::sequences::dtypes!(empty_sequence_with, description.dtype(), label);
        sequence.set_unit(description.unit());
        match description.observation_time() {
            Some(observation_time) => sequence.with_observation_time(observation_time),
            None => sequence,
        }
    }
}
