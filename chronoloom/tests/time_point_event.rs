#[path = "common/random.rs"]
mod common;
#[path = "common/state_active_between.rs"]
mod state_active_between_oracle;

use chronoloom::primitives::time_point::operators::{
    and, or, shift, state_active_between, SameValue, SeveralValuesError,
};
use chronoloom::primitives::{TimeIntervalEvent, TimePointEvent, Value};
use common::{for_each_seed, property_cases, Random};
use state_active_between_oracle::{active_instants, covered};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn new_exposes_timestamp_and_value() {
    let event = TimePointEvent::new(42, 3.5_f64);

    assert_eq!(event.timestamp(), 42);
    assert_eq!(*event.value(), 3.5);
}

#[test]
fn zero_and_negative_timestamps_are_accepted() {
    assert_eq!(TimePointEvent::new(0, ()).timestamp(), 0);
    assert_eq!(TimePointEvent::new(-1, ()).timestamp(), -1);
    assert_eq!(TimePointEvent::new(i64::MIN, ()).timestamp(), i64::MIN);
}

#[test]
fn payload_may_be_a_non_copy_value() {
    let event = TimePointEvent::new(1, String::from("booting"));

    assert_eq!(event.value(), "booting");
    assert_eq!(event.into_value(), "booting");
}

#[test]
fn payload_may_be_a_collection() {
    let tags = BTreeSet::from([String::from("alpha"), String::from("beta")]);
    let event = TimePointEvent::new(1, tags.clone());

    assert_eq!(event.value(), &tags);
}

#[test]
fn into_parts_round_trips_the_constructor_arguments() {
    let event = TimePointEvent::new(9, 'z');

    assert_eq!(event.into_parts(), (9, 'z'));
}

#[test]
fn map_transforms_the_value_and_preserves_the_timestamp() {
    let event = TimePointEvent::new(9, 2_i32);
    let mapped = event.map(|v| v.to_string());

    assert_eq!(mapped.timestamp(), 9);
    assert_eq!(mapped.value(), "2");
}

#[test]
fn events_compare_on_both_fields() {
    assert_eq!(TimePointEvent::new(1, 'a'), TimePointEvent::new(1, 'a'));
    assert_ne!(TimePointEvent::new(1, 'a'), TimePointEvent::new(2, 'a'));
    assert_ne!(TimePointEvent::new(1, 'a'), TimePointEvent::new(1, 'b'));
}

#[test]
fn shifted_moves_the_timestamp_and_keeps_the_value() {
    assert_eq!(
        TimePointEvent::new(5, 'a').shifted(-8),
        TimePointEvent::new(-3, 'a')
    );
    assert_eq!(
        TimePointEvent::new(i64::MAX - 1, 'a').shifted(5),
        TimePointEvent::new(i64::MAX, 'a'),
    );
    assert_eq!(
        TimePointEvent::new(i64::MIN + 1, 'a').shifted(-5),
        TimePointEvent::new(i64::MIN, 'a'),
    );
}

// The operators on lists of points.

/// Up to 16 random point events in `[-64, 64)`, in no particular order, each
/// carrying its position in the input so ties can be told apart.
fn input_ordered_points(random: &mut Random) -> Vec<TimePointEvent<usize>> {
    let drawn = random.below(17);
    (0..drawn)
        .map(|_| random.between(-64, 64))
        .enumerate()
        .map(|(position, timestamp)| TimePointEvent::new(timestamp, position))
        .collect()
}

#[test]
fn shift_moves_every_point_sorts_by_time_and_keeps_ties_in_input_order() {
    for_each_seed(property_cases(), |random, _| {
        let points = input_ordered_points(random);
        let alpha = random.between(-8, 9);
        let shifted = shift(&points, alpha);

        // The same events, each moved by `alpha`.
        let mut expected: Vec<(i64, usize)> = points
            .iter()
            .map(|point| (point.timestamp() + alpha, *point.value()))
            .collect();
        let mut found: Vec<(i64, usize)> = shifted
            .iter()
            .map(|point| (point.timestamp(), *point.value()))
            .collect();
        // Sorted by time, then by input position: ties in input order.
        let in_order = found.windows(2).all(|pair| pair[0] < pair[1]);
        assert!(in_order, "{found:?} is not sorted by time then input order");

        expected.sort_unstable();
        found.sort_unstable();
        assert_eq!(found, expected);
    });
}

#[test]
fn shift_of_no_points_is_empty() {
    let empty: [TimePointEvent<()>; 0] = [];
    assert_eq!(shift(&empty, 3), []);
}

#[test]
fn shift_saturates_and_points_that_collide_keep_their_input_order() {
    let points = [
        TimePointEvent::new(i64::MAX, 'a'),
        TimePointEvent::new(0, 'b'),
        TimePointEvent::new(i64::MAX - 1, 'c'),
    ];

    assert_eq!(
        shift(&points, 5),
        [
            TimePointEvent::new(5, 'b'),
            TimePointEvent::new(i64::MAX, 'a'),
            TimePointEvent::new(i64::MAX, 'c'),
        ],
    );
    assert_eq!(
        shift(&[TimePointEvent::new(i64::MIN + 2, 'a')], -5),
        [TimePointEvent::new(i64::MIN, 'a')],
    );
}

#[test]
fn shift_keeps_values_that_are_not_copy() {
    let points = [
        TimePointEvent::new(3, String::from("late")),
        TimePointEvent::new(1, String::from("early")),
    ];

    assert_eq!(
        shift(&points, -1),
        [
            TimePointEvent::new(0, String::from("early")),
            TimePointEvent::new(2, String::from("late")),
        ],
    );
}

// `and` and `or`: one point per instant where every (or any) argument has
// one, with the one value present there.

fn points<T>(pairs: impl IntoIterator<Item = (i64, T)>) -> Vec<TimePointEvent<T>> {
    pairs
        .into_iter()
        .map(|(timestamp, value)| TimePointEvent::new(timestamp, value))
        .collect()
}

/// `and` (`every`) or `or` by their definition: at each instant, the
/// arguments present and the distinct values, instant by instant.
fn present_by_definition(
    arguments: &[Vec<TimePointEvent<i64>>],
    every: bool,
) -> Result<Vec<TimePointEvent<i64>>, SeveralValuesError> {
    let mut instants: BTreeMap<i64, (BTreeSet<usize>, BTreeSet<i64>)> = BTreeMap::new();
    for (index, argument) in arguments.iter().enumerate() {
        for point in argument {
            let entry = instants.entry(point.timestamp()).or_default();
            entry.0.insert(index);
            entry.1.insert(*point.value());
        }
    }
    let mut result = Vec::new();
    for (timestamp, (present, values)) in instants {
        if every && present.len() < arguments.len() {
            continue;
        }
        if values.len() > 1 {
            return Err(SeveralValuesError { timestamp });
        }
        let value = *values.first().expect("an instant has a point");
        result.push(TimePointEvent::new(timestamp, value));
    }
    Ok(result)
}

#[test]
fn and_and_or_agree_with_their_definition_on_random_points() {
    for_each_seed(property_cases(), |random, _| {
        let count = 1 + random.below(3) as usize;
        let arguments: Vec<Vec<TimePointEvent<i64>>> = (0..count)
            .map(|_| {
                let drawn = random.below(6);
                (0..drawn)
                    .map(|_| {
                        let value = if random.chance(1, 4) { 1 } else { 0 };
                        TimePointEvent::new(random.between(0, 8), value)
                    })
                    .collect()
            })
            .collect();
        let slices: Vec<&[TimePointEvent<i64>]> = arguments.iter().map(Vec::as_slice).collect();
        assert_eq!(and(&slices), present_by_definition(&arguments, true));
        assert_eq!(or(&slices), present_by_definition(&arguments, false));
    });
}

#[test]
fn and_and_or_of_three_arguments() {
    let first = points([(1, 5_i64), (2, 5), (3, 5)]);
    let second = points([(3, 5_i64), (2, 5)]);
    let third = points([(2, 5_i64), (4, 5)]);
    let arguments = [&first[..], &second[..], &third[..]];
    assert_eq!(and(&arguments), Ok(points([(2, 5)])));
    assert_eq!(or(&arguments), Ok(points([(1, 5), (2, 5), (3, 5), (4, 5)])));
}

#[test]
fn and_and_or_over_empty_arguments() {
    let empty: Vec<TimePointEvent<i64>> = Vec::new();
    let some = points([(1, 5_i64), (1, 5)]);
    assert_eq!(and(&[&empty[..], &some[..]]), Ok(Vec::new()));
    assert_eq!(or(&[&empty[..], &some[..]]), Ok(points([(1, 5)])));
    assert_eq!(or(&[&empty[..], &empty[..]]), Ok(Vec::new()));
    assert_eq!(and::<i64>(&[]), Ok(Vec::new()));
    assert_eq!(or::<i64>(&[]), Ok(Vec::new()));
}

#[test]
fn and_and_or_when_every_instant_or_none_is_shared() {
    let first = points([(3, 1_i64), (1, 2)]);
    let same_instants = points([(1, 2_i64), (3, 1)]);
    assert_eq!(
        and(&[&first[..], &same_instants[..]]),
        Ok(points([(1, 2), (3, 1)]))
    );
    assert_eq!(
        or(&[&first[..], &same_instants[..]]),
        Ok(points([(1, 2), (3, 1)]))
    );
    let other_instants = points([(2, 7_i64), (4, 8)]);
    assert_eq!(and(&[&first[..], &other_instants[..]]), Ok(Vec::new()));
    assert_eq!(
        or(&[&first[..], &other_instants[..]]),
        Ok(points([(1, 2), (2, 7), (3, 1), (4, 8)]))
    );
}

#[test]
fn and_and_or_compare_floats_by_their_bits() {
    let first = points([(1, f64::NAN), (2, 0.0)]);
    let second = points([(1, f64::NAN), (2, -0.0)]);
    let found = or(&[&first[..], &first[..]]).expect("each value is the same as itself");
    assert_eq!(found.len(), 2);
    assert!(found[0].value().is_nan());
    assert_eq!(
        and(&[&first[..], &second[..]]),
        Err(SeveralValuesError { timestamp: 2 })
    );
    assert!(f64::NAN.same_value(&f64::NAN));
    assert!(!0.0_f64.same_value(&-0.0));
}

#[test]
fn and_and_or_keep_the_ends_of_the_range() {
    let first = points([(i64::MIN, 1_i64), (i64::MAX, i64::MAX)]);
    let second = points([(i64::MAX, i64::MAX), (0, i64::MIN)]);
    assert_eq!(
        and(&[&first[..], &second[..]]),
        Ok(points([(i64::MAX, i64::MAX)]))
    );
    assert_eq!(
        or(&[&first[..], &second[..]]),
        Ok(points([(i64::MIN, 1), (0, i64::MIN), (i64::MAX, i64::MAX)]))
    );
}

#[test]
fn two_values_at_an_instant_of_the_result_are_refused() {
    let both = points([(4, 3_i64), (4, 7)]);
    let other = points([(4, 3_i64)]);
    let elsewhere = points([(5, 3_i64)]);
    assert_eq!(
        or(&[&both[..], &elsewhere[..]]),
        Err(SeveralValuesError { timestamp: 4 })
    );
    assert_eq!(
        and(&[&both[..], &other[..]]),
        Err(SeveralValuesError { timestamp: 4 })
    );
    // An instant outside the result of `and` is not looked at.
    assert_eq!(and(&[&both[..], &elsewhere[..]]), Ok(Vec::new()));
    assert_eq!(
        SeveralValuesError { timestamp: 4 }.to_string(),
        "two or more values are present at 4: points holding a set of values are not implemented"
    );
}

#[test]
fn values_of_two_dtypes_are_never_the_same() {
    assert!(!Value::from(1_i64).same_value(&Value::from(1.0)));
    assert!(Value::from(f64::NAN).same_value(&Value::from(f64::NAN)));
    assert!(Value::from("a").same_value(&Value::from("a")));
}

// `state_active_between`: the spans from a start to the next end.

fn instants(timestamps: impl IntoIterator<Item = i64>) -> Vec<TimePointEvent<()>> {
    timestamps
        .into_iter()
        .map(|timestamp| TimePointEvent::new(timestamp, ()))
        .collect()
}

fn bounds_of(spans: &[TimeIntervalEvent<()>]) -> Vec<(i64, i64)> {
    spans.iter().map(TimeIntervalEvent::bounds).collect()
}

/// `state_active_between` of the points at `starts` and at `ends`, as bounds.
fn spans_between(starts: &[i64], ends: &[i64]) -> Vec<(i64, i64)> {
    bounds_of(&state_active_between(
        &instants(starts.iter().copied()),
        &instants(ends.iter().copied()),
    ))
}

#[test]
fn state_active_between_spans_from_a_start_to_the_next_end() {
    // The motion example: starts at 1, 3 and 9, ends at 5 and 7. The start
    // at 3 comes while open, the end at 7 while closed, and the start at 9
    // is never closed.
    assert_eq!(spans_between(&[1, 3, 9], &[5, 7]), [(1, 5)]);
    assert_eq!(spans_between(&[1, 6], &[4, 9]), [(1, 4), (6, 9)]);
}

#[test]
fn state_active_between_at_a_start_and_an_end_at_the_same_instant_depends_on_the_state() {
    // Closed at 4, a start at 4 opens a span closed by the end at 4.
    assert_eq!(spans_between(&[4], &[4]), [(4, 5)]);
    // Open from 1, the end at 4 closes `[1, 4)` and the start at 4 reopens a
    // span, never closed, so dropped.
    assert_eq!(spans_between(&[1, 4], &[4]), [(1, 4)]);
    // Back-to-back episodes merge: `[1, 4)` closes and `[4, 8)` follows.
    assert_eq!(spans_between(&[1, 4], &[4, 8]), [(1, 8)]);
    // A chain of three episodes.
    assert_eq!(spans_between(&[1, 4, 8], &[4, 8, 10]), [(1, 10)]);
    // Repeated points at the shared instant count once each.
    assert_eq!(spans_between(&[1, 4, 4], &[4, 4, 8]), [(1, 8)]);
    // Reopened at 4, a start-and-end at 6 closes `[4, 6)` and reopens.
    assert_eq!(spans_between(&[1, 4, 6], &[4, 6, 9]), [(1, 9)]);
    // A one-instant span and the span opened just after it merge too.
    assert_eq!(spans_between(&[4, 5], &[4, 7]), [(4, 7)]);
}

#[test]
fn state_active_between_a_list_and_itself_is_each_of_its_instants() {
    assert_eq!(
        spans_between(&[2, 5, 6, 9], &[2, 5, 6, 9]),
        [(2, 3), (5, 7), (9, 10)]
    );
    assert_eq!(spans_between(&[3, 3], &[3, 3]), [(3, 4)]);
}

#[test]
fn state_active_between_ignores_repeated_starts_and_ends() {
    assert_eq!(spans_between(&[1, 2, 2, 3], &[6, 6, 7, 8]), [(1, 6)]);
    assert_eq!(spans_between(&[1, 1], &[3, 3]), [(1, 3)]);
}

#[test]
fn state_active_between_without_a_start_or_an_end_gives_nothing() {
    assert_eq!(spans_between(&[], &[]), []);
    assert_eq!(spans_between(&[], &[1, 5]), []);
    assert_eq!(spans_between(&[1, 5], &[]), []);
    // Every end before the first start.
    assert_eq!(spans_between(&[5], &[1, 2, 3]), []);
}

#[test]
fn state_active_between_at_the_ends_of_the_range() {
    // A start at `i64::MAX` covers no instant: it opens nothing.
    assert_eq!(spans_between(&[i64::MAX], &[i64::MAX]), []);
    assert_eq!(
        spans_between(&[i64::MAX - 1], &[i64::MAX - 1]),
        [(i64::MAX - 1, i64::MAX)]
    );
    assert_eq!(spans_between(&[0], &[i64::MAX]), [(0, i64::MAX)]);
    // An end at `i64::MIN` comes before any start can open a span, unless
    // a start shares its instant.
    assert_eq!(spans_between(&[0], &[i64::MIN, 4]), [(0, 4)]);
    assert_eq!(
        spans_between(&[i64::MIN], &[i64::MIN]),
        [(i64::MIN, i64::MIN + 1)]
    );
    assert_eq!(
        spans_between(&[i64::MIN], &[i64::MAX]),
        [(i64::MIN, i64::MAX)]
    );
}

#[test]
fn state_active_between_takes_two_value_types_and_reads_no_value() {
    let starts = points([(1, "start"), (8, "start")]);
    let ends = points([(3, f64::NAN), (12, -1.0)]);
    assert_eq!(
        bounds_of(&state_active_between(&starts, &ends)),
        [(1, 3), (8, 12)]
    );
}

#[test]
fn state_active_between_reads_its_points_in_any_order() {
    assert_eq!(spans_between(&[9, 1, 3], &[7, 5]), [(1, 5)]);
}

#[test]
fn state_active_between_agrees_with_its_definition_on_random_points() {
    for_each_seed(property_cases(), |random, _| {
        let draw = |random: &mut Random| {
            let drawn = random.below(8);
            instants(
                (0..drawn)
                    .map(|_| random.between(0, 16))
                    .collect::<Vec<_>>(),
            )
        };
        let starts = draw(random);
        let ends = if random.chance(1, 8) {
            starts.clone()
        } else {
            draw(random)
        };
        let result = state_active_between(&starts, &ends);
        assert_eq!(
            covered(bounds_of(&result)),
            active_instants(&starts, &ends, 0..16),
            "starts {starts:?}, ends {ends:?}"
        );
        // Normalized: sorted, each non-empty, no two overlapping or touching.
        assert!(result
            .windows(2)
            .all(|pair| pair[0].end() < pair[1].start()));
    });
}
