//! One stream of a system: a point sequence of any dtype, or a timeline.

use crate::sequences::attribute::Attribute;
use crate::sequences::extent::Extent;
use crate::sequences::{Holds, TimeIntervalSequence, TimePointSequence};

use crate::primitives::PointValue;

/// Declare [`Sequence`], one variant per listed dtype and one for a timeline,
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
            /// sequence's events carry, `None` for a timeline, whose spans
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
    /// A point sequence of any dtype, or a timeline, as a [`StreamSystem`]
    /// holds it.
    ///
    /// Each point variant is named after the [`DType`] of the values its
    /// events carry, so a [`StreamSystem`] holds `f64` readings beside
    /// `String` log lines: each sequence keeps its own value type, and the
    /// type is checked when the sequence is read back with [`as_time_point`]
    /// or [`into_time_point`]. Anything that does not depend on the value
    /// type (the attribute, the number of events) can be read without knowing
    /// it, and [`dtype`] names the value type as data.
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
    /// Events reach a sequence inside a stream system through an [`Update`]
    /// instead, and its attribute changes through [`StreamSystem::relabel`].
    ///
    /// Two sequences are equal when they are the same variant and the
    /// sequences inside are equal: sequences of different dtypes are never
    /// equal, even when both are empty. Only `PartialEq`: an `f64` reading of
    /// `NaN` is not equal even to itself.
    ///
    /// [`as_time_point`]: Sequence::as_time_point
    /// [`DType`]: crate::primitives::DType
    /// [`dtype`]: Sequence::dtype
    /// [`into_time_point`]: Sequence::into_time_point
    /// [`StreamSystem`]: crate::StreamSystem
    /// [`StreamSystem::relabel`]: crate::StreamSystem::relabel
    /// [`Update`]: crate::Update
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
/// whatever its dtype, or `$on_timeline` on its timeline:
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
    /// The attribute the sequence corresponds to.
    ///
    /// For a timeline this is the whole description, its [`transformation`]
    /// included: `A` shifted by `[1, 2]` corresponds to `A[1, 2]`, not to `A`.
    ///
    /// [`transformation`]: TimeIntervalSequence::transformation
    #[must_use]
    pub fn attribute(&self) -> Attribute {
        match_sequence!(
            self,
            points => points.attribute().clone(),
            timeline => timeline.folded_attribute()
        )
    }

    /// Replace the attribute with `label`, keeping the data. A timeline's
    /// transformation is reset.
    pub(crate) fn set_label(&mut self, label: String) {
        match_sequence!(
            self,
            points => points.set_attribute(label),
            timeline => timeline.set_attribute(label)
        );
    }

    /// The instants the sequence was observed over.
    #[must_use]
    pub fn observed(&self) -> &Extent {
        match_sequence!(
            self,
            points => points.observed(),
            timeline => timeline.observed()
        )
    }

    /// Narrow the extent to its overlap with `extent`, cutting the data
    /// outside it.
    pub(crate) fn observe(&mut self, extent: &Extent) {
        match_sequence!(
            self,
            points => points.observe(extent),
            timeline => timeline.observe(extent)
        );
    }

    /// The sequence's [`attribute`] written out.
    ///
    /// [`attribute`]: Sequence::attribute
    #[must_use]
    pub fn label(&self) -> String {
        match_sequence!(
            self,
            points => points.label(),
            timeline => timeline.label()
        )
    }

    /// How many events a point sequence holds, or how many spans a timeline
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

    /// The point sequence without the points equal to the sample before them,
    /// the first sample of each run of the extent kept; `None` for a timeline.
    pub(crate) fn changes(&self) -> Option<Self> {
        match_sequence!(
            self,
            points => Some(Self::from(points.changes())),
            _ => None
        )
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

    /// The point sequence to record into, if this is one and its events carry
    /// values of type `T`.
    pub(crate) fn as_time_point_mut<T: PointValue>(&mut self) -> Option<&mut TimePointSequence<T>> {
        T::sequence_mut(self)
    }

    /// Recover the point sequence, or get `self` back unchanged when this is a
    /// timeline or its events do not carry values of type `T`.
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
    #[expect(
        clippy::result_large_err,
        reason = "the error is the sequence given back unchanged, as `Box::downcast` gives the box back; \
                  boxing it would cost an allocation on every miss"
    )]
    pub fn into_time_point<T: PointValue>(self) -> Result<TimePointSequence<T>, Self> {
        T::from_sequence(self)
    }

    /// The timeline, if this is one.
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
