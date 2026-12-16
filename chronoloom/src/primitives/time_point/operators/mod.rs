//! The operators on point events: `shift`, `and` and `or`, the event-layer
//! implementation of the operators an expression applies to points.
//!
//! An input may be in any order; the output is sorted by time. `shift` keeps
//! every event, events at the same instant in their input order, and moves a
//! timestamp by saturating at the ends of the range, so it never fails. `and`
//! and `or` give one point per instant of their result, with the one value
//! present there, and fail with [`SeveralValuesError`] where two or more
//! values are present.

mod and;
mod or;
mod presence;
mod same_value;
mod several_values;
mod shift;

pub use self::and::and;
pub use self::or::or;
pub use self::same_value::SameValue;
pub use self::several_values::SeveralValuesError;
pub use self::shift::shift;
