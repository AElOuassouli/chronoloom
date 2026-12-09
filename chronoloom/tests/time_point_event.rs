#[path = "common/random.rs"]
mod common;

use chronoloom::primitives::time_point::operators::shift;
use chronoloom::primitives::TimePointEvent;
use common::{for_each_seed, property_cases, Random};
use std::collections::BTreeSet;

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
