//! The event primitives: values anchored to an instant or to a span of time.
//!
//! Two shapes cover the vocabulary:
//!
//! - [`TimePointEvent`] — a value observed at a single instant, with no
//!   duration.
//! - [`TimeIntervalEvent`] — a value attached to a half-open span
//!   `[start, end)`.
//!
//! Both are generic over their payload, so a value can be anything: a
//! measurement, a label, a set of tags, or nothing at all (`()`).
//!
//! Beside them, the types that let one kind of input carry any value and
//! either shape:
//!
//! - [`DType`] — the type of a value, as data: `bool`, `i64`, `f64` or
//!   `String`, the [`PointValue`] types.
//! - [`Value`] — a value of any `DType`, converted to and from its type with
//!   `From` and `TryFrom` ([`ValueTypeError`] when the dtypes differ).
//! - [`Event`] — a point carrying a `Value`, or the bounds of an interval.
//! - [`Temporal`] — where any event starts and ends.
//!
//! ```
//! use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent};
//!
//! let reading = TimePointEvent::new(1_700_000_000, 21.5_f64);
//! let window = TimeIntervalEvent::new(0, 60, "warm-up")?;
//!
//! assert_eq!(reading.timestamp(), 1_700_000_000);
//! assert_eq!(window.duration(), 60);
//! # Ok::<(), chronoloom::primitives::IntervalError>(())
//! ```

mod dtype;
mod event;
pub mod interval;
mod point_value;
mod temporal;
pub mod time_point;
mod value;

pub use dtype::DType;
pub use event::Event;
pub use interval::{IntervalError, TimeIntervalEvent};
pub use point_value::PointValue;
pub use temporal::Temporal;
pub use time_point::TimePointEvent;
pub use value::{Value, ValueTypeError};

/// A point on the timeline, as an integer count of ticks.
///
/// The unit is deliberately unspecified — seconds, milliseconds, nanoseconds,
/// or any application-defined epoch. `chronoloom` never interprets a timestamp;
/// it compares, shifts and subtracts them. Negative values are ordinary, so an
/// epoch may sit anywhere.
///
/// ```
/// use chronoloom::primitives::Timestamp;
///
/// let t: Timestamp = -42;
/// assert!(t < 0);
/// ```
pub type Timestamp = i64;
