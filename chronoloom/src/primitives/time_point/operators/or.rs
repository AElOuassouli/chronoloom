//! `or`: the instants where any argument has a point.

use super::presence::present;
use super::same_value::SameValue;
use super::several_values::SeveralValuesError;
use crate::primitives::TimePointEvent;

/// One point at each instant where any list of `arguments` has a point,
/// carrying the one value present there, sorted by time.
///
/// # Errors
///
/// [`SeveralValuesError`] at the first instant where the values present
/// across the arguments are not all the [same value](SameValue).
pub fn or<T: SameValue + Clone>(
    arguments: &[&[TimePointEvent<T>]],
) -> Result<Vec<TimePointEvent<T>>, SeveralValuesError> {
    present(arguments, false)
}
