//! `and`: the instants where every argument has a point.

use super::presence::present;
use super::same_value::SameValue;
use super::several_values::SeveralValuesError;
use crate::primitives::TimePointEvent;

/// One point at each instant where every list of `arguments` has a point,
/// carrying the one value present there, sorted by time; no point for no
/// argument.
///
/// # Errors
///
/// [`SeveralValuesError`] at the first such instant where the values present
/// across the arguments are not all the [same value](SameValue).
pub fn and<T: SameValue + Clone>(
    arguments: &[&[TimePointEvent<T>]],
) -> Result<Vec<TimePointEvent<T>>, SeveralValuesError> {
    present(arguments, true)
}
