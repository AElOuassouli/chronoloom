//! One stream of a system: a point sequence of any dtype, or an interval sequence.

use crate::sequences::observation_time::ObservationTime;
use crate::sequences::{Holds, TimeIntervalSequence, TimePointSequence, Unit};

use crate::primitives::PointValue;

/// Declare [`Sequence`], one variant per listed dtype and one for an interval sequence,
/// with its `dtype`.
macro_rules! sequence_with {
    ([$(#[$meta:meta])*] $($variant:ident($value:ty),)*) => {
        $(#[$meta])*
        pub enum Sequence {
            $(
                #[doc = concat!("Many observations over time, each carrying its own `",
                    stringify!($value), "` value.")]
                $variant(TimePointSequence<$value>),
            )*
            /// One state over time, as the spans during which it was active.
            Interval(TimeIntervalSequence),
        }

        impl Sequence {
            /// The [`DType`](crate::primitives::DType) of the values a point
            /// sequence's events carry, `None` for an interval sequence, whose spans
            /// carry no value.
            ///
            /// ```
            /// use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
            /// use chronoloom::sequences::{DType, TimeIntervalSequence, TimePointSequence};
            /// use chronoloom::Sequence;
            ///
            /// let log = TimePointSequence::from_events("log", vec![
            ///     TimePointEvent::new(10, String::from("boot")),
            /// ]);
            /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10)?]);
            ///
            /// assert_eq!(Sequence::from(log).dtype(), Some(DType::Text));
            /// assert_eq!(Sequence::from(up).dtype(), None);
            /// # Ok::<(), chronoloom::primitives::IntervalError>(())
            /// ```
            #[must_use]
            pub const fn dtype(&self) -> Option<crate::primitives::DType> {
                match self {
                    $(Self::$variant(_) => Some(crate::primitives::DType::$variant),)*
                    Self::Interval(_) => None,
                }
            }
        }
    };
}

crate::sequences::dtypes!(
    sequence_with,
    /// A point sequence of any dtype, or an interval sequence, as a [`StreamSystem`]
    /// holds it.
    ///
    /// Each point variant is named after the [`DType`] of the values its
    /// events carry, so a [`StreamSystem`] holds `f64` readings beside
    /// `String` log lines: each sequence keeps its own value type, and the
    /// type is checked when the sequence is read back with [`as_time_point`]
    /// or [`into_time_point`]. Anything that does not depend on the value
    /// type (the label, the [`Unit`], the number of events) can be read
    /// without knowing it, and [`dtype`] names the value type as data.
    ///
    /// Anything that converts into one can be inserted into a stream system
    /// directly, so this is mostly met when reading one back: matching on it
    /// says which shape, and which dtype, a stream is.
    ///
    /// ```
    /// use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
    /// use chronoloom::sequences::{TimeIntervalSequence, TimePointSequence};
    /// use chronoloom::Sequence;
    ///
    /// let up = TimeIntervalSequence::from_spans("up", vec![TimeIntervalEvent::span(0, 10)?]);
    /// match Sequence::from(up) {
    ///     Sequence::Interval(timeline) => assert_eq!(timeline.label(), "up"),
    ///     other => unreachable!("{} holds points", other.label()),
    /// }
    ///
    /// let temperature = Sequence::from(TimePointSequence::from_events("temperature", vec![
    ///     TimePointEvent::new(10, 21.5_f64),
    /// ]));
    /// assert!(matches!(temperature, Sequence::Float(_)));
    /// assert!(temperature.as_time_point::<String>().is_none());
    /// assert_eq!(temperature.as_time_point::<f64>().map(|s| s.len()), Some(1));
    /// # Ok::<(), chronoloom::primitives::IntervalError>(())
    /// ```
    ///
    /// There is deliberately no public mutable access to the sequence inside.
    /// Events reach a sequence inside a stream system through
    /// [`StreamSystem::record_batch`] instead, and its label changes through [`StreamSystem::relabel`].
    ///
    /// Two sequences are equal when they are the same variant and the
    /// sequences inside are equal: sequences of different dtypes are never
    /// equal, even when both are empty. Only `PartialEq`: an `f64` reading of
    /// `NaN` equals nothing, so a sequence holding one is not equal even to
    /// itself, nor a [`StreamSystem`] holding that sequence.
    ///
    /// [`as_time_point`]: Sequence::as_time_point
    /// [`DType`]: crate::primitives::DType
    /// [`dtype`]: Sequence::dtype
    /// [`into_time_point`]: Sequence::into_time_point
    /// [`StreamSystem`]: crate::StreamSystem
    /// [`StreamSystem::relabel`]: crate::StreamSystem::relabel
    /// [`StreamSystem::record_batch`]: crate::StreamSystem::record_batch
    #[derive(Debug, Clone, PartialEq)]
);

/// The `match` of [`match_sequence`] over the listed dtypes.
macro_rules! match_sequence_with {
    (
        [$value:expr, $points:pat => $on_points:expr, $timeline:pat => $on_timeline:expr]
        $($variant:ident($type:ty),)*
    ) => {
        match $value {
            $($crate::sequences::Sequence::$variant($points) => $on_points,)*
            $crate::sequences::Sequence::Interval($timeline) => $on_timeline,
        }
    };
}

/// Run `$on_points` on the point sequence inside `$value`, a [`Sequence`],
/// whatever its dtype, or `$on_timeline` on its interval sequence:
/// `match_sequence!(self, points => points.len(), timeline => timeline.len())`.
/// `$on_points` is compiled once per dtype, so it may call generic code over
/// [`PointValue`].
macro_rules! match_sequence {
    ($value:expr, $points:pat => $on_points:expr, $timeline:pat => $on_timeline:expr) => {
        $crate::sequences::dtypes!(
            crate::sequences::match_sequence_with,
            $value, $points => $on_points, $timeline => $on_timeline
        )
    };
}

pub(crate) use {match_sequence, match_sequence_with};

impl Sequence {
    /// The label of the sequence inside: what it describes, and its identity.
    #[must_use]
    pub fn label(&self) -> &str {
        match_sequence!(
            self,
            points => points.label(),
            timeline => timeline.label()
        )
    }

    /// Replace the label of the sequence inside, keeping the data.
    pub fn set_label(&mut self, label: impl Into<String>) {
        let label = label.into();
        match_sequence!(
            self,
            points => points.set_label(label),
            timeline => timeline.set_label(label)
        );
    }

    /// The unit of the sequence inside, `None` when it does not say.
    #[must_use]
    pub fn unit(&self) -> Option<Unit> {
        match_sequence!(
            self,
            points => points.unit(),
            timeline => timeline.unit()
        )
    }

    /// Replace the unit of the sequence inside, keeping the data. Nothing is
    /// converted.
    pub fn set_unit(&mut self, unit: Option<Unit>) {
        match_sequence!(
            self,
            points => points.set_unit(unit),
            timeline => timeline.set_unit(unit)
        );
    }

    /// The instants the sequence was observed over, `None` when it was
    /// observed over no instant.
    #[must_use]
    pub fn observation_time(&self) -> Option<ObservationTime> {
        match_sequence!(
            self,
            points => points.observation_time(),
            timeline => timeline.observation_time()
        )
    }

    /// This sequence observed over `observation_time` instead, as the
    /// sequence inside sets it: [`TimePointSequence::with_observation_time`]
    /// drops the events outside it, [`TimeIntervalSequence::with_observation_time`]
    /// clips the spans to it and settles an open span.
    ///
    /// An operator's result is observed over [`ObservationTime::everything`],
    /// so this narrows it to a window of your own without matching on its
    /// variant first:
    ///
    /// ```
    /// use chronoloom::expression::Expression;
    /// use chronoloom::primitives::TimeIntervalEvent;
    /// use chronoloom::{ObservationTime, StreamSystem, TimeIntervalSequence};
    ///
    /// let mut room = StreamSystem::batch();
    /// room.insert_stream(TimeIntervalSequence::from_spans("a", vec![TimeIntervalEvent::span(0, 10)?]))?;
    /// room.insert_stream(TimeIntervalSequence::from_spans("b", vec![TimeIntervalEvent::span(5, 30)?]))?;
    /// let result = room.evaluate(&Expression::leaf("a").and(Expression::leaf("b")))?;
    /// assert_eq!(result.observation_time(), Some(ObservationTime::everything()));
    ///
    /// let window = ObservationTime::new(0, 100)?;
    /// let narrowed = result.with_observation_time(window);
    /// assert_eq!(narrowed.observation_time(), Some(window));
    /// assert_eq!(narrowed.len(), 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn with_observation_time(self, observation_time: ObservationTime) -> Self {
        match_sequence!(
            self,
            points => Self::from(points.with_observation_time(observation_time)),
            timeline => Self::Interval(timeline.with_observation_time(observation_time))
        )
    }

    /// Widen the observation time to `observation_time`, which covers it,
    /// cutting nothing; an open span is extended to the new end.
    pub(crate) fn widen_observation_time(&mut self, observation_time: ObservationTime) {
        match_sequence!(
            self,
            points => points.widen_observation_time(observation_time),
            timeline => timeline.widen_observation_time(observation_time)
        );
    }

    /// Narrow the observation time to its overlap with `observation_time`,
    /// cutting the data outside it.
    pub(crate) fn observe(&mut self, observation_time: &ObservationTime) {
        match_sequence!(
            self,
            points => points.observe(observation_time),
            timeline => timeline.observe(observation_time)
        );
    }

    /// How many events a point sequence holds, or how many spans an interval sequence
    /// holds after merging.
    #[must_use]
    pub fn len(&self) -> usize {
        match_sequence!(
            self,
            points => points.len(),
            timeline => timeline.len()
        )
    }

    /// Whether the sequence holds nothing at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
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
        T::sequence_ref(self)
    }

    /// Recover the point sequence, or get `self` back unchanged when this is a
    /// interval sequence or its events do not carry values of type `T`.
    ///
    /// ```
    /// use chronoloom::primitives::TimePointEvent;
    /// use chronoloom::{Sequence, TimePointSequence};
    ///
    /// let readings = TimePointSequence::from_events("reading", vec![TimePointEvent::new(10, 1.5_f64)]);
    /// let sequence = Sequence::from(readings.clone());
    ///
    /// let sequence = sequence.into_time_point::<i64>().expect_err("the values are f64");
    /// assert_eq!(sequence.into_time_point::<f64>(), Ok(readings));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `self` when it is not a point sequence of values of type `T`.
    /// `T` is a [`PointValue`] type, as for
    /// [`as_time_point`](Sequence::as_time_point):
    ///
    /// ```compile_fail
    /// use chronoloom::{Sequence, TimePointSequence};
    ///
    /// let sequence = Sequence::from(TimePointSequence::<i64>::new("count"));
    /// let _ = sequence.into_time_point::<u8>();
    /// ```
    pub fn into_time_point<T: PointValue>(self) -> Result<TimePointSequence<T>, Self> {
        T::from_sequence(self)
    }

    /// The interval sequence, if this is one.
    #[must_use]
    pub const fn as_time_interval(&self) -> Option<&TimeIntervalSequence> {
        match self {
            Self::Interval(timeline) => Some(timeline),
            _ => None,
        }
    }
}

impl<T: PointValue> From<TimePointSequence<T>> for Sequence {
    fn from(sequence: TimePointSequence<T>) -> Self {
        T::into_sequence(sequence)
    }
}

impl From<TimeIntervalSequence> for Sequence {
    fn from(sequence: TimeIntervalSequence) -> Self {
        Self::Interval(sequence)
    }
}
