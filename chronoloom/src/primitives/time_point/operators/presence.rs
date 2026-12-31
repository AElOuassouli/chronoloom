//! What `and` and `or` share: the instants where enough arguments have a
//! point, each with the one value present there.

use super::same_value::SameValue;
use super::several_values::SeveralValuesError;
use crate::primitives::{TimePointEvent, Timestamp};

/// One point at each instant where every argument (`every`) or any argument
/// has a point, with the one value present there across the arguments,
/// sorted by time.
pub(super) fn present<T: SameValue + Clone>(
    arguments: &[&[TimePointEvent<T>]],
    every: bool,
) -> Result<Vec<TimePointEvent<T>>, SeveralValuesError> {
    let mut points: Vec<(Timestamp, usize, &T)> = arguments
        .iter()
        .enumerate()
        .flat_map(|(index, points)| {
            points
                .iter()
                .map(move |point| (point.timestamp(), index, point.value()))
        })
        .collect();
    points.sort_by_key(|&(timestamp, index, _)| (timestamp, index));
    let mut result = Vec::new();
    for group in points.chunk_by(|first, second| first.0 == second.0) {
        // Sorted by argument within the instant, so counting changes counts arguments.
        let arguments_present = 1 + group
            .windows(2)
            .filter(|pair| pair[0].1 != pair[1].1)
            .count();
        if every && arguments_present < arguments.len() {
            continue;
        }
        let (timestamp, _, value) = group[0];
        if group.iter().any(|(_, _, other)| !value.same_value(other)) {
            return Err(SeveralValuesError { timestamp });
        }
        result.push(TimePointEvent::new(timestamp, value.clone()));
    }
    Ok(result)
}
