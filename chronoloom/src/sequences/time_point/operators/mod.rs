//! The operators on point sequences: `shift`, `and`, `or` and
//! `state_active_between`, the sequence-layer implementation of the
//! operators an expression applies to points, calling the operator of the
//! same name in [`primitives::time_point::operators`] on the sequences'
//! events.
//!
//! An operator reads the events only, ignoring the observation time, and
//! returns a new sequence built from the events computed, observed over
//! [`ObservationTime::everything`] (the operator decided every instant, so
//! nothing in it is unknown), carrying the label passed to the operator, and
//! with no unit. The values are kept, except by `state_active_between`,
//! which gives a closed interval sequence and never reads them. `shift` and
//! `state_active_between` never fail; `and` and `or` fail with
//! [`SeveralValuesError`] where two or more values are present at an instant
//! of their result. The [`ObservationTime::duration`] of such a result
//! saturates at `i64::MAX`: a ratio over it needs a window of the caller's
//! own.
//!
//! [`primitives::time_point::operators`]: crate::primitives::time_point::operators
//! [`ObservationTime::everything`]: crate::sequences::ObservationTime::everything
//! [`ObservationTime::duration`]: crate::sequences::ObservationTime::duration
//! [`SeveralValuesError`]: crate::primitives::time_point::operators::SeveralValuesError

mod and;
mod or;
mod shift;
mod state_active_between;

pub use self::and::and;
pub use self::or::or;
pub use self::shift::shift;
pub use self::state_active_between::state_active_between;
