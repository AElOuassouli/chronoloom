//! The operators on point sequences: `shift`, the sequence-layer
//! implementation of the operators an expression applies to points, calling
//! the operator of the same name in [`primitives::time_point::operators`] on
//! the sequence's events.
//!
//! An operator reads the events only, ignoring the observation time, and
//! returns a new sequence built from the events computed, as
//! [`TimePointSequence::from_events`] builds one: observed from its first
//! event to its last one, carrying the label passed to the operator, and with
//! no unit. The values are kept, and no operator fails.
//!
//! [`primitives::time_point::operators`]: crate::primitives::time_point::operators
//! [`TimePointSequence::from_events`]: crate::sequences::TimePointSequence::from_events

mod shift;

pub use self::shift::shift;
