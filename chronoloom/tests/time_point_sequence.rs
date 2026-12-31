#[path = "common/random.rs"]
mod common;
#[path = "common/state_active_between.rs"]
mod state_active_between_oracle;

use chronoloom::primitives::time_point::operators::{self as event_operators, SeveralValuesError};
use chronoloom::primitives::TimePointEvent;
use chronoloom::sequences::time_point::operators::{and, or, shift, state_active_between};
use chronoloom::sequences::{ObservationTime, TimePointSequence, Unit};
use std::collections::BTreeSet;
use std::ops::Bound;

/// Build a sequence by inserting `(timestamp, value)` pairs one at a time,
/// in the order given — the path `Extend` does not take.
fn inserted<T>(events: impl IntoIterator<Item = (i64, T)>) -> TimePointSequence<T> {
    let mut sequence = TimePointSequence::new("readings");
    for (timestamp, value) in events {
        sequence.insert(TimePointEvent::new(timestamp, value));
    }

    sequence
}

/// Build a sequence by extending an empty one with `(timestamp, value)` pairs.
fn extended<T>(events: impl IntoIterator<Item = (i64, T)>) -> TimePointSequence<T> {
    let mut sequence = TimePointSequence::new("readings");
    sequence.extend(
        events
            .into_iter()
            .map(|(timestamp, value)| TimePointEvent::new(timestamp, value)),
    );

    sequence
}

/// Build a sequence from `(timestamp, value)` pairs through `from_events`.
fn from_events<T>(events: impl IntoIterator<Item = (i64, T)>) -> TimePointSequence<T> {
    TimePointSequence::from_events(
        "readings",
        events
            .into_iter()
            .map(|(timestamp, value)| TimePointEvent::new(timestamp, value))
            .collect(),
    )
}

/// The timestamps a sequence reads, in order.
fn timestamps<T>(sequence: &TimePointSequence<T>) -> Vec<i64> {
    sequence.iter().map(TimePointEvent::timestamp).collect()
}

/// The values a sequence reads, in order.
fn values<T: Copy>(sequence: &TimePointSequence<T>) -> Vec<T> {
    sequence.iter().map(|event| *event.value()).collect()
}

#[test]
fn events_read_in_time_order_however_they_arrive() {
    assert_eq!(
        timestamps(&inserted([(30, 'c'), (10, 'a'), (20, 'b')])),
        [10, 20, 30]
    );
    assert_eq!(
        timestamps(&extended([(30, 'c'), (10, 'a'), (20, 'b')])),
        [10, 20, 30]
    );
}

#[test]
fn every_construction_path_agrees() {
    let events = [(30, 'c'), (10, 'a'), (20, 'b'), (10, 'z'), (-5, 'y')];

    assert_eq!(inserted(events), extended(events));
    assert_eq!(from_events(events), extended(events));
}

#[test]
fn from_events_orders_whatever_it_is_given() {
    assert_eq!(
        timestamps(&from_events([(30, 'c'), (10, 'a'), (20, 'b')])),
        [10, 20, 30]
    );
}

#[test]
fn from_events_leaves_already_ordered_input_alone() {
    let readings = from_events([(10, 'a'), (20, 'b'), (30, 'c')]);

    assert_eq!(values(&readings), ['a', 'b', 'c']);
}

#[test]
fn from_events_keeps_given_order_within_an_instant() {
    assert_eq!(
        values(&from_events([(20, 'd'), (10, 'c'), (10, 'a')])),
        ['c', 'a', 'd']
    );
}

#[test]
fn from_events_accepts_nothing() {
    let readings: TimePointSequence<char> = TimePointSequence::from_events("readings", vec![]);

    assert!(readings.is_empty());
    assert_eq!(readings, TimePointSequence::new("readings"));
}

#[test]
fn into_events_round_trips_from_events() {
    let readings = from_events([(30, 'c'), (10, 'a'), (20, 'b')]);
    let events = readings.clone().into_events();

    assert_eq!(events.len(), 3);
    assert_eq!(events[0].timestamp(), 10);
    assert_eq!(TimePointSequence::from_events("readings", events), readings);
}

#[test]
fn negative_timestamps_sort_before_positive_ones() {
    assert_eq!(
        timestamps(&inserted([(5, 'c'), (-10, 'a'), (0, 'b')])),
        [-10, 0, 5]
    );
}

#[test]
fn several_events_may_share_an_instant() {
    let readings = inserted([(10, 'a'), (10, 'b'), (20, 'c')]);

    assert_eq!(readings.len(), 3);
    assert_eq!(readings.instant_count(), 2);
    assert_eq!(readings.get(10).len(), 2);
    assert_eq!(timestamps(&readings), [10, 10, 20]);
}

#[test]
fn events_sharing_an_instant_keep_insertion_order() {
    assert_eq!(
        values(&inserted([(10, 'c'), (10, 'a'), (10, 'b')])),
        ['c', 'a', 'b']
    );
}

#[test]
fn an_out_of_order_insert_lands_after_events_sharing_its_instant() {
    // 'z' arrives last but belongs at instant 10, after 'a'.
    let readings = inserted([(10, 'a'), (30, 'c'), (10, 'z')]);

    assert_eq!(values(&readings), ['a', 'z', 'c']);
}

#[test]
fn extending_keeps_source_order_within_an_instant() {
    assert_eq!(
        values(&extended([(10, 'c'), (20, 'd'), (10, 'a')])),
        ['c', 'a', 'd']
    );
}

#[test]
fn remove_takes_every_event_at_the_instant() {
    let mut readings = inserted([(10, 'a'), (10, 'b'), (20, 'c')]);

    let removed: Vec<char> = readings
        .remove(10)
        .into_iter()
        .map(TimePointEvent::into_value)
        .collect();

    assert_eq!(removed, ['a', 'b']);
    assert_eq!(readings.len(), 1);
    assert_eq!(readings.instant_count(), 1);
    assert!(!readings.contains(10));
}

#[test]
fn remove_keeps_the_surrounding_events_in_order() {
    let mut readings = inserted([(10, 'a'), (20, 'b'), (30, 'c')]);
    readings.remove(20);

    assert_eq!(timestamps(&readings), [10, 30]);
}

#[test]
fn removing_an_absent_instant_changes_nothing() {
    let mut readings = inserted([(10, 'a')]);

    assert!(readings.remove(99).is_empty());
    assert!(readings.remove(-99).is_empty());
    assert_eq!(readings.len(), 1);
}

#[test]
fn len_stays_exact_across_interleaved_mutations() {
    let mut readings = inserted([(10, 'a'), (10, 'b'), (20, 'c')]);
    assert_eq!(readings.len(), 3);

    readings.remove(10);
    assert_eq!(readings.len(), 1);

    readings.extend([TimePointEvent::new(30, 'd'), TimePointEvent::new(30, 'e')]);
    assert_eq!(readings.len(), 3);

    readings.insert(TimePointEvent::new(20, 'f'));
    assert_eq!(readings.len(), 4);
    assert_eq!(timestamps(&readings), [20, 20, 30, 30]);

    readings.clear();
    assert_eq!(readings.len(), 0);
    assert_eq!(readings.instant_count(), 0);
    assert!(readings.is_empty());
}

#[test]
fn len_counts_events_while_instant_count_counts_instants() {
    let readings = inserted([(10, 'a'), (10, 'b'), (10, 'c')]);

    assert_eq!(readings.len(), 3);
    assert_eq!(readings.instant_count(), 1);
}

#[test]
fn get_is_empty_for_an_instant_that_holds_nothing() {
    let readings = inserted([(10, 'a'), (30, 'b')]);

    assert!(readings.get(20).is_empty());
    assert!(readings.get(0).is_empty());
    assert!(readings.get(99).is_empty());
    assert!(!readings.contains(20));
}

#[test]
fn as_slice_exposes_every_event_in_order() {
    let readings = inserted([(20, 'b'), (10, 'a')]);

    assert_eq!(readings.as_slice().len(), 2);
    assert_eq!(readings.as_slice()[0].timestamp(), 10);
}

#[test]
fn nth_and_indexing_read_by_position() {
    let readings = inserted([(20, 'b'), (10, 'a')]);

    assert_eq!(readings.nth(0).map(TimePointEvent::timestamp), Some(10));
    assert_eq!(readings.nth(1).map(TimePointEvent::timestamp), Some(20));
    assert!(readings.nth(2).is_none());
    assert_eq!(readings[1].timestamp(), 20);
}

#[test]
#[should_panic(expected = "index out of bounds")]
fn indexing_past_the_end_panics() {
    let readings = inserted([(10, 'a')]);

    let _ = readings[5];
}

#[test]
fn range_excludes_its_end_and_includes_its_start() {
    let readings = inserted([(10, 'a'), (20, 'b'), (30, 'c')]);

    let window: Vec<i64> = readings
        .range(10..30)
        .iter()
        .map(TimePointEvent::timestamp)
        .collect();
    assert_eq!(window, [10, 20]);
}

#[test]
fn range_honours_inclusive_and_unbounded_ends() {
    let readings = inserted([(10, 'a'), (20, 'b'), (30, 'c')]);

    assert_eq!(readings.range(10..=30).len(), 3);
    assert_eq!(readings.range(20..).len(), 2);
    assert_eq!(readings.range(..20).len(), 1);
    assert_eq!(readings.range(..).len(), 3);
}

#[test]
fn range_between_occupied_instants_yields_nothing() {
    let readings = inserted([(10, 'a'), (30, 'b')]);

    assert!(readings.range(15..25).is_empty());
    assert!(readings.range(100..200).is_empty());
    assert!(readings.range(-200..-100).is_empty());
}

#[test]
fn range_yields_every_event_at_a_shared_instant() {
    let readings = inserted([(10, 'a'), (20, 'b'), (20, 'c'), (30, 'd')]);

    let window: Vec<char> = readings.range(20..30).iter().map(|e| *e.value()).collect();
    assert_eq!(window, ['b', 'c']);
}

#[test]
#[should_panic(expected = "range start is greater than range end")]
fn an_inverted_range_panics() {
    let readings = inserted([(10, 'a'), (30, 'b')]);

    // Spelled with explicit bounds because clippy rejects the literal
    // `30..10` outright.
    let _ = readings.range((Bound::Included(30), Bound::Excluded(10)));
}

#[test]
fn first_and_last_bracket_the_sequence() {
    let readings = inserted([(20, 'b'), (10, 'a'), (30, 'c')]);

    assert_eq!(readings.first().map(TimePointEvent::timestamp), Some(10));
    assert_eq!(readings.last().map(TimePointEvent::timestamp), Some(30));
}

#[test]
fn first_and_last_pick_the_right_end_of_a_shared_instant() {
    let readings = inserted([(10, 'a'), (10, 'b')]);

    assert_eq!(readings.first().map(|e| *e.value()), Some('a'));
    assert_eq!(readings.last().map(|e| *e.value()), Some('b'));
}

#[test]
fn before_and_after_include_an_exact_match() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    assert_eq!(readings.before(20).map(TimePointEvent::timestamp), Some(20));
    assert_eq!(readings.after(10).map(TimePointEvent::timestamp), Some(10));
}

#[test]
fn before_and_after_step_to_the_neighbouring_instant() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    assert_eq!(readings.before(15).map(TimePointEvent::timestamp), Some(10));
    assert_eq!(readings.after(15).map(TimePointEvent::timestamp), Some(20));
}

#[test]
fn before_and_after_pick_the_right_end_of_a_shared_instant() {
    let readings = inserted([(10, 'a'), (10, 'b')]);

    assert_eq!(readings.before(10).map(|e| *e.value()), Some('b'));
    assert_eq!(readings.after(10).map(|e| *e.value()), Some('a'));
}

#[test]
fn before_and_after_run_out_past_the_edges() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    assert!(readings.before(5).is_none());
    assert!(readings.after(25).is_none());
}

#[test]
fn nearest_picks_the_closer_side() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    assert_eq!(
        readings.nearest(12).map(TimePointEvent::timestamp),
        Some(10)
    );
    assert_eq!(
        readings.nearest(18).map(TimePointEvent::timestamp),
        Some(20)
    );
}

#[test]
fn nearest_breaks_a_tie_toward_the_earlier_event() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    assert_eq!(
        readings.nearest(15).map(TimePointEvent::timestamp),
        Some(10)
    );
}

#[test]
fn nearest_falls_back_to_whichever_side_exists() {
    let readings = inserted([(10, 'a')]);

    assert_eq!(readings.nearest(5).map(TimePointEvent::timestamp), Some(10));
    assert_eq!(
        readings.nearest(50).map(TimePointEvent::timestamp),
        Some(10)
    );
}

#[test]
fn nearest_survives_the_timestamp_extremes() {
    let readings = inserted([(i64::MIN, 'a'), (i64::MAX, 'b')]);

    assert_eq!(
        readings.nearest(-1).map(TimePointEvent::timestamp),
        Some(i64::MIN)
    );
    assert_eq!(
        readings.nearest(1).map(TimePointEvent::timestamp),
        Some(i64::MAX)
    );
}

#[test]
fn an_empty_sequence_answers_nothing() {
    let readings: TimePointSequence<char> = TimePointSequence::new("readings");

    assert!(readings.is_empty());
    assert_eq!(readings.len(), 0);
    assert_eq!(readings.instant_count(), 0);
    assert!(readings.get(10).is_empty());
    assert!(readings.as_slice().is_empty());
    assert!(readings.range(..).is_empty());
    assert!(readings.nth(0).is_none());
    assert!(readings.first().is_none());
    assert!(readings.last().is_none());
    assert!(readings.before(10).is_none());
    assert!(readings.after(10).is_none());
    assert!(readings.nearest(10).is_none());
    assert_eq!(readings.iter().count(), 0);
}

#[test]
fn a_sequence_says_what_it_records() {
    let readings: TimePointSequence<char> = TimePointSequence::new("temperature");

    assert_eq!(readings.to_string(), "temperature");
    assert_eq!(readings.label(), "temperature");
}

#[test]
fn set_label_renames_the_sequence() {
    let mut readings = inserted([(10, 'a')]);
    readings.set_label("renamed");
    assert_eq!(readings.label(), "renamed");
    assert_eq!(readings.to_string(), "renamed");

    readings.set_label(String::from("with a space ∪ symbols"));
    assert_eq!(readings.label(), "with a space ∪ symbols");
    assert_eq!(readings.len(), 1);
}

#[test]
fn equality_includes_the_name() {
    let temperature =
        TimePointSequence::from_events("temperature", vec![TimePointEvent::new(10, 1)]);
    let humidity = TimePointSequence::from_events("humidity", vec![TimePointEvent::new(10, 1)]);

    assert_ne!(temperature, humidity);
}

#[test]
fn from_events_round_trips_through_into_iter() {
    let readings = from_events([(30, 'c'), (10, 'a'), (20, 'b'), (10, 'z')]);

    let owned: Vec<(i64, char)> = readings
        .clone()
        .into_iter()
        .map(TimePointEvent::into_parts)
        .collect();
    assert_eq!(owned, [(10, 'a'), (10, 'z'), (20, 'b'), (30, 'c')]);

    assert_eq!(from_events(owned), readings);
}

#[test]
fn extend_merges_onto_occupied_instants() {
    let mut readings = inserted([(10, 'a')]);
    readings.extend([TimePointEvent::new(10, 'b'), TimePointEvent::new(20, 'c')]);

    assert_eq!(readings.len(), 3);
    assert_eq!(values(&readings), ['a', 'b', 'c']);
}

#[test]
fn extend_reorders_when_the_additions_arrive_out_of_order() {
    let mut readings = inserted([(20, 'b')]);
    readings.extend([TimePointEvent::new(30, 'c'), TimePointEvent::new(10, 'a')]);

    assert_eq!(timestamps(&readings), [10, 20, 30]);
}

#[test]
fn extend_onto_an_empty_sequence_still_orders() {
    let mut readings = TimePointSequence::new("readings");
    readings.extend([TimePointEvent::new(20, 'b'), TimePointEvent::new(10, 'a')]);

    assert_eq!(timestamps(&readings), [10, 20]);
}

#[test]
fn borrowed_iteration_leaves_the_sequence_usable() {
    let readings = inserted([(10, 'a'), (20, 'b')]);

    let borrowed: Vec<i64> = (&readings)
        .into_iter()
        .map(TimePointEvent::timestamp)
        .collect();

    assert_eq!(borrowed, [10, 20]);
    assert_eq!(readings.len(), 2);
}

#[test]
fn payload_may_be_a_non_copy_value() {
    let readings = inserted([(10, String::from("start")), (20, String::from("stop"))]);

    assert_eq!(readings.first().map(|e| e.value().as_str()), Some("start"));
    assert_eq!(readings.get(20)[0].value(), "stop");
}

#[test]
fn payload_may_be_a_collection() {
    let tags = BTreeSet::from([String::from("alpha"), String::from("beta")]);
    let readings = inserted([(10, tags.clone())]);

    assert_eq!(readings.get(10)[0].value(), &tags);
}

// ------------------------------------------------------------------ units

#[test]
fn a_new_sequence_has_no_unit() {
    assert_eq!(TimePointSequence::<f64>::new("latency").unit(), None);
    assert_eq!(
        TimePointSequence::from_events("latency", vec![TimePointEvent::new(1, 2.0)]).unit(),
        None
    );
    assert_eq!(inserted([(1, 2.0)]).unit(), None);
}

#[test]
fn set_unit_replaces_the_unit_and_keeps_the_data() {
    let mut latency = inserted([(10, 1.5), (20, 2.5)]);

    latency.set_unit(Some(Unit::Milliseconds));
    assert_eq!(latency.unit(), Some(Unit::Milliseconds));
    latency.set_unit(Some(Unit::Seconds));
    assert_eq!(latency.unit(), Some(Unit::Seconds));
    latency.set_unit(None);
    assert_eq!(latency.unit(), None);

    assert_eq!(latency, inserted([(10, 1.5), (20, 2.5)]));
}

#[test]
fn every_operation_returning_a_sequence_keeps_the_unit() {
    let mut latency = inserted([(10, 1_i64), (20, 2), (30, 3)]);
    latency.set_unit(Some(Unit::Seconds));
    let unit = Some(Unit::Seconds);

    assert_eq!(latency.slice(15..).unit(), unit);
    assert_eq!(latency.slice(25..25).unit(), unit, "an empty slice");
    assert_eq!(latency.clone().unit(), unit);
    assert_eq!(
        latency
            .clone()
            .with_observation_time(ObservationTime::new(0, 25).unwrap())
            .unit(),
        unit
    );

    let mut changed = latency.clone();
    changed.insert(TimePointEvent::new(40, 4));
    changed.extend([TimePointEvent::new(5, 0)]);
    changed.remove(20);
    changed.observe(&ObservationTime::new(0, 35).unwrap());
    assert_eq!(changed.unit(), unit);
    changed.clear();
    assert_eq!(changed.unit(), unit);
}

#[test]
fn equality_includes_the_unit() {
    let mut seconds = inserted([(10, 1_i64)]);
    seconds.set_unit(Some(Unit::Seconds));
    let mut milliseconds = seconds.clone();
    milliseconds.set_unit(Some(Unit::Milliseconds));
    let none = inserted([(10, 1_i64)]);

    assert_ne!(seconds, milliseconds);
    assert_ne!(seconds, none);
    assert_eq!(seconds, seconds.clone());
}

// The operators on point sequences.

/// A random point sequence of `label`, sometimes observed over more or less
/// than its events, which the operators must ignore.
fn random_points(random: &mut common::Random, label: &str) -> TimePointSequence<u64> {
    let drawn = random.below(9);
    let events = (0..drawn)
        .map(|order| {
            TimePointEvent::new(
                random.between(common::DOMAIN_START, common::DOMAIN_END),
                order,
            )
        })
        .collect();
    let sequence = TimePointSequence::from_events(label, events);
    match common::observation_time(random) {
        Some(observation_time) if random.chance(1, 2) => {
            sequence.with_observation_time(observation_time)
        }
        _ => sequence,
    }
}

#[test]
fn shift_gives_the_points_of_the_event_shift_under_the_label_given() {
    common::for_each_seed(common::property_cases(), |random, _| {
        let points = random_points(random, "p");
        let alpha = random.between(-10, 10);

        let shifted = shift(&points, alpha, "p shifted");

        assert_eq!(
            shifted.as_slice(),
            event_operators::shift(points.as_slice(), alpha).as_slice()
        );
        assert_eq!(shifted.label(), "p shifted");
        assert_eq!(shifted.unit(), None);
        assert_eq!(
            shifted.observation_time(),
            Some(ObservationTime::everything())
        );
    });
}

#[test]
fn a_shifted_sequence_is_observed_over_everything() {
    let mut points = TimePointSequence::from_events(
        "p",
        vec![TimePointEvent::new(10, 'a'), TimePointEvent::new(20, 'b')],
    )
    .with_observation_time(ObservationTime::new(0, 100).unwrap());
    points.set_unit(Some(Unit::Seconds));

    let shifted = shift(&points, 5, "later");

    assert_eq!(
        shifted
            .iter()
            .map(TimePointEvent::timestamp)
            .collect::<Vec<_>>(),
        [15, 25]
    );
    assert_eq!(
        shifted.observation_time(),
        Some(ObservationTime::everything())
    );
    assert_eq!(shifted.unit(), None);
}

#[test]
fn shifting_an_empty_sequence_gives_an_empty_one() {
    let empty = TimePointSequence::<f64>::new("empty");

    let shifted = shift(&empty, 5, "shifted");

    assert!(shifted.is_empty());
    assert_eq!(shifted.label(), "shifted");
    assert_eq!(
        shifted.observation_time(),
        Some(ObservationTime::everything())
    );
}

#[test]
fn a_point_shifted_onto_the_last_instant_is_kept() {
    let points = TimePointSequence::from_events(
        "p",
        vec![
            TimePointEvent::new(0, 'a'),
            TimePointEvent::new(i64::MAX - 1, 'b'),
        ],
    );

    let shifted = shift(&points, 5, "later");

    assert_eq!(
        shifted
            .iter()
            .map(TimePointEvent::timestamp)
            .collect::<Vec<_>>(),
        [5, i64::MAX]
    );
    assert_eq!(
        shifted.observation_time(),
        Some(ObservationTime::everything())
    );
}

/// A random point sequence of `label` over a few instants, holding `0` or
/// `1`, so arguments share instants and sometimes differ there; sometimes
/// observed over a window, which `and` and `or` must ignore.
fn random_values(random: &mut common::Random, label: &str) -> TimePointSequence<i64> {
    let drawn = random.below(6);
    let events = (0..drawn)
        .map(|_| TimePointEvent::new(random.between(0, 8), i64::from(random.chance(1, 4))))
        .collect();
    let sequence = TimePointSequence::from_events(label, events);
    match common::observation_time(random) {
        Some(observation_time) if random.chance(1, 2) => {
            sequence.with_observation_time(observation_time)
        }
        _ => sequence,
    }
}

#[test]
fn and_and_or_give_the_points_of_the_event_operators_under_the_label_given() {
    common::for_each_seed(common::property_cases(), |random, _| {
        let count = 1 + random.below(3);
        let sequences: Vec<TimePointSequence<i64>> =
            (0..count).map(|_| random_values(random, "p")).collect();
        let borrowed: Vec<&TimePointSequence<i64>> = sequences.iter().collect();
        let slices: Vec<&[TimePointEvent<i64>]> =
            sequences.iter().map(TimePointSequence::as_slice).collect();

        for (found, expected) in [
            (and(&borrowed, "both"), event_operators::and(&slices)),
            (or(&borrowed, "both"), event_operators::or(&slices)),
        ] {
            match (found, expected) {
                (Ok(found), Ok(expected)) => {
                    assert_eq!(found.as_slice(), expected.as_slice());
                    assert_eq!(found.label(), "both");
                    assert_eq!(found.unit(), None);
                    assert_eq!(
                        found.observation_time(),
                        Some(ObservationTime::everything())
                    );
                }
                (Err(found), Err(expected)) => assert_eq!(found, expected),
                (found, expected) => panic!("{found:?} is not {expected:?}"),
            }
        }
    });
}

#[test]
fn and_or_or_of_sequences_with_two_values_at_an_instant_is_refused() {
    let first = TimePointSequence::from_events("first", vec![TimePointEvent::new(4, 3_i64)]);
    let second = TimePointSequence::from_events("second", vec![TimePointEvent::new(4, 7_i64)]);
    assert_eq!(
        and(&[&first, &second], "both"),
        Err(SeveralValuesError { timestamp: 4 })
    );
    assert_eq!(
        or(&[&first, &second], "either"),
        Err(SeveralValuesError { timestamp: 4 })
    );
}

#[test]
fn and_and_or_of_sequences_keep_points_at_the_ends_of_the_range() {
    let first = TimePointSequence::from_events(
        "first",
        vec![
            TimePointEvent::new(i64::MIN, 1.5),
            TimePointEvent::new(i64::MAX, f64::NAN),
        ],
    );
    let both = and(&[&first, &first, &first], "three").expect("one value per instant");
    assert_eq!(both.len(), 2);
    assert_eq!(both.as_slice()[0], TimePointEvent::new(i64::MIN, 1.5));
    assert_eq!(both.as_slice()[1].timestamp(), i64::MAX);
    assert!(both.as_slice()[1].value().is_nan());
}

#[test]
fn state_active_between_of_sequences_is_a_closed_interval_sequence_observed_everywhere() {
    let mut motion = TimePointSequence::from_events(
        "motion",
        vec![
            TimePointEvent::new(1, "start"),
            TimePointEvent::new(3, "start"),
            TimePointEvent::new(9, "start"),
        ],
    );
    motion.set_unit(Some(Unit::Seconds));
    let ends = TimePointSequence::from_events(
        "ends",
        vec![TimePointEvent::new(5, 0_i64), TimePointEvent::new(7, 1)],
    )
    .with_observation_time(ObservationTime::new(0, 6).expect("a span"));

    let moving = state_active_between(&motion, &ends, "moving");
    assert_eq!(moving.label(), "moving");
    assert_eq!(moving.unit(), None);
    assert!(!moving.is_open());
    assert_eq!(
        moving.observation_time(),
        Some(ObservationTime::everything())
    );
    // The end at 7 lies outside the observation time of `ends`, and is read:
    // the operators ignore the observation time. The start at 9 is never
    // closed, so it gives no span.
    let spans: Vec<(i64, i64)> = moving.iter().map(|span| span.bounds()).collect();
    assert_eq!(spans, [(1, 5)]);
}

#[test]
fn state_active_between_of_sequences_agrees_with_its_definition_on_random_points() {
    common::for_each_seed(common::property_cases(), |random, _| {
        let draw = |random: &mut common::Random, label: &str| {
            let drawn = random.below(8);
            let events = (0..drawn)
                .map(|order| TimePointEvent::new(random.between(0, 16), order))
                .collect();
            TimePointSequence::from_events(label, events)
        };
        let starts = draw(random, "starts");
        let ends = draw(random, "ends");
        let result = state_active_between(&starts, &ends, "between");
        let expected =
            state_active_between_oracle::active_instants(starts.as_slice(), ends.as_slice(), 0..16);
        assert_eq!(
            state_active_between_oracle::covered(result.iter().map(|span| span.bounds())),
            expected,
            "starts {starts:?}, ends {ends:?}"
        );
    });
}
