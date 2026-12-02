//! One stream of a system: either shape of sequence.

use crate::sequences::attribute::Attribute;
use crate::sequences::extent::Extent;
use crate::sequences::{TimeIntervalSequence, TimePointSequence};

use super::any_point_sequence::AnyPointSequence;
use super::kind::Kind;
use super::point_value::PointValue;

/// A sequence of either shape, as a [`StreamSystem`] holds it.
///
/// Anything that converts into one can be inserted into a stream system directly, so
/// this is mostly met when reading one back: matching on it says which
/// shape a stream is.
///
/// ```
/// use chronoloom::primitives::TimeIntervalEvent;
/// use chronoloom::sequences::TimeIntervalSequence;
/// use chronoloom::Sequence;
///
/// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10)?]);
///
/// match Sequence::from(up) {
///     Sequence::TimePoint(points) => unreachable!("{} holds points", points.label()),
///     Sequence::TimeInterval(timeline) => assert_eq!(timeline.label(), "up"),
/// }
/// # Ok::<(), chronoloom::primitives::IntervalError>(())
/// ```
///
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq)]
pub enum Sequence {
    /// Many observations over time, each carrying its own value.
    TimePoint(AnyPointSequence),
    /// One state over time, as the spans during which it was active.
    TimeInterval(TimeIntervalSequence),
}

impl Sequence {
    /// The attribute the sequence corresponds to.
    ///
    /// For a timeline this is the whole description, its [`transformation`]
    /// included: `A` shifted by `[1, 2]` corresponds to `A[1, 2]`, not to `A`.
    ///
    /// [`transformation`]: TimeIntervalSequence::transformation
    #[must_use]
    pub fn attribute(&self) -> Attribute {
        match self {
            Self::TimePoint(points) => points.attribute().clone(),
            Self::TimeInterval(timeline) => timeline.folded_attribute(),
        }
    }

    /// Replace the attribute with `label`, keeping the data. A timeline's
    /// transformation is reset.
    pub(crate) fn set_label(&mut self, label: String) {
        match self {
            Self::TimePoint(points) => points.set_attribute(label),
            Self::TimeInterval(timeline) => timeline.set_attribute(label),
        }
    }

    /// The instants the sequence was observed over.
    #[must_use]
    pub fn observed(&self) -> &Extent {
        match self {
            Self::TimePoint(points) => points.observed(),
            Self::TimeInterval(timeline) => timeline.observed(),
        }
    }

    /// The sequence's [`attribute`] written out.
    ///
    /// [`attribute`]: Sequence::attribute
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::TimePoint(points) => points.label(),
            Self::TimeInterval(timeline) => timeline.label(),
        }
    }

    /// How many events a point sequence holds, or how many spans a timeline
    /// holds after merging.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::TimePoint(points) => points.len(),
            Self::TimeInterval(timeline) => timeline.len(),
        }
    }

    /// Whether the sequence holds nothing at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The [`Kind`] of the values a point sequence's events carry, `None` for a
    /// timeline, whose spans carry no value.
    ///
    /// ```
    /// use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
    /// use chronoloom::sequences::{Kind, TimeIntervalSequence, TimePointSequence};
    /// use chronoloom::Sequence;
    ///
    /// let log = TimePointSequence::from_events("log", vec![
    ///     TimePointEvent::new(10, String::from("boot")),
    /// ]);
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10)?]);
    ///
    /// assert_eq!(Sequence::from(log).kind(), Some(Kind::Text));
    /// assert_eq!(Sequence::from(up).kind(), None);
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    #[must_use]
    pub const fn kind(&self) -> Option<Kind> {
        match self {
            Self::TimePoint(points) => Some(points.kind()),
            Self::TimeInterval(_) => None,
        }
    }

    /// The point sequence, if this is one and its events carry values of type
    /// `T`.
    ///
    /// `T` is a [`PointValue`] type, so asking for a type no point sequence
    /// can carry does not compile, rather than returning `None`:
    ///
    /// ```compile_fail
    /// use chronoloom::{Sequence, TimePointSequence};
    ///
    /// let sequence = Sequence::from(TimePointSequence::<i64>::new("count"));
    /// let _ = sequence.as_time_point::<u8>();
    /// ```
    #[must_use]
    pub fn as_time_point<T: PointValue>(&self) -> Option<&TimePointSequence<T>> {
        match self {
            Self::TimePoint(points) => points.downcast_ref(),
            Self::TimeInterval(_) => None,
        }
    }

    /// The timeline, if this is one.
    #[must_use]
    pub const fn as_time_interval(&self) -> Option<&TimeIntervalSequence> {
        match self {
            Self::TimePoint(_) => None,
            Self::TimeInterval(timeline) => Some(timeline),
        }
    }
}

impl<T: PointValue> From<TimePointSequence<T>> for Sequence {
    fn from(sequence: TimePointSequence<T>) -> Self {
        Self::TimePoint(sequence.into())
    }
}

impl From<AnyPointSequence> for Sequence {
    fn from(sequence: AnyPointSequence) -> Self {
        Self::TimePoint(sequence)
    }
}

impl From<TimeIntervalSequence> for Sequence {
    fn from(sequence: TimeIntervalSequence) -> Self {
        Self::TimeInterval(sequence)
    }
}
