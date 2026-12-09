//! The operators on point sequences: `shift`, the sequence-layer
//! implementation of the operators an expression applies to points, calling
//! the operator of the same name in [`primitives::time_point::operators`] on
//! the sequence's events.
//!
//! An operator reads the events only, ignoring the observation time, and
//! returns a new sequence built from the events computed, observed over
//! [`ObservationTime::everything`] (the operator decided every instant, so
//! nothing in it is unknown), carrying the label passed to the operator, and
//! with no unit. The values are kept, and no operator fails. The
//! [`ObservationTime::duration`] of such a result saturates at `i64::MAX`:
//! a ratio over it needs a window of the caller's own.
//!
//! [`primitives::time_point::operators`]: crate::primitives::time_point::operators
//! [`ObservationTime::everything`]: crate::sequences::ObservationTime::everything
//! [`ObservationTime::duration`]: crate::sequences::ObservationTime::duration

mod shift;

pub use self::shift::shift;
