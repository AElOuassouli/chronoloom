//! The operators on interval sequences: `and`, `or`, `not`, `shift` and `transform`,
//! the sequence-layer implementation of the operators an expression is built
//! from, each one calling the operator of the same name in
//! [`primitives::interval::operators`] on the interval sequences' spans.
//!
//! The rules they share:
//!
//! - **Two-valued, observation time ignored**: an operator reads the spans
//!   only, as active inside them and inactive everywhere else, so `not` covers
//!   every instant outside the spans, observed or not. The result is a new
//!   interval sequence built from the spans computed: it is closed, has no unit, and
//!   is observed over [`ObservationTime::everything`], empty or not, since
//!   the operator decided every instant and nothing in it is unknown. The
//!   three-valued methods below therefore agree with the operators on
//!   results: [`complement`] of a result has the spans of `not`. The
//!   [`ObservationTime::duration`] of a result saturates at `i64::MAX`, so a
//!   ratio over it needs a window of the caller's own.
//! - **The label is given**: the result carries the label passed to the
//!   operator, not one written out of its operands' labels.
//! - **Open interval sequences are refused**: an input with an open last span
//!   ([`TimeIntervalSequence::is_open`]) gives
//!   [`OperatorError::OpenInterval`] naming its label, since what an open span
//!   says past the observation time is not supported by operators yet.
//!
//! The methods [`union`], [`intersection`], [`complement`] and
//! [`transform`](crate::sequences::TimeIntervalSequence::transform) answer
//! the same questions under other rules: they read the instants outside the
//! observation time as unknown, carry the observation time, openness and unit
//! through, and write the result's label out of the operands'.
//!
//! [`primitives::interval::operators`]: crate::primitives::interval::operators
//! [`ObservationTime::everything`]: crate::sequences::ObservationTime::everything
//! [`ObservationTime::duration`]: crate::sequences::ObservationTime::duration
//! [`TimeIntervalSequence::is_open`]: crate::sequences::TimeIntervalSequence::is_open
//! [`OperatorError::OpenInterval`]: crate::sequences::OperatorError::OpenInterval
//! [`union`]: crate::sequences::TimeIntervalSequence::union
//! [`intersection`]: crate::sequences::TimeIntervalSequence::intersection
//! [`complement`]: crate::sequences::TimeIntervalSequence::complement

mod and;
mod closed;
mod not;
mod or;
mod result;
mod shift;
mod transform;

pub use self::and::and;
pub use self::not::not;
pub use self::or::or;
pub use self::shift::shift;
pub use self::transform::transform;
