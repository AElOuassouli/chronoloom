//! The operators on point events: `shift`, the event-layer implementation of
//! the operators an expression applies to points.
//!
//! An input may be in any order; the output is sorted by time, events at the
//! same instant kept in their input order. The values are kept. A timestamp
//! moves by saturating at the ends of the range, so no operator fails.

mod shift;

pub use self::shift::shift;
