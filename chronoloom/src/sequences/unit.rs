//! The unit a sequence names.

/// The unit a sequence names.
///
/// Every sequence may name one, with [`TimePointSequence::set_unit`] or
/// [`TimeIntervalSequence::set_unit`]; a new sequence has none. On a point
/// sequence it is the unit its values are in; an interval sequence holds no values, so
/// there it is a statement the caller attaches, kept and compared but not
/// interpreted. It is never the unit of the instants. The unit is a
/// statement about the data, not a conversion: nothing here converts values
/// from one unit to another. Equality of sequences includes it, and a set
/// operation on two interval sequences keeps it when both have the same one.
///
/// Saved, a unit is its variant name in lower case: `"seconds"` or
/// `"milliseconds"`, under the `unit` key of a sequence, which is left out
/// when the sequence has none (see the `configuration` module, behind the
/// `serde` feature).
///
/// ```
/// use chronoloom::primitives::TimePointEvent;
/// use chronoloom::sequences::{TimePointSequence, Unit};
///
/// let mut latency = TimePointSequence::new("latency");
/// latency.insert(TimePointEvent::new(10, 12.5_f64));
/// assert_eq!(latency.unit(), None);
///
/// latency.set_unit(Some(Unit::Milliseconds));
/// assert_eq!(latency.unit(), Some(Unit::Milliseconds));
/// ```
///
/// More units may be added in a later version, so a `match` on a `Unit`
/// outside the crate needs a wildcard arm.
///
/// [`TimePointSequence::set_unit`]: crate::TimePointSequence::set_unit
/// [`TimeIntervalSequence::set_unit`]: crate::TimeIntervalSequence::set_unit
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[non_exhaustive]
pub enum Unit {
    /// Seconds.
    Seconds,
    /// Milliseconds, a thousandth of a second.
    Milliseconds,
}
