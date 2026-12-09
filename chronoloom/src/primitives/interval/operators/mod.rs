//! The operators on interval events: `and`, `or`, `not`, `shift` and
//! `transform`, the event-layer implementation of the operators an expression
//! is built from.
//!
//! The rules they share:
//!
//! - **Time only**: the values are dropped, so the inputs need not carry the
//!   same kind of value, and the resulting spans carry none. Reattach one with
//!   [`TimeIntervalEvent::map`] where the result needs to mean something.
//! - **Any input, normalized output**: an input may be in any order and its
//!   intervals may overlap or touch; an operator reads it as the set of
//!   instants it covers. The output is always normalized: sorted, disjoint, and
//!   no two spans touching.
//! - **Two-valued**: an instant is in the result or it is not; nothing is
//!   unknown at this layer.
//! - **The whole range**: [`not`] complements over `[i64::MIN, i64::MAX)`, so
//!   `not(&[])` is that one span.
//! - **Bounds**: [`shift`] and [`transform`] leave a bound at `i64::MIN` or
//!   `i64::MAX` where it is, read as "without end", and saturate any other, so
//!   none of the operators fails.
//!
//! On a pair of intervals, [`TimeIntervalEvent::intersection`] (in `and`),
//! [`TimeIntervalEvent::union`] and [`TimeIntervalEvent::merged`] (in `or`)
//! answer the same questions without allocating a list.
//!
//! ```
//! use chronoloom::primitives::interval::operators::{and, not, or, transform};
//! use chronoloom::primitives::TimeIntervalEvent;
//!
//! let a = [TimeIntervalEvent::span(0, 10)?];
//! let b = [TimeIntervalEvent::span(4, 6)?];
//!
//! // `transform(a ∧ ¬b, 2, 5)`: both pieces of `a` outside `b`, stretched.
//! let pieces = and(&a, &not(&b));
//! assert_eq!(transform(&pieces, 2, 5), [TimeIntervalEvent::span(2, 15)?]);
//! assert_eq!(or(&a, &b), a);
//! # Ok::<(), chronoloom::primitives::IntervalError>(())
//! ```
//!
//! [`TimeIntervalEvent::map`]: crate::primitives::TimeIntervalEvent::map
//! [`TimeIntervalEvent::intersection`]: crate::primitives::TimeIntervalEvent::intersection
//! [`TimeIntervalEvent::union`]: crate::primitives::TimeIntervalEvent::union
//! [`TimeIntervalEvent::merged`]: crate::primitives::TimeIntervalEvent::merged

mod and;
mod not;
mod or;
mod shift;
mod transform;

pub use self::and::and;
pub use self::not::not;
pub use self::or::or;
pub use self::shift::shift;
pub use self::transform::transform;
