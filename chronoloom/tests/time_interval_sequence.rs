#[path = "common/random.rs"]
mod common;

use chronoloom::primitives::interval::operators as event_operators;
use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
use chronoloom::sequences::interval::operators::{and, not, or, shift, transform};
use chronoloom::sequences::{ObservationTime, OperatorError, TimeIntervalSequence, Unit};

/// A pair of operands, each as its `(start, end)` bounds.
type OperandShapes<'a> = (&'a [(i64, i64)], &'a [(i64, i64)]);

/// A span, for tests where the bounds are known good.
fn span(start: i64, end: i64) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).expect("test bounds are ordered")
}

/// The state the helpers below build a timeline of.
///
/// Shared, rather than named per test, because equality now asks what a
/// timeline describes as well as which instants it covers: two timelines
/// built by two different helpers must still be able to come out equal.
/// Tests that are *about* the description name their own states instead.
const ATTRIBUTE: &str = "up";

/// Build a timeline of [`ATTRIBUTE`] from `(start, end)` pairs through
/// `from_spans`, observed always, so that the set algebra reads every instant
/// outside the spans as inactive.
fn from_spans(bounds: impl IntoIterator<Item = (i64, i64)>) -> TimeIntervalSequence {
    let sequence = TimeIntervalSequence::from_spans(
        ATTRIBUTE,
        bounds
            .into_iter()
            .map(|(start, end)| span(start, end))
            .collect(),
    )
    .with_observation_time(ObservationTime::everything());
    assert_normalized(&sequence);

    sequence
}

/// Build a timeline of [`ATTRIBUTE`] by inserting `(start, end)` pairs one
/// at a time into a timeline observed always, checking the invariant holds
/// after every step.
fn inserted(bounds: impl IntoIterator<Item = (i64, i64)>) -> TimeIntervalSequence {
    let mut sequence =
        TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(ObservationTime::everything());
    for (start, end) in bounds {
        sequence.insert(span(start, end)).unwrap();
        assert_normalized(&sequence);
    }

    sequence
}

/// The bounds a sequence reads, in order.
fn bounds(sequence: &TimeIntervalSequence) -> Vec<(i64, i64)> {
    sequence.iter().map(TimeIntervalEvent::bounds).collect()
}

/// Assert an operation means what it claims, one instant at a time.
///
/// Rather than trusting a hand-written list of expected spans — which can
/// encode the very off-by-one it is meant to catch — this checks that the
/// result covers exactly the instants the boolean rule says it should,
/// across the whole range the operands touch and a margin either side.
fn assert_covers(
    result: &TimeIntervalSequence,
    a: &TimeIntervalSequence,
    b: &TimeIntervalSequence,
    rule: impl Fn(bool, bool) -> bool,
) {
    assert_normalized(result);

    for timestamp in -5..=105 {
        assert_eq!(
            result.contains(timestamp),
            rule(a.contains(timestamp), b.contains(timestamp)),
            "instant {timestamp} is on the wrong side of the result",
        );
    }
}

/// Transform a timeline by shifts known to stay in range.
fn transformed(sequence: &TimeIntervalSequence, alpha: i64, beta: i64) -> TimeIntervalSequence {
    let result = sequence
        .transform(alpha, beta)
        .expect("test shifts stay inside the timestamp range");
    assert_normalized(&result);

    result
}

/// Assert two timelines cover the same instants, whatever they describe.
///
/// What the set-algebra identities are stated with: `A ∪ B` and `B ∪ A`
/// cover the same instants, but describe themselves differently, so full
/// equality is the wrong question to ask of them.
fn assert_same_coverage(left: &TimeIntervalSequence, right: &TimeIntervalSequence) {
    assert!(
        left.covers_same(right),
        "{left} covers {:?}, but {right} covers {:?}",
        bounds(left),
        bounds(right),
    );
}

/// Every operation, checked against its boolean rule on the same operands.
fn assert_all_operations(a: &TimeIntervalSequence, b: &TimeIntervalSequence) {
    assert_covers(&a.union(b), a, b, |x, y| x || y);
    assert_covers(&a.intersection(b), a, b, |x, y| x && y);
    assert_covers(&a.difference(b), a, b, |x, y| x && !y);
    assert_covers(&a.symmetric_difference(b), a, b, |x, y| x ^ y);
}

/// The invariants every method must restore: sorted, disjoint, with no two
/// spans left touching, and a duration that still totals what is there.
///
/// The duration check lives here, rather than in tests of its own, because
/// every builder and every operation result already passes through this —
/// so a mutation path that forgets to update the cache fails the whole
/// suite rather than only the tests that thought to look.
fn assert_normalized(sequence: &TimeIntervalSequence) {
    for pair in sequence.as_slice().windows(2) {
        assert!(
            pair[0].end() < pair[1].start(),
            "spans {:?} and {:?} should have merged",
            pair[0].bounds(),
            pair[1].bounds(),
        );
    }

    // The crate's own `span_ticks` is private, so recompute it here rather than
    // widen the API for a test. Via `i128` for the same reason it does: the
    // widest span in range is `i64::MAX - i64::MIN` ticks, which overflows
    // `i64` but is exactly `u64::MAX`.
    let recomputed: u64 = sequence
        .iter()
        .map(|span| {
            let (start, end) = span.bounds();
            u64::try_from(i128::from(end) - i128::from(start))
                .expect("a span always ends after it starts")
        })
        .sum();
    assert_eq!(
        sequence.active_duration(),
        recomputed,
        "active_duration disagrees with the spans {:?}",
        bounds(sequence),
    );
}

#[test]
fn disjoint_spans_are_all_kept_in_order() {
    assert_eq!(bounds(&inserted([(30, 40), (0, 10)])), [(0, 10), (30, 40)]);
    assert_eq!(
        bounds(&from_spans([(30, 40), (0, 10)])),
        [(0, 10), (30, 40)]
    );
}

#[test]
fn overlapping_spans_merge() {
    assert_eq!(bounds(&inserted([(0, 10), (5, 20)])), [(0, 20)]);
    assert_eq!(bounds(&from_spans([(0, 10), (5, 20)])), [(0, 20)]);
}

#[test]
fn touching_spans_merge() {
    // No instant separates [0, 5) from [5, 9), so they cover exactly [0, 9).
    assert_eq!(bounds(&inserted([(0, 5), (5, 9)])), [(0, 9)]);
    assert_eq!(bounds(&inserted([(5, 9), (0, 5)])), [(0, 9)]);
    assert_eq!(bounds(&from_spans([(5, 9), (0, 5)])), [(0, 9)]);
}

#[test]
fn a_span_barely_short_of_touching_stays_separate() {
    assert_eq!(bounds(&inserted([(0, 5), (6, 9)])), [(0, 5), (6, 9)]);
}

#[test]
fn overlap_on_either_side_extends_the_existing_span() {
    assert_eq!(bounds(&inserted([(10, 20), (15, 30)])), [(10, 30)]);
    assert_eq!(bounds(&inserted([(10, 20), (0, 15)])), [(0, 20)]);
}

#[test]
fn a_contained_span_changes_nothing() {
    let uptime = inserted([(0, 20), (5, 10)]);

    assert_eq!(bounds(&uptime), [(0, 20)]);
    assert_eq!(uptime.len(), 1);
}

#[test]
fn an_identical_span_changes_nothing() {
    assert_eq!(bounds(&inserted([(0, 20), (0, 20)])), [(0, 20)]);
}

#[test]
fn a_containing_span_replaces_what_it_covers() {
    assert_eq!(bounds(&inserted([(5, 10), (0, 20)])), [(0, 20)]);
}

#[test]
fn a_long_span_swallows_every_span_it_reaches() {
    let uptime = inserted([(0, 5), (10, 15), (20, 25), (30, 35), (2, 32)]);

    assert_eq!(bounds(&uptime), [(0, 35)]);
    assert_eq!(uptime.len(), 1);
}

#[test]
fn a_span_bridging_two_others_by_touching_them_merges_all_three() {
    assert_eq!(bounds(&inserted([(0, 5), (10, 15), (5, 10)])), [(0, 15)]);
}

#[test]
fn a_span_landing_in_a_gap_stays_separate() {
    let uptime = inserted([(0, 5), (30, 40), (10, 20)]);

    assert_eq!(bounds(&uptime), [(0, 5), (10, 20), (30, 40)]);
}

#[test]
fn insertion_and_bulk_construction_agree() {
    let spans = [(30, 40), (0, 10), (5, 20), (35, 50), (-10, -5)];

    assert_eq!(inserted(spans), from_spans(spans));
}

#[test]
fn sequences_covering_the_same_instants_are_equal() {
    let piecemeal = from_spans([(0, 5), (5, 10), (2, 7)]);
    let whole = from_spans([(0, 10)]);

    assert_eq!(piecemeal, whole);
    assert_eq!(piecemeal.len(), 1);
}

#[test]
fn len_counts_spans_after_merging_not_inserts() {
    let uptime = inserted([(0, 10), (5, 20), (15, 30)]);

    assert_eq!(uptime.len(), 1);
}

#[test]
fn negative_bounds_are_ordered_and_merged() {
    assert_eq!(
        bounds(&inserted([(-5, 5), (-20, -10), (-12, -3)])),
        [(-20, 5)]
    );
}

#[test]
fn the_timestamp_extremes_merge_without_overflowing() {
    // Merging only compares and takes min/max, so the widest possible spans
    // are no different from any others.
    let uptime = inserted([(i64::MIN, 0), (-1, i64::MAX)]);

    assert_eq!(bounds(&uptime), [(i64::MIN, i64::MAX)]);
}

#[test]
fn remove_takes_the_span_at_that_position() {
    let mut uptime = from_spans([(0, 10), (30, 40), (50, 60)]);

    assert_eq!(uptime.remove(1).bounds(), (30, 40));
    assert_eq!(bounds(&uptime), [(0, 10), (50, 60)]);
    assert_normalized(&uptime);
}

#[test]
#[should_panic(expected = "removal index")]
fn removing_past_the_end_panics() {
    let mut uptime = from_spans([(0, 10)]);

    let _ = uptime.remove(5);
}

#[test]
#[should_panic(expected = "index out of bounds")]
fn indexing_past_the_end_panics() {
    let uptime = from_spans([(0, 10)]);

    let _ = uptime[5];
}

#[test]
fn a_span_covers_its_start_but_not_its_end() {
    let uptime = from_spans([(10, 20)]);

    assert!(uptime.contains(10));
    assert!(uptime.contains(19));
    assert!(!uptime.contains(20));
    assert_eq!(uptime.at(10).map(TimeIntervalEvent::bounds), Some((10, 20)));
    assert!(uptime.at(20).is_none());
}

#[test]
fn lookups_find_nothing_in_a_gap_or_past_the_edges() {
    let uptime = from_spans([(10, 20), (30, 40)]);

    assert!(!uptime.contains(25));
    assert!(!uptime.contains(5));
    assert!(!uptime.contains(50));
    assert!(uptime.at(25).is_none());
}

#[test]
fn lookups_pick_the_right_span_among_several() {
    let uptime = from_spans([(0, 10), (30, 40), (50, 60)]);

    assert_eq!(uptime.at(35).map(TimeIntervalEvent::bounds), Some((30, 40)));
    assert_eq!(uptime.at(55).map(TimeIntervalEvent::bounds), Some((50, 60)));
    assert_eq!(uptime.at(5).map(TimeIntervalEvent::bounds), Some((0, 10)));
}

#[test]
fn first_and_last_bracket_the_sequence() {
    let uptime = from_spans([(30, 40), (0, 10)]);

    assert_eq!(uptime.first().map(TimeIntervalEvent::bounds), Some((0, 10)));
    assert_eq!(uptime.last().map(TimeIntervalEvent::bounds), Some((30, 40)));
}

#[test]
fn nth_reads_by_position() {
    let uptime = from_spans([(30, 40), (0, 10)]);

    assert_eq!(uptime.nth(0).map(TimeIntervalEvent::bounds), Some((0, 10)));
    assert_eq!(uptime.nth(1).map(TimeIntervalEvent::bounds), Some((30, 40)));
    assert!(uptime.nth(2).is_none());
    assert_eq!(uptime[1].bounds(), (30, 40));
}

#[test]
fn an_empty_sequence_answers_nothing() {
    let uptime = TimeIntervalSequence::new("uptime");

    assert!(uptime.is_empty());
    assert_eq!(uptime.len(), 0);
    assert!(uptime.as_slice().is_empty());
    assert!(uptime.nth(0).is_none());
    assert!(uptime.first().is_none());
    assert!(uptime.last().is_none());
    assert!(uptime.at(0).is_none());
    assert!(!uptime.contains(0));
    assert_eq!(uptime.iter().count(), 0);
}

#[test]
fn a_new_timeline_says_what_it_describes() {
    assert_eq!(TimeIntervalSequence::new("uptime").label(), "uptime");
}

#[test]
fn label_reads_back_the_state_a_timeline_was_named_for() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);

    assert_eq!(up.label(), "up");
    assert_eq!(up.to_string(), "up");
}

#[test]
fn set_label_replaces_the_label_and_keeps_the_data() {
    let mut idle = labelled("up").difference(&labelled("busy"));
    let spans = bounds(&idle);
    idle.set_label(String::from("idle"));

    assert_eq!(idle.label(), "idle");
    assert_eq!(idle.to_string(), "idle");
    assert_eq!(bounds(&idle), spans);
}

#[test]
fn a_transformed_timeline_says_so_in_its_label() {
    let alerts = TimeIntervalSequence::from_spans("alerts", vec![span(0, 10)]);

    assert_eq!(alerts.to_string(), "alerts");
    assert_eq!(transformed(&alerts, -2, 2).label(), "alerts[-2, 2]");
}

/// A timeline labelled `label`, over a span the label tests do not look at.
fn labelled(label: &str) -> TimeIntervalSequence {
    TimeIntervalSequence::from_spans(label, vec![span(0, 10)])
}

#[test]
fn each_operation_gives_its_own_default_label() {
    let (a, b) = (labelled("A"), labelled("B"));

    assert_eq!(a.union(&b).label(), "A ∪ B");
    assert_eq!(a.intersection(&b).label(), "A ∩ B");
    assert_eq!(a.difference(&b).label(), "A \\ B");
    assert_eq!(a.symmetric_difference(&b).label(), "A △ B");
    assert_eq!(a.complement().label(), "¬A");
    assert_eq!(transformed(&a, 1, 2).label(), "A[1, 2]");
}

#[test]
fn a_zero_transform_leaves_the_label_unchanged() {
    assert_eq!(transformed(&labelled("A"), 0, 0).label(), "A");
    assert_eq!(transformed(&labelled("A B"), 0, 0).label(), "A B");
}

#[test]
fn transforms_do_not_fold() {
    let a = labelled("A");

    assert_eq!(
        transformed(&transformed(&a, 1, 2), 3, 4).label(),
        "A[1, 2][3, 4]"
    );
    assert_eq!(
        transformed(&transformed(&a, 5, 5), -5, -5).label(),
        "A[5, 5][-5, -5]"
    );
}

#[test]
fn an_operand_with_a_space_is_grouped() {
    let (a, b, c) = (labelled("A"), labelled("B"), labelled("C"));
    let union = a.union(&b);

    assert_eq!(union.intersection(&c).label(), "(A ∪ B) ∩ C");
    assert_eq!(c.difference(&union).label(), "C \\ (A ∪ B)");
    assert_eq!(union.complement().label(), "¬(A ∪ B)");
    assert_eq!(transformed(&union, 1, 2).label(), "(A ∪ B)[1, 2]");
    // A chain of one operation is grouped too: the label is a description.
    assert_eq!(union.union(&c).label(), "(A ∪ B) ∪ C");
    // A label given with a space is grouped like a derived one.
    assert_eq!(
        labelled("air temperature").union(&a).label(),
        "(air temperature) ∪ A"
    );
}

#[test]
fn an_operand_whose_spaces_sit_inside_brackets_is_not_grouped() {
    let (a, b, c) = (labelled("A"), labelled("B"), labelled("C"));
    let shifted = transformed(&a, 1, 2);

    assert_eq!(shifted.union(&b).label(), "A[1, 2] ∪ B");
    assert_eq!(
        transformed(&a.union(&b), 1, 2).intersection(&c).label(),
        "(A ∪ B)[1, 2] ∩ C"
    );
    assert_eq!(a.union(&b).complement().union(&c).label(), "¬(A ∪ B) ∪ C");
    assert_eq!(shifted.complement().label(), "¬A[1, 2]");
}

#[test]
fn an_operand_with_unbalanced_brackets_is_grouped() {
    let c = labelled("C");

    assert_eq!(labelled("(x y").union(&c).label(), "((x y) ∪ C");
    assert_eq!(labelled("x)").union(&c).label(), "(x)) ∪ C");
    assert_eq!(labelled("a]b[").union(&c).label(), "(a]b[) ∪ C");
    assert_eq!(labelled("[x").complement().label(), "¬([x)");
    assert_eq!(transformed(&labelled("(x"), 1, 2).label(), "((x)[1, 2]");
}

#[test]
fn a_transformed_complement_is_grouped() {
    // Observed over a window, so the complement has bounds a shift can move.
    let a = labelled("A").with_observation_time(ObservationTime::new(-100, 100).unwrap());

    assert_eq!(transformed(&a.complement(), 1, 2).label(), "(¬A)[1, 2]");
    assert_eq!(
        transformed(&a.union(&labelled("B")).complement(), 1, 2).label(),
        "(¬(A ∪ B))[1, 2]"
    );
}

#[test]
fn an_empty_label_composes_as_it_is() {
    let (empty, a) = (labelled(""), labelled("A"));

    assert_eq!(empty.union(&a).label(), " ∪ A");
    assert_eq!(empty.complement().label(), "¬");
}

#[test]
fn timelines_of_different_states_are_never_equal() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
    let reachable = TimeIntervalSequence::from_spans("reachable", vec![span(0, 10)]);

    // The same instants, described two ways — which is coverage equality,
    // and the reason the helpers above all build the one state.
    assert!(up.covers_same(&reachable));
    assert_ne!(up, reachable);
}

#[test]
fn from_spans_accepts_nothing() {
    let uptime = TimeIntervalSequence::from_spans("uptime", vec![]);

    assert!(uptime.is_empty());
    assert_eq!(uptime, TimeIntervalSequence::new("uptime"));
}

#[test]
fn clear_empties_the_sequence() {
    let mut uptime = from_spans([(0, 10), (30, 40)]);
    uptime.clear();

    assert!(uptime.is_empty());
}

#[test]
fn collecting_round_trips_through_into_iter() {
    let uptime = from_spans([(30, 40), (0, 10), (5, 20)]);

    let spans: Vec<TimeIntervalEvent<()>> = uptime.clone().into_iter().collect();
    assert_eq!(spans.len(), 2);

    let rebuilt = TimeIntervalSequence::from_spans(ATTRIBUTE, spans)
        .with_observation_time(ObservationTime::everything());
    assert_eq!(rebuilt, uptime);
}

#[test]
fn into_spans_round_trips_from_spans() {
    let uptime = from_spans([(0, 10), (5, 20), (30, 40)]);
    let spans = uptime.clone().into_spans();

    assert_eq!(spans.len(), 2);
    assert_eq!(
        TimeIntervalSequence::from_spans(ATTRIBUTE, spans)
            .with_observation_time(ObservationTime::everything()),
        uptime
    );
}

#[test]
fn extend_normalizes_against_what_is_already_there() {
    let mut uptime = inserted([(0, 10)]);
    uptime.extend([span(5, 20), span(40, 50)]);
    assert_normalized(&uptime);

    assert_eq!(bounds(&uptime), [(0, 20), (40, 50)]);
}

#[test]
fn extend_onto_an_empty_sequence_still_normalizes() {
    let mut uptime = TimeIntervalSequence::new("uptime");
    uptime.extend([span(5, 20), span(0, 10)]);
    assert_normalized(&uptime);

    assert_eq!(bounds(&uptime), [(0, 20)]);
}

#[test]
fn every_operation_means_what_it_says_on_varied_shapes() {
    // Overlapping, nested, touching, disjoint, and interleaved operands,
    // each checked instant by instant against its boolean rule.
    let shapes: [OperandShapes<'_>; 8] = [
        (&[(0, 10)], &[(5, 15)]),
        (&[(0, 100)], &[(10, 20), (30, 40)]),
        (&[(0, 5)], &[(5, 9)]),
        (&[(0, 5)], &[(20, 30)]),
        (&[(0, 10), (20, 30)], &[(5, 25)]),
        (&[(0, 20)], &[(5, 10)]),
        (&[(0, 10), (20, 30), (40, 50)], &[(5, 15), (25, 45)]),
        (&[(10, 20)], &[(10, 20)]),
    ];

    for (left, right) in shapes {
        let a = from_spans(left.iter().copied());
        let b = from_spans(right.iter().copied());

        assert_all_operations(&a, &b);
        assert_all_operations(&b, &a);
    }
}

#[test]
fn every_operation_handles_an_empty_operand_on_either_side() {
    let a = from_spans([(0, 10), (20, 30)]);
    let empty =
        TimeIntervalSequence::new("empty").with_observation_time(ObservationTime::everything());

    assert_all_operations(&a, &empty);
    assert_all_operations(&empty, &a);
    assert_all_operations(&empty, &empty);
}

#[test]
fn touching_sequences_unite_but_never_intersect() {
    let a = from_spans([(0, 5)]);
    let b = from_spans([(5, 9)]);

    assert_eq!(bounds(&a.union(&b)), [(0, 9)]);
    assert!(a.intersection(&b).is_empty());
    assert_eq!(bounds(&a.difference(&b)), [(0, 5)]);
    assert_eq!(bounds(&a.symmetric_difference(&b)), [(0, 9)]);
}

#[test]
fn one_long_span_against_many_short_ones() {
    let up = from_spans([(0, 100)]);
    let busy = from_spans([(10, 20), (30, 40)]);

    assert_same_coverage(&up.intersection(&busy), &busy);
    assert_eq!(
        bounds(&up.difference(&busy)),
        [(0, 10), (20, 30), (40, 100)]
    );
    assert_same_coverage(&up.union(&busy), &up);
    assert_eq!(
        bounds(&up.symmetric_difference(&busy)),
        [(0, 10), (20, 30), (40, 100)]
    );
}

#[test]
fn a_span_straddling_two_of_ours_carves_both() {
    // `theirs` reaches past the end of the first span into the second, so
    // `difference` must advance its own index without dropping `theirs`.
    let mine = from_spans([(0, 10), (20, 30)]);
    let theirs = from_spans([(5, 25)]);

    assert_eq!(bounds(&mine.difference(&theirs)), [(0, 5), (25, 30)]);
    assert_all_operations(&mine, &theirs);
}

#[test]
fn operations_leave_both_operands_untouched() {
    let a = from_spans([(0, 10), (20, 30)]);
    let b = from_spans([(5, 25)]);
    let (a_before, b_before) = (a.clone(), b.clone());

    let _ = a.union(&b);
    let _ = a.intersection(&b);
    let _ = a.difference(&b);
    let _ = a.symmetric_difference(&b);

    assert_eq!(a, a_before);
    assert_eq!(b, b_before);

    // And both are still usable for further work.
    assert_eq!(a.union(&b), a_before.union(&b_before));
}

#[test]
fn operations_are_commutative_where_they_should_be() {
    let a = from_spans([(0, 10), (20, 30)]);
    let b = from_spans([(5, 25), (40, 50)]);

    assert_eq!(a.union(&b), b.union(&a));
    assert_eq!(a.intersection(&b), b.intersection(&a));
    assert_eq!(a.symmetric_difference(&b), b.symmetric_difference(&a));

    // Difference is the one that is not.
    assert_ne!(a.difference(&b), b.difference(&a));
}

#[test]
fn operations_against_itself_collapse() {
    let a = from_spans([(0, 10), (20, 30)]);

    assert_same_coverage(&a.union(&a), &a);
    assert_same_coverage(&a.intersection(&a), &a);
    assert!(a.difference(&a).is_empty());
    assert!(a.symmetric_difference(&a).is_empty());
}

#[test]
fn the_empty_sequence_is_the_identity_it_should_be() {
    let a = from_spans([(0, 10), (20, 30)]);
    let empty =
        TimeIntervalSequence::new("empty").with_observation_time(ObservationTime::everything());

    assert_same_coverage(&a.union(&empty), &a);
    assert!(a.intersection(&empty).is_empty());
    assert_same_coverage(&a.difference(&empty), &a);
    assert!(empty.difference(&a).is_empty());
    assert_same_coverage(&a.symmetric_difference(&empty), &a);
}

#[test]
fn absorption_laws_hold() {
    let a = from_spans([(0, 10), (20, 30)]);
    let b = from_spans([(5, 25)]);

    assert_same_coverage(&a.union(&a.intersection(&b)), &a);
    assert_same_coverage(&a.intersection(&a.union(&b)), &a);
}

#[test]
fn intersection_distributes_over_union_and_the_dual() {
    let a = from_spans([(0, 20), (40, 60)]);
    let b = from_spans([(10, 30)]);
    let c = from_spans([(15, 50)]);

    assert_same_coverage(
        &a.intersection(&b.union(&c)),
        &a.intersection(&b).union(&a.intersection(&c)),
    );
    assert_same_coverage(
        &a.union(&b.intersection(&c)),
        &a.union(&b).intersection(&a.union(&c)),
    );
}

#[test]
fn de_morgan_holds_relative_to_the_left_operand() {
    let a = from_spans([(0, 60)]);
    let b = from_spans([(10, 30)]);
    let c = from_spans([(20, 50)]);

    assert_same_coverage(
        &a.difference(&b.union(&c)),
        &a.difference(&b).intersection(&a.difference(&c)),
    );
    assert_same_coverage(
        &a.difference(&b.intersection(&c)),
        &a.difference(&b).union(&a.difference(&c)),
    );
}

#[test]
fn the_operations_agree_with_each_other() {
    let a = from_spans([(0, 10), (20, 30), (40, 50)]);
    let b = from_spans([(5, 25), (45, 60)]);

    // Symmetric difference is everything covered, minus what both share.
    assert_same_coverage(
        &a.symmetric_difference(&b),
        &a.union(&b).difference(&a.intersection(&b)),
    );
    // What is only ours, plus what we share, is everything of ours.
    assert_same_coverage(&a.difference(&b).union(&a.intersection(&b)), &a);
}

#[test]
fn operations_handle_negative_bounds() {
    let a = from_spans([(-20, -10), (-5, 5)]);
    let b = from_spans([(-15, 0)]);

    assert_eq!(bounds(&a.union(&b)), [(-20, 5)]);
    assert_eq!(bounds(&a.intersection(&b)), [(-15, -10), (-5, 0)]);
    assert_eq!(bounds(&a.difference(&b)), [(-20, -15), (0, 5)]);
}

#[test]
fn operations_survive_the_timestamp_extremes() {
    let widest = from_spans([(i64::MIN, i64::MAX)]);
    let middle = from_spans([(-1, 1)]);

    assert_same_coverage(&widest.union(&middle), &widest);
    assert_same_coverage(&widest.intersection(&middle), &middle);
    assert_eq!(
        bounds(&widest.difference(&middle)),
        [(i64::MIN, -1), (1, i64::MAX)]
    );
}

#[test]
fn borrowed_iteration_leaves_the_sequence_usable() {
    let uptime = from_spans([(0, 10), (30, 40)]);

    let seen: Vec<(i64, i64)> = (&uptime)
        .into_iter()
        .map(TimeIntervalEvent::bounds)
        .collect();

    assert_eq!(seen, [(0, 10), (30, 40)]);
    assert_eq!(uptime.len(), 2);
}

#[test]
fn an_empty_sequence_covers_no_time() {
    assert_eq!(TimeIntervalSequence::new("uptime").active_duration(), 0);
    assert_eq!(from_spans([]).active_duration(), 0);
}

#[test]
fn duration_totals_the_gaps_between_spans_away() {
    assert_eq!(from_spans([(0, 10)]).active_duration(), 10);
    assert_eq!(from_spans([(0, 10), (30, 40)]).active_duration(), 20);
    assert_eq!(from_spans([(-10, -4)]).active_duration(), 6);
}

#[test]
fn duration_counts_covered_instants_not_inserted_spans() {
    // Three spans covering `[0, 20)` between them, however they arrived.
    let overlapping = from_spans([(0, 10), (5, 15), (12, 20)]);
    assert_eq!(overlapping.len(), 1);
    assert_eq!(overlapping.active_duration(), 20);

    // Touching spans merge, and the whole is the sum of its parts here.
    assert_eq!(from_spans([(0, 5), (5, 9)]).active_duration(), 9);

    // The same coverage built any other way agrees.
    assert_eq!(inserted([(12, 20), (0, 10), (5, 15)]).active_duration(), 20);
    assert_eq!(from_spans([(0, 20)]).active_duration(), 20);
}

#[test]
fn inserting_adds_only_what_was_not_covered() {
    let mut uptime = inserted([(0, 10)]);
    assert_eq!(uptime.active_duration(), 10);

    // Into a gap: all of it is new.
    uptime.insert(span(30, 40)).unwrap();
    assert_eq!(uptime.active_duration(), 20);

    // Overlapping: only the part past the existing end.
    uptime.insert(span(5, 15)).unwrap();
    assert_eq!(uptime.active_duration(), 25);

    // Wholly covered: nothing new at all.
    uptime.insert(span(2, 8)).unwrap();
    assert_eq!(uptime.active_duration(), 25);

    // Bridging the gap adds the gap itself, and nothing more.
    uptime.insert(span(15, 30)).unwrap();
    assert_eq!(uptime.len(), 1);
    assert_eq!(uptime.active_duration(), 40);
    assert_normalized(&uptime);
}

#[test]
fn a_span_swallowing_several_trades_them_for_the_whole() {
    let mut uptime = inserted([(0, 10), (20, 30), (40, 50)]);
    assert_eq!(uptime.active_duration(), 30);

    uptime.insert(span(5, 45)).unwrap();

    assert_eq!(bounds(&uptime), [(0, 50)]);
    assert_eq!(uptime.active_duration(), 50);
}

#[test]
fn removing_gives_back_exactly_what_that_span_covered() {
    let mut uptime = from_spans([(0, 10), (30, 40), (50, 55)]);
    assert_eq!(uptime.active_duration(), 25);

    uptime.remove(1);
    assert_eq!(uptime.active_duration(), 15);
    assert_normalized(&uptime);

    uptime.remove(0);
    assert_eq!(uptime.active_duration(), 5);

    uptime.remove(0);
    assert_eq!(uptime.active_duration(), 0);
    assert!(uptime.is_empty());
}

#[test]
fn clearing_resets_the_duration() {
    let mut uptime = from_spans([(0, 10), (30, 40)]);
    uptime.clear();

    assert_eq!(uptime.active_duration(), 0);
}

#[test]
fn extending_totals_the_same_as_building_at_once() {
    let mut piecemeal = from_spans([(0, 10)]);
    piecemeal.extend([span(5, 20), span(40, 50)]);

    assert_eq!(piecemeal.active_duration(), 30);
    assert_eq!(
        piecemeal.active_duration(),
        from_spans([(0, 20), (40, 50)]).active_duration(),
    );
}

#[test]
fn the_operations_account_for_every_instant_they_move() {
    let a = from_spans([(0, 10), (20, 30)]);
    let b = from_spans([(5, 25)]);

    // The pieces of `a` partition `a`: what it shares with `b` plus what it
    // keeps to itself is everything it covered, with nothing double-counted.
    assert_eq!(
        a.intersection(&b).active_duration() + a.difference(&b).active_duration(),
        a.active_duration(),
    );

    // Inclusion-exclusion, the same statement from the union's side.
    assert_eq!(
        a.union(&b).active_duration() + a.intersection(&b).active_duration(),
        a.active_duration() + b.active_duration(),
    );

    // XOR is the union minus the shared part, counted once.
    assert_eq!(
        a.symmetric_difference(&b).active_duration(),
        a.union(&b).active_duration() - a.intersection(&b).active_duration(),
    );
}

#[test]
fn duration_is_exact_where_a_single_span_would_saturate() {
    // `TimeIntervalEvent::duration` clamps this to `i64::MAX`; the sequence
    // must not, and `u64` is exactly wide enough to say so.
    let widest = from_spans([(i64::MIN, i64::MAX)]);
    assert_eq!(widest.active_duration(), u64::MAX);
    assert_eq!(widest.as_slice()[0].duration(), i64::MAX);

    // Carving the middle out leaves everything but those two ticks.
    let carved = widest.difference(&from_spans([(-1, 1)]));
    assert_eq!(bounds(&carved), [(i64::MIN, -1), (1, i64::MAX)]);
    assert_eq!(carved.active_duration(), u64::MAX - 2);

    // And putting it back restores the total, through the merge branch.
    let mut restored = carved;
    restored.insert(span(-1, 1)).unwrap();
    assert_same_coverage(&restored, &widest);
    assert_eq!(restored.active_duration(), u64::MAX);
}

#[test]
fn transforming_by_nothing_changes_nothing() {
    let uptime = from_spans([(0, 10), (20, 30)]);

    assert_eq!(transformed(&uptime, 0, 0), uptime);
    assert!(transformed(&TimeIntervalSequence::new(ATTRIBUTE), 3, -3).is_empty());
}

#[test]
fn an_equal_shift_translates_every_instant() {
    let uptime = from_spans([(0, 10), (20, 30)]);
    let later = transformed(&uptime, 7, 7);

    assert_eq!(bounds(&later), [(7, 17), (27, 37)]);

    // Nothing widened or narrowed, so the covered instants only moved.
    assert_eq!(later.active_duration(), uptime.active_duration());
    for timestamp in -5..=105 {
        assert_eq!(later.contains(timestamp + 7), uptime.contains(timestamp));
    }
}

#[test]
fn widening_merges_a_gap_it_closes_and_leaves_a_narrower_one_open() {
    // Two ticks of slack on each side close a four-tick gap to exactly
    // zero, and touching spans cover an unbroken stretch.
    assert_eq!(
        bounds(&transformed(&from_spans([(0, 10), (14, 20)]), -2, 2)),
        [(-2, 22)]
    );

    // One tick more of gap than the shift can close keeps them apart.
    assert_eq!(
        bounds(&transformed(&from_spans([(0, 10), (15, 20)]), -2, 2)),
        [(-2, 12), (13, 22)]
    );
}

#[test]
fn narrowing_drops_spans_no_wider_than_the_shrinkage() {
    // Narrowing by three: a span of exactly three ticks has no interior
    // left, while one of four keeps a single tick.
    let uptime = from_spans([(0, 3), (10, 14), (20, 40)]);

    assert_eq!(bounds(&transformed(&uptime, 3, 0)), [(13, 14), (23, 40)]);
}

#[test]
fn a_long_enough_widening_collapses_a_whole_chain() {
    let flapping = from_spans([(0, 1), (5, 6), (10, 11), (15, 16)]);

    assert_eq!(bounds(&transformed(&flapping, -3, 3)), [(-3, 19)]);
}

#[test]
fn widening_only_merges_and_narrowing_only_drops() {
    let uptime = from_spans([(0, 10), (12, 22), (24, 25)]);

    // Widening keeps every instant it started from — it can merge spans,
    // but never removes one.
    let wider = transformed(&uptime, -2, 0);
    assert!(wider.len() <= uptime.len());
    for timestamp in -5..=105 {
        assert!(!uptime.contains(timestamp) || wider.contains(timestamp));
    }

    // Narrowing covers nothing new — it can drop spans, but never brings
    // two together, so every gap it started with is still there.
    let narrower = transformed(&uptime, 2, 0);
    assert!(narrower.len() <= uptime.len());
    for timestamp in -5..=105 {
        assert!(!narrower.contains(timestamp) || uptime.contains(timestamp));
    }
    assert_eq!(bounds(&narrower), [(2, 10), (14, 22)]);
}

#[test]
fn transforms_add_up_until_one_of_them_loses_something() {
    let uptime = from_spans([(0, 10), (20, 30)]);

    // Nothing merges or vanishes along the way, so the shifts just sum.
    // The labels differ, since transforms do not fold.
    let stepwise = transformed(&transformed(&uptime, 1, 2), 3, -1);
    assert!(stepwise.covers_same(&transformed(&uptime, 4, 1)));

    // Once a widening has swallowed a gap, narrowing back cannot reopen it:
    // the two spans are one span now, and it simply narrows.
    let swallowed = transformed(&from_spans([(0, 10), (12, 22)]), -1, 1);
    assert_eq!(bounds(&swallowed), [(-1, 23)]);
    assert_eq!(bounds(&transformed(&swallowed, 1, -1)), [(0, 22)]);
}

#[test]
fn a_shift_past_the_end_of_time_is_rejected() {
    let late = from_spans([(0, i64::MAX - 1)]);

    assert_eq!(
        late.transform(0, 2),
        Err(IntervalError::BoundOverflow {
            bound: i64::MAX - 1,
            shift: 2,
        })
    );

    let early = from_spans([(i64::MIN + 1, 0)]);
    assert_eq!(
        early.transform(-2, 0),
        Err(IntervalError::BoundOverflow {
            bound: i64::MIN + 1,
            shift: -2,
        })
    );

    // The receiver is borrowed, so a rejected transform costs it nothing.
    assert_eq!(bounds(&late), [(0, i64::MAX - 1)]);
    assert_eq!(bounds(&early), [(i64::MIN + 1, 0)]);
}

#[test]
fn a_bound_landing_exactly_on_the_limit_is_accepted() {
    assert_eq!(
        bounds(&transformed(&from_spans([(0, i64::MAX - 1)]), 0, 1)),
        [(0, i64::MAX)]
    );
    assert_eq!(
        bounds(&transformed(&from_spans([(i64::MIN + 1, 0)]), -1, 0)),
        [(i64::MIN, 0)]
    );
}

#[test]
fn equality_ignores_the_duration_and_stays_coverage_equality() {
    let piecemeal = from_spans([(0, 5), (5, 10), (2, 7)]);
    let whole = from_spans([(0, 10)]);

    assert_eq!(piecemeal, whole);
    assert_eq!(piecemeal.active_duration(), whole.active_duration());

    // Same span count and same total, but not the same instants.
    let shifted = from_spans([(0, 5), (10, 15)]);
    let elsewhere = from_spans([(20, 25), (30, 35)]);
    assert_eq!(shifted.active_duration(), elsewhere.active_duration());
    assert_ne!(shifted, elsewhere);
}

/// The observation time `[start, end)`.
fn window(start: i64, end: i64) -> ObservationTime {
    ObservationTime::new(start, end).unwrap()
}

/// A timeline of [`ATTRIBUTE`] observed over `[0, 100)`, opened at `start`.
fn open_over_a_window(start: i64) -> TimeIntervalSequence {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(0, 100));
    up.start_at(start).unwrap();
    up
}

/// An instant just short of the end of time.
const LAST: i64 = i64::MAX - 1;

/// `timeline` opened at `start`, then observed up to [`LAST`]: known active
/// up to there, which a start alone never claims.
fn open_everywhere(mut timeline: TimeIntervalSequence, start: i64) -> TimeIntervalSequence {
    timeline.start_at(start).unwrap();
    timeline.with_observation_time(window(i64::MIN, LAST))
}

#[test]
fn an_open_last_span_is_held_by_the_timeline_and_reaches_the_observation_time_end() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(-100, 100));
    up.insert(span(0, 5)).unwrap();
    up.start_at(10).unwrap();
    assert_normalized(&up);

    assert!(up.is_open());
    assert_eq!(up.open_start(), Some(10));
    assert_eq!(bounds(&up), [(0, 5), (10, 100)]);
    assert!(up.contains(99) && !up.contains(100));
    assert!(!up.contains(7));

    let up = open_over_a_window(10);
    assert_eq!(bounds(&up), [(10, 100)]);
    assert!(up.is_open());
}

#[test]
fn a_closed_span_to_the_end_of_time_is_not_open() {
    let to_the_end = from_spans([(10, i64::MAX)]);
    let mut inserted =
        TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(ObservationTime::everything());
    inserted.insert(span(10, i64::MAX)).unwrap();

    assert!(!to_the_end.is_open() && !inserted.is_open());
    assert_eq!(to_the_end.open_start(), None);
    assert_eq!(inserted, to_the_end);

    let started = open_over_a_window(10);
    let to_the_window = to_the_end.clone().with_observation_time(window(0, 100));
    assert!(started.covers_same(&to_the_window));
    assert_ne!(started, to_the_window);
}

#[test]
fn a_start_grown_from_the_data_is_unknown_after_its_instant() {
    // The observation time grows from the data: the start adds its own instant only.
    let mut up = TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(0, 5)]);
    up.start_at(10).unwrap();
    assert!(up.is_open());
    assert_eq!(bounds(&up), [(0, 5), (10, 11)]);
    assert_eq!(up.observation_time(), Some(window(0, 11)));
    assert_eq!(up.active_duration(), 6);

    // The complement, and `Not`, is unknown past it rather than inactive.
    let not_up = up.complement();
    assert_eq!(bounds(&not_up), [(5, 10)]);
    assert!(!not_up.is_observed(11) && !not_up.contains(50));

    // An end grows the observation time to it, and no further.
    up.end_at(30).unwrap();
    assert_eq!(bounds(&up), [(0, 5), (10, 30)]);
    assert_eq!(up.observation_time(), Some(window(0, 30)));
    assert_eq!(
        up,
        TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(0, 5), span(10, 30)])
    );
}

#[test]
fn a_start_does_not_grow_the_observation_time_past_what_was_observed() {
    let up = open_over_a_window(10);
    assert_eq!(up.observation_time(), Some(window(0, 100)));
    assert!(up.is_observed(99) && !up.is_observed(100));

    // A start outside the observation time grows it to hold its own instant, and the
    // instants between become known inactive.
    let mut late = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(0, 100));
    late.start_at(150).unwrap();
    assert_eq!(late.observation_time(), Some(window(0, 151)));
    assert_eq!(bounds(&late), [(150, 151)]);
    assert!(late.is_observed(120) && !late.contains(120));
}

#[test]
fn a_start_then_an_end_equals_the_span_inserted_over_the_same_observation_time() {
    let cases = [
        (Some(window(0, 100)), 10, 20),
        (Some(window(0, 100)), 10, 120),
        (Some(window(0, 100)), 150, 170),
        (None, 3, 9),
    ];
    // A new timeline is observed over no instant, the last case.
    let observed_over = |observation_time: Option<ObservationTime>| {
        let timeline = TimeIntervalSequence::new(ATTRIBUTE);
        match observation_time {
            Some(observation_time) => timeline.with_observation_time(observation_time),
            None => timeline,
        }
    };
    for (observation_time, start, end) in cases {
        let mut fed = observed_over(observation_time);
        fed.start_at(start).unwrap();
        fed.end_at(end).unwrap();
        assert_normalized(&fed);

        let mut inserted = observed_over(observation_time);
        inserted.insert(span(start, end)).unwrap();

        assert_eq!(fed, inserted, "[{start}, {end})");
        assert!(!fed.is_open());
    }

    // On a new timeline, unobserved, the end covers the same span and the
    // observation time is the span.
    let mut fed = TimeIntervalSequence::new(ATTRIBUTE);
    fed.start_at(-5).unwrap();
    fed.end_at(5).unwrap();
    assert_eq!(bounds(&fed), [(-5, 5)]);
    assert_eq!(fed.observation_time(), Some(window(-5, 5)));
}

#[test]
fn the_observation_time_after_a_start_then_an_end_stops_at_the_end() {
    let mut up = open_over_a_window(10);
    up.end_at(50).unwrap();

    assert_eq!(up.observation_time(), Some(window(0, 100)));
    assert!(!up.is_observed(100));
    assert_eq!(bounds(&up.complement()), [(0, 10), (50, 100)]);
}

#[test]
fn the_complement_of_an_open_span_is_unknown_past_the_observation_time() {
    let up = open_over_a_window(10);
    let not_up = up.complement();

    assert_eq!(bounds(&not_up), [(0, 10)]);
    assert_eq!(not_up.observation_time(), Some(window(0, 100)));
    assert!(!not_up.is_observed(150) && !not_up.contains(150));
    assert!(!not_up.is_open());
}

#[test]
fn observing_less_keeps_the_span_open_and_a_later_end_is_accepted() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(i64::MIN, 200));
    up.start_at(10).unwrap();

    up.observe(&window(i64::MIN, 100));
    assert!(up.is_open());
    assert_eq!(bounds(&up), [(10, 100)]);

    up.end_at(120).unwrap();
    assert!(!up.is_open());
    assert_eq!(bounds(&up), [(10, 120)]);
    assert_eq!(up.observation_time(), Some(window(i64::MIN, 120)));
}

#[test]
fn growing_the_observation_time_extends_the_open_span() {
    let up = open_over_a_window(10).with_observation_time(window(0, 200));
    assert_eq!(bounds(&up), [(10, 200)]);
    assert!(up.is_open());

    // Inserting before the open span grows the observation time, and the open span
    // covers what it grew by.
    let mut up = open_over_a_window(10);
    up.insert(span(-20, -10)).unwrap();
    assert_eq!(bounds(&up), [(-20, -10), (10, 100)]);
    assert_eq!(up.observation_time(), Some(window(-20, 100)));
    // A wider observation time set afterwards: the open span covers it to its end.
    let mut up = up.with_observation_time(window(-20, 160));
    assert_eq!(bounds(&up), [(-20, -10), (10, 160)]);
    assert_eq!(up.open_start(), Some(10));
    up.end_at(155).unwrap();
    assert_eq!(bounds(&up), [(-20, -10), (10, 155)]);
    assert!(up.is_observed(158) && !up.contains(158));
}

#[test]
fn the_active_duration_of_an_open_span_stops_at_the_observation_time_end() {
    let up = open_over_a_window(0);
    assert_eq!(up.active_duration(), 100);

    // On a new timeline, the instant of the start alone.
    let mut started = TimeIntervalSequence::new(ATTRIBUTE);
    started.start_at(0).unwrap();
    assert_eq!(started.active_duration(), 1);

    // Observed always, the open span reaches the end of time.
    let everything = started.with_observation_time(ObservationTime::everything());
    assert_eq!(everything.active_duration(), i64::MAX as u64);
    assert_eq!(bounds(&everything), [(0, i64::MAX)]);
    assert!(everything.is_open());

    let mut everywhere = open_everywhere(TimeIntervalSequence::new(ATTRIBUTE), 0);
    assert_eq!(everywhere.active_duration(), LAST as u64);
    everywhere.observe(&window(-50, 30));
    assert_eq!(everywhere.active_duration(), 30);
}

#[test]
fn a_span_starting_inside_the_open_span_is_refused() {
    let mut up = open_over_a_window(10);
    let before = up.clone();

    for start in [11, 20, 150] {
        assert_eq!(
            up.insert(span(start, start + 10)),
            Err(IntervalError::AfterOpenSpan { open: 10, start })
        );
    }
    // Starting at the open instant, it comes before the start in time order.
    assert_eq!(
        up.insert(span(10, 20)),
        Err(IntervalError::StartBeforeLastEnd { end: 20, start: 10 })
    );
    // Refused before anything is recorded, the observation time included.
    assert_eq!(up, before);
}

#[test]
fn a_span_starting_before_the_open_span_merges_into_it() {
    let mut up = TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(0, 2)]);
    up.start_at(10).unwrap();

    // Ending at the open instant: touching the open span, it merges into it.
    up.insert(span(5, 10)).unwrap();
    assert_eq!(bounds(&up), [(0, 2), (5, 11)]);
    assert_eq!(up.open_start(), Some(5));

    up.insert(span(1, 5)).unwrap();
    assert_eq!(bounds(&up), [(0, 11)]);
    assert_eq!(up.open_start(), Some(0));
    assert_normalized(&up);

    up.end_at(30).unwrap();
    assert_eq!(
        up,
        TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(0, 30)])
    );
}

#[test]
fn extend_skips_the_spans_insert_refuses() {
    let mut up = open_over_a_window(10);
    let before = up.clone();
    up.extend([span(0, 5), span(5, 20), span(20, 30), span(200, 210)]);
    assert_normalized(&up);

    // Only `[0, 5)` ends at or before the open instant.
    let mut inserted_one_by_one = before.clone();
    inserted_one_by_one.insert(span(0, 5)).unwrap();
    assert_eq!(up, inserted_one_by_one);
    assert_eq!(bounds(&up), [(0, 5), (10, 100)]);
    assert_eq!(up.open_start(), Some(10));

    // `[200, 210)` was not fed: an end leaves 205 unknown, as before it.
    let mut fed = open_over_a_window(10);
    fed.extend([span(200, 210)]);
    assert_eq!(fed, before);
    fed.end_at(150).unwrap();
    let mut not_fed = before;
    not_fed.end_at(150).unwrap();
    assert_eq!(fed, not_fed);
    assert_eq!(bounds(&fed), [(10, 150)]);
    assert!(!fed.is_observed(205));
}

#[test]
fn slicing_keeps_an_open_span_open_and_cut_at_the_range() {
    let mut up = from_spans([(0, 5)]).with_observation_time(window(-100, 100));
    up.start_at(10).unwrap();

    let before = up.slice(..50);
    assert_eq!(bounds(&before), [(0, 5), (10, 50)]);
    assert!(before.is_open());

    // Opened at the start of the range, which holds no earlier instant.
    let after = up.slice(20..);
    assert_eq!(bounds(&after), [(20, 100)]);
    assert_eq!(after.open_start(), Some(20));
}

#[test]
fn set_operations_are_open_where_an_open_operand_keeps_them_ongoing() {
    let open_up = open_everywhere(TimeIntervalSequence::new(ATTRIBUTE), 10);
    // Observed always, known inactive from 40 to the end of time.
    let closed = from_spans([(0, 20), (30, 40)]);

    // Open, keeping what `[0, 20)` covers after 10 when it ends.
    let union = open_up.union(&from_spans([(0, 20)]));
    assert_eq!(bounds(&union), [(0, LAST)]);
    assert_eq!(union.open_start(), Some(0));
    let mut ended = union.clone();
    ended.end_at(15).unwrap();
    assert_eq!(bounds(&ended), [(0, 20)]);
    // `[30, 40)` lies apart from the open instant: an end would cut it off,
    // so that union is closed.
    let union = open_up.union(&closed);
    assert_eq!(bounds(&union), [(0, LAST)]);
    assert!(!union.is_open());
    let difference = open_up.difference(&closed);
    assert_eq!(bounds(&difference), [(20, 30), (40, LAST)]);
    assert_eq!(difference.open_start(), Some(40));
    let only_one = open_up.symmetric_difference(&closed);
    assert_eq!(only_one.open_start(), Some(40));
    assert_eq!(closed.symmetric_difference(&open_up).open_start(), Some(40));

    // Ongoing nowhere: inactive for good, or ended by a closed operand.
    let bounded = from_spans([(0, 5)]).with_observation_time(ObservationTime::new(0, 50).unwrap());
    let forever = from_spans([(50, i64::MAX)]);
    let shifted = open_up.transform(5, 0).unwrap();
    assert_eq!(bounds(&shifted), [(15, LAST)]);
    for derived in [
        shifted,
        open_up.intersection(&closed),
        closed.difference(&open_up),
        open_up.complement(),
        closed.complement(),
        // Set against one unknown after its observation time, or known active for good.
        open_up.difference(&bounded),
        open_up.symmetric_difference(&forever),
        open_up.symmetric_difference(&bounded),
    ] {
        assert!(!derived.is_open(), "{derived}");
    }
    assert_all_operations(&open_up, &closed);
}

#[test]
fn an_intersection_is_open_while_every_operand_holds_and_one_is_open() {
    let observed = ObservationTime::new(0, 100).unwrap();
    let open_at = |at: i64| {
        let mut timeline = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(observed);
        timeline.start_at(at).unwrap();
        timeline
    };

    // Both open: from the later start.
    let both = open_at(10).intersection(&open_at(30));
    assert_eq!(bounds(&both), [(30, 100)]);
    assert_eq!(both.open_start(), Some(30));

    // Open and known active to the end of time: from the later of the two.
    let forever = from_spans([(5, 15), (50, i64::MAX)]);
    let held = open_at(10).intersection(&forever);
    assert_eq!(bounds(&held), [(10, 15), (50, 100)]);
    assert_eq!(held.open_start(), Some(50));
    assert_eq!(forever.intersection(&open_at(60)).open_start(), Some(60));

    // A closed operand unknown after its observation time ends the ongoing state.
    let bounded = from_spans([(0, 100)]).with_observation_time(observed);
    assert!(!open_at(10).intersection(&bounded).is_open());
    // Two closed operands known active for good are closed too.
    assert!(!forever.intersection(&forever).is_open());
}

#[test]
fn a_union_is_open_unless_an_operand_is_known_active_for_good() {
    let observed = ObservationTime::new(0, 100).unwrap();
    let open_at = |at: i64| {
        let mut timeline = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(observed);
        timeline.start_at(at).unwrap();
        timeline
    };

    // Two open operands: from the earlier start.
    let either = open_at(10).union(&open_at(50));
    assert_eq!(bounds(&either), [(10, 100)]);
    assert_eq!(either.open_start(), Some(10));
    // It was opened at 10: an end before it is refused, and one past the
    // observation time grows it.
    let mut ended = either.clone();
    assert!(ended.end_at(10).is_err());
    ended.end_at(120).unwrap();
    assert_eq!(bounds(&ended), [(10, 120)]);

    // Unknown after its observation time, a closed operand does not end it.
    let bounded = from_spans([(0, 5)]).with_observation_time(observed);
    assert_eq!(open_at(10).union(&bounded).open_start(), Some(10));

    // Known active for good, it makes the union closed, cut to the observation time
    // both observe.
    let forever = from_spans([(50, i64::MAX)]);
    let union = open_at(10).union(&forever);
    assert_eq!(bounds(&union), [(10, 100)]);
    assert!(!union.is_open());
}

/// `a`, opened at 20 and observed over `[0, 100)`.
fn open_over_a_hundred() -> TimeIntervalSequence {
    let mut a = TimeIntervalSequence::new(ATTRIBUTE)
        .with_observation_time(ObservationTime::new(0, 100).unwrap());
    a.start_at(20).unwrap();
    a
}

#[test]
fn closing_a_derived_open_union_keeps_what_the_other_operand_covers() {
    // A closed span across the open instant: kept up to its end.
    let c = from_spans([(10, 30)]);
    let mut union = open_over_a_hundred().union(&c);
    assert_eq!(union.open_start(), Some(10));
    union.end_at(25).unwrap();
    let mut a = open_over_a_hundred();
    a.end_at(25).unwrap();
    assert_eq!(union, a.union(&c));
    assert_eq!(bounds(&union), [(10, 30)]);

    // What an operand recorded across the instant it was opened.
    let mut d = open_over_a_hundred().union(&from_spans([(10, 40)]));
    let empty =
        TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(ObservationTime::everything());
    let mut union = d.union(&empty);
    union.end_at(25).unwrap();
    d.end_at(25).unwrap();
    assert_eq!(union, d.union(&empty));
    assert_eq!(bounds(&union), [(10, 40)]);
}

#[test]
fn a_derived_result_that_an_end_would_cut_apart_is_closed() {
    // `c` records `[50, 60)` after the open instant, apart from it: an end
    // of the union at 30 would cut it off, so the union is closed.
    let c = from_spans([(50, 60)]).with_observation_time(window(0, 200));
    let union = open_over_a_hundred().union(&c);
    assert!(!union.is_open());
    assert_eq!(bounds(&union), [(20, 100)]);
    assert_eq!(union.observation_time(), Some(window(0, 100)));
}

#[test]
fn a_union_of_open_operands_with_a_closed_span_between_their_starts_is_closed() {
    // `b` holds `[30, 40)` between the instant `a` was opened and its own:
    // an end of the union before 30 would cut it off, so the union is closed.
    let a = open_over_a_hundred();
    let mut b = from_spans([(30, 40)]).with_observation_time(ObservationTime::new(0, 100).unwrap());
    b.start_at(50).unwrap();

    let union = a.union(&b);
    assert!(!union.is_open());
    assert_eq!(bounds(&union), [(20, 100)]);
    // The intersection is opened where both are, with nothing cut off.
    let intersection = a.intersection(&b);
    assert_eq!(bounds(&intersection), [(30, 40), (50, 100)]);
    assert_eq!(intersection.open_start(), Some(50));
}

#[test]
fn a_derived_open_span_starts_where_its_operands_all_hold_and_ends_after() {
    // `g` is observed from 50 on, and is inactive: the difference is
    // ongoing from 50, where the observation times of its operands overlap.
    let f = open_over_a_hundred();
    let g = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(50, i64::MAX));
    let difference = f.difference(&g);
    assert_eq!(difference.open_start(), Some(50));
    assert_eq!(bounds(&difference), [(50, 100)]);

    // It cannot be closed before its own start, although `f` can.
    let mut early = difference.clone();
    assert_eq!(early.end_at(30), Err(IntervalError::NoOpenSpan { end: 30 }));
    assert_eq!(early, difference);
    let mut later = difference.clone();
    later.end_at(250).unwrap();
    assert_eq!(bounds(&later), [(50, 250)]);
    assert!(later.is_observed(50) && !later.is_observed(250));

    // Observed from 200 on, `g` shares no instant with `f`: the difference
    // is observed nowhere, so it is closed.
    let g = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(200, i64::MAX));
    let difference = f.difference(&g);
    assert!(!difference.is_open());
    assert!(difference.is_empty());
    assert_eq!(difference.observation_time(), None);
}

#[test]
fn removing_part_of_the_open_span_closes_it() {
    let mut up = from_spans([(0, 5)]);
    up.start_at(10).unwrap();

    up.remove(0);
    assert!(up.is_open());

    up.remove(0);
    assert!(!up.is_open() && up.is_empty());
    assert_eq!(up.end_at(20), Err(IntervalError::NoOpenSpan { end: 20 }));
}

#[test]
fn inserting_inside_the_observation_time_before_the_open_span_keeps_it_settled() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(0, 20));
    up.start_at(10).unwrap();

    // Inside the observation time: the open start follows the merge.
    up.insert(span(5, 10)).unwrap();
    assert_eq!(bounds(&up), [(5, 20)]);
    assert_eq!(up.open_start(), Some(5));
    assert_eq!(up.active_duration(), 15);
    assert_normalized(&up);

    // Growing the observation time before the open span: the open start follows.
    up.insert(span(-10, 6)).unwrap();
    assert_eq!(bounds(&up), [(-10, 20)]);
    assert_eq!(up.open_start(), Some(-10));
    assert_eq!(up.active_duration(), 30);
    assert_normalized(&up);
}

#[test]
fn clearing_closes_the_open_span() {
    let mut up = open_over_a_window(10);
    up.clear();

    assert!(!up.is_open() && up.is_empty());
    assert_eq!(up.active_duration(), 0);
}

// Starts and ends

#[test]
fn starts_and_ends_give_the_timeline_of_the_same_spans() {
    let shapes: [&[(i64, i64)]; 4] = [
        &[],
        &[(0, 5)],
        &[(0, 5), (5, 9), (20, 30)],
        &[(-10, -2), (3, 4), (40, i64::MAX)],
    ];
    for shape in shapes {
        let whole = from_spans(shape.iter().copied());

        let mut fed = TimeIntervalSequence::new(ATTRIBUTE).with_observation_time(window(-100, 100));
        for &(start, end) in shape {
            fed.start_at(start).unwrap();
            fed.end_at(end).unwrap();
            assert_normalized(&fed);
        }

        let whole = whole.with_observation_time(fed.observation_time().unwrap());
        assert_eq!(fed, whole, "{shape:?}");
        assert_eq!(fed.active_duration(), whole.active_duration());
    }
}

#[test]
fn a_start_opens_a_last_span_and_an_end_closes_it() {
    let mut up = from_spans([(0, 5)]).with_observation_time(window(-100, 100));

    up.start_at(10).unwrap();
    assert_eq!(bounds(&up), [(0, 5), (10, 100)]);
    assert!(up.is_open());

    up.end_at(15).unwrap();
    assert_eq!(bounds(&up), [(0, 5), (10, 15)]);
    assert_eq!(up.active_duration(), 10);
    assert_eq!(
        up,
        from_spans([(0, 5), (10, 15)]).with_observation_time(window(-100, 100))
    );
}

#[test]
fn a_start_at_the_end_of_the_last_span_re_opens_it() {
    let mut up = from_spans([(0, 5)]).with_observation_time(window(-100, 100));

    up.start_at(5).unwrap();
    assert_eq!(bounds(&up), [(0, 100)]);

    up.end_at(9).unwrap();
    assert_eq!(
        up,
        from_spans([(0, 9)]).with_observation_time(window(-100, 100))
    );
    assert_eq!(up.active_duration(), 9);
}

#[test]
fn a_start_while_a_span_is_open_is_refused() {
    let mut up = from_spans([(0, 5)]);
    up.start_at(10).unwrap();
    let before = up.clone();

    for at in [3, 10, 12] {
        assert_eq!(
            up.start_at(at),
            Err(IntervalError::AfterOpenSpan {
                open: 10,
                start: at
            })
        );
    }
    assert_eq!(up, before);
}

#[test]
fn a_start_before_the_end_of_the_last_span_is_refused() {
    let mut up = from_spans([(0, 5), (10, 20)]);
    let before = up.clone();

    for at in [-3, 12, 19] {
        assert_eq!(
            up.start_at(at),
            Err(IntervalError::StartBeforeLastEnd { end: 20, start: at })
        );
    }
    assert_eq!(up, before);
}

#[test]
fn a_start_at_the_last_instant_is_refused() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE);

    assert_eq!(
        up.start_at(i64::MAX),
        Err(IntervalError::EndNotAfterStart {
            start: i64::MAX,
            end: i64::MAX
        })
    );
    assert!(up.is_empty());
}

#[test]
fn an_end_with_no_span_open_is_refused() {
    let mut empty = TimeIntervalSequence::new(ATTRIBUTE);
    assert_eq!(empty.end_at(5), Err(IntervalError::NoOpenSpan { end: 5 }));
    assert!(empty.is_empty());

    let mut closed = from_spans([(0, 5)]);
    assert_eq!(closed.end_at(8), Err(IntervalError::NoOpenSpan { end: 8 }));
    assert_eq!(closed, from_spans([(0, 5)]));
}

#[test]
fn an_end_not_after_the_start_of_the_open_span_is_refused() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE);
    up.start_at(10).unwrap();
    let before = up.clone();

    // No span is open at those instants yet.
    for at in [10, 4] {
        assert_eq!(up.end_at(at), Err(IntervalError::NoOpenSpan { end: at }));
    }
    assert_eq!(up, before);

    up.end_at(11).unwrap();
    assert_eq!(bounds(&up), [(10, 11)]);
}

#[test]
fn an_end_before_the_instant_a_span_was_re_opened_is_refused() {
    // Re-opened at the end of the last span: one span to read, but `[10, 20)`
    // was recorded before it was re-opened.
    let mut up = TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(10, 20)]);
    up.start_at(20).unwrap();
    assert_eq!(up.open_start(), Some(10));
    let before = up.clone();
    for at in [5, 10, 15, 20] {
        assert_eq!(up.end_at(at), Err(IntervalError::NoOpenSpan { end: at }));
        assert_eq!(up, before);
    }
    up.end_at(25).unwrap();
    assert_eq!(
        up,
        TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(10, 25)])
    );

    // The same with the span inserted rather than built.
    let mut up = TimeIntervalSequence::new(ATTRIBUTE);
    up.insert(span(0, 10)).unwrap();
    up.start_at(10).unwrap();
    let before = up.clone();
    assert_eq!(up.end_at(5), Err(IntervalError::NoOpenSpan { end: 5 }));
    assert_eq!(up, before);
    assert_eq!(bounds(&up), [(0, 11)]);
}

#[test]
fn a_span_before_the_instant_a_span_was_re_opened_is_accepted() {
    let mut up = inserted([(0, 10)]);
    up.start_at(10).unwrap();

    // Before 10, though inside the span it reads as.
    up.insert(span(5, 8)).unwrap();
    up.insert(span(5, 10)).unwrap();
    let before = up.clone();
    assert_eq!(
        up.insert(span(5, 15)),
        Err(IntervalError::StartBeforeLastEnd { end: 15, start: 10 })
    );
    assert_eq!(
        up.insert(span(10, 12)),
        Err(IntervalError::StartBeforeLastEnd { end: 12, start: 10 })
    );
    assert_eq!(up, before);
    assert_eq!(up.open_start(), Some(0));

    up.end_at(12).unwrap();
    assert_eq!(bounds(&up), [(0, 12)]);
    assert_eq!(up.active_duration(), 12);
}

#[test]
fn a_span_reaching_across_the_open_instant_is_refused() {
    for open in [
        open_over_a_window(10),
        open_everywhere(TimeIntervalSequence::new(ATTRIBUTE), 10),
    ] {
        let mut up = open.clone();
        for (start, end) in [(5, 11), (5, 20), (9, 200), (10, 11), (i64::MIN, i64::MAX)] {
            assert_eq!(
                up.insert(span(start, end)),
                Err(IntervalError::StartBeforeLastEnd { end, start: 10 })
            );
        }
        // Refused before anything is recorded, the observation time included.
        assert_eq!(up, open);

        // Ending at the open instant, it merges into the open span.
        up.insert(span(5, 10)).unwrap();
        assert_eq!(up.open_start(), Some(5));
    }
}

#[test]
fn an_end_keeps_what_a_derived_open_span_recorded_across_its_open_instant() {
    let mut up =
        open_over_a_window(10).union(&from_spans([(5, 20)]).with_observation_time(window(0, 100)));
    assert_eq!(up.open_start(), Some(5));

    // Before the open instant: refused, the inserted span kept whole.
    let before = up.clone();
    assert_eq!(up.end_at(7), Err(IntervalError::NoOpenSpan { end: 7 }));
    assert_eq!(up, before);

    // Inside the inserted span: it stays covered, and inactive only after it.
    let mut early = up.clone();
    early.end_at(15).unwrap();
    assert_eq!(bounds(&early), [(5, 20)]);
    assert_eq!(early.active_duration(), 15);
    assert_eq!(bounds(&early.complement()), [(0, 5), (20, 100)]);
    assert_normalized(&early);

    // After it: the closed span reaches further.
    let mut late = up.clone();
    late.end_at(30).unwrap();
    assert_eq!(bounds(&late), [(5, 30)]);
}

#[test]
fn narrowing_the_observation_time_cuts_what_was_recorded_across_the_open_instant() {
    let mut up =
        open_over_a_window(10).union(&from_spans([(5, 50)]).with_observation_time(window(0, 100)));
    up.observe(&window(0, 30));

    // Growing the observation time back does not bring back what narrowing cut.
    let mut up = up.with_observation_time(window(0, 100));
    assert_eq!(bounds(&up), [(5, 100)]);
    up.end_at(15).unwrap();
    assert_eq!(bounds(&up), [(5, 30)]);
    assert_eq!(bounds(&up.complement()), [(0, 5), (30, 100)]);

    // Cut before the open instant: the open span is known over no instant,
    // so the timeline is closed, and growing the observation time back
    // brings back inactive instants.
    let up =
        open_over_a_window(10).union(&from_spans([(5, 50)]).with_observation_time(window(0, 100)));
    let cut = up.slice(..8);
    assert!(!cut.is_open());
    let cut = cut.with_observation_time(window(0, 100));
    assert_eq!(bounds(&cut), [(5, 8)]);
}

#[test]
fn an_end_at_the_last_instant_closes_the_span() {
    let mut up = TimeIntervalSequence::new(ATTRIBUTE);
    up.start_at(10).unwrap();

    up.end_at(i64::MAX).unwrap();
    assert!(!up.is_open());
    assert_eq!(
        up,
        TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(10, i64::MAX)])
    );
    assert_eq!(
        up.end_at(i64::MAX),
        Err(IntervalError::NoOpenSpan { end: i64::MAX })
    );
}

#[test]
fn the_refusals_of_starts_and_ends_name_the_instant() {
    assert_eq!(
        IntervalError::StartBeforeLastEnd { end: 20, start: 12 }.to_string(),
        "the start (12) comes before the end (20) of the last span"
    );
    assert_eq!(
        IntervalError::NoOpenSpan { end: 8 }.to_string(),
        "no span is open to end at (8)"
    );
}

// ------------------------------------------------------------------ units

/// A timeline of [`ATTRIBUTE`] over `bounds`, in `unit`.
fn in_unit(bounds: &[(i64, i64)], unit: Option<Unit>) -> TimeIntervalSequence {
    let mut timeline = from_spans(bounds.iter().copied());
    timeline.set_unit(unit);
    timeline
}

/// The results of the four set operations on `a` and `b`.
fn set_operations(a: &TimeIntervalSequence, b: &TimeIntervalSequence) -> [TimeIntervalSequence; 4] {
    [
        a.union(b),
        a.intersection(b),
        a.difference(b),
        a.symmetric_difference(b),
    ]
}

#[test]
fn a_new_timeline_has_no_unit() {
    assert_eq!(TimeIntervalSequence::new("up").unit(), None);
    assert_eq!(from_spans([(0, 5)]).unit(), None);
}

#[test]
fn set_unit_replaces_the_unit_and_keeps_the_data() {
    let mut timeline = from_spans([(0, 5), (10, 20)]);

    timeline.set_unit(Some(Unit::Seconds));
    assert_eq!(timeline.unit(), Some(Unit::Seconds));
    timeline.set_unit(Some(Unit::Milliseconds));
    assert_eq!(timeline.unit(), Some(Unit::Milliseconds));
    timeline.set_unit(None);
    assert_eq!(timeline.unit(), None);

    assert_eq!(bounds(&timeline), [(0, 5), (10, 20)]);
}

#[test]
fn set_operations_keep_a_unit_both_operands_share() {
    for unit in [Some(Unit::Seconds), Some(Unit::Milliseconds), None] {
        let a = in_unit(&[(0, 10)], unit);
        let b = in_unit(&[(5, 15)], unit);
        for result in set_operations(&a, &b) {
            assert_eq!(result.unit(), unit, "{result}");
        }
    }
}

#[test]
fn set_operations_drop_a_unit_the_operands_disagree_on() {
    let pairs = [
        (Some(Unit::Seconds), Some(Unit::Milliseconds)),
        (Some(Unit::Seconds), None),
        (None, Some(Unit::Milliseconds)),
    ];
    for (left, right) in pairs {
        let a = in_unit(&[(0, 10)], left);
        let b = in_unit(&[(5, 15)], right);
        for result in set_operations(&a, &b)
            .into_iter()
            .chain(set_operations(&b, &a))
        {
            assert_eq!(result.unit(), None, "{result} of {left:?} and {right:?}");
        }
    }
}

#[test]
fn set_operations_on_open_timelines_follow_the_same_unit_rule() -> Result<(), IntervalError> {
    let mut a = in_unit(&[(0, 10)], Some(Unit::Seconds));
    a.start_at(20)?;
    let mut b = in_unit(&[(5, 15)], Some(Unit::Seconds));
    b.start_at(25)?;

    for result in set_operations(&a, &b) {
        assert_eq!(result.unit(), Some(Unit::Seconds), "{result}");
    }

    b.set_unit(None);
    for result in set_operations(&a, &b) {
        assert_eq!(result.unit(), None, "{result}");
    }
    Ok(())
}

#[test]
fn every_other_operation_keeps_the_unit() -> Result<(), IntervalError> {
    // Grown from its data, so that the open span is not stored to the end of
    // time, where the transform would overflow.
    let mut timeline = TimeIntervalSequence::from_spans(ATTRIBUTE, vec![span(0, 10), span(20, 30)]);
    timeline.set_unit(Some(Unit::Milliseconds));
    timeline.start_at(40)?;
    let unit = Some(Unit::Milliseconds);

    assert_eq!(timeline.complement().unit(), unit);
    assert_eq!(timeline.transform(1, 2)?.unit(), unit);
    assert_eq!(timeline.transform(0, 0)?.unit(), unit);
    assert_eq!(timeline.slice(5..25).unit(), unit);
    assert_eq!(timeline.slice(50..50).unit(), unit, "an empty slice");
    assert_eq!(
        timeline
            .clone()
            .with_observation_time(ObservationTime::new(0, 100).unwrap())
            .unit(),
        unit
    );

    let mut observed = timeline.clone();
    observed.observe(&ObservationTime::new(5, 25).unwrap());
    assert_eq!(observed.unit(), unit);

    let mut changed = timeline.clone();
    changed.insert(span(12, 14))?;
    changed.extend([span(14, 16), span(-5, 0)]);
    changed.end_at(50)?;
    changed.remove(0);
    assert_eq!(changed.unit(), unit);
    changed.clear();
    assert_eq!(changed.unit(), unit);
    Ok(())
}

#[test]
fn equality_includes_the_unit_and_covers_same_does_not() {
    let seconds = in_unit(&[(0, 10)], Some(Unit::Seconds));
    let milliseconds = in_unit(&[(0, 10)], Some(Unit::Milliseconds));
    let none = in_unit(&[(0, 10)], None);

    assert_ne!(seconds, milliseconds);
    assert_ne!(seconds, none);
    assert_eq!(seconds, in_unit(&[(0, 10)], Some(Unit::Seconds)));
    assert!(seconds.covers_same(&milliseconds));
    assert!(seconds.covers_same(&none));
}

#[test]
fn record_interval_without_an_end_opens_a_span_as_start_at() {
    let mut recorded = from_spans([(0, 5)]);
    let mut started = recorded.clone();
    recorded.record_interval(10, None).unwrap();
    started.start_at(10).unwrap();
    assert_eq!(recorded, started);
    assert_eq!(recorded.open_start(), Some(10));

    // Refused as `start_at` refuses it, and nothing changes.
    let before = recorded.clone();
    assert_eq!(
        recorded.record_interval(12, None),
        Err(IntervalError::AfterOpenSpan {
            open: 10,
            start: 12
        })
    );
    assert_eq!(recorded, before);
}

#[test]
fn record_interval_from_the_open_instant_closes_the_span_as_end_at() {
    // Re-opened at 5: the open span starts at 0, and is closed from 5.
    let mut recorded = from_spans([(0, 5)]);
    recorded.start_at(5).unwrap();
    let mut ended = recorded.clone();
    recorded.record_interval(5, Some(8)).unwrap();
    ended.end_at(8).unwrap();
    assert_eq!(recorded, ended);
    assert!(!recorded.is_open());
    assert_eq!(bounds(&recorded), [(0, 8)]);

    // An end at or before the open instant is refused as `end_at` refuses it.
    let mut open = TimeIntervalSequence::new(ATTRIBUTE);
    open.start_at(5).unwrap();
    let before = open.clone();
    assert_eq!(
        open.record_interval(5, Some(5)),
        Err(IntervalError::NoOpenSpan { end: 5 })
    );
    assert_eq!(open, before);
}

#[test]
fn record_interval_otherwise_inserts_the_whole_span() {
    let mut recorded = from_spans([(0, 5)]);
    recorded.record_interval(3, Some(9)).unwrap();
    assert_eq!(recorded, from_spans([(0, 9)]));

    // An end not after the start is refused, and nothing changes.
    for end in [9, 2] {
        assert_eq!(
            recorded.record_interval(9, Some(end)),
            Err(IntervalError::EndNotAfterStart { start: 9, end })
        );
    }
    assert_eq!(recorded, from_spans([(0, 9)]));

    // While a span is open, a span from another instant is inserted, and
    // refused as `insert` refuses it.
    recorded.start_at(20).unwrap();
    recorded.record_interval(12, Some(15)).unwrap();
    assert_eq!(bounds(&recorded)[..2], [(0, 9), (12, 15)]);
    assert_eq!(
        recorded.record_interval(25, Some(30)),
        Err(IntervalError::AfterOpenSpan {
            open: 20,
            start: 25
        })
    );
}

/// An open timeline observed from 0 to 100, holding `[0, 5)` then opened at 10.
fn open_at_ten() -> TimeIntervalSequence {
    let mut up = TimeIntervalSequence::new("up")
        .with_observation_time(ObservationTime::new(0, 100).unwrap());
    up.insert(TimeIntervalEvent::span(0, 5).unwrap()).unwrap();
    up.start_at(10).unwrap();
    up
}

#[test]
fn narrowing_an_open_timeline_to_end_at_or_before_its_open_instant_closes_it() {
    let up = open_at_ten();
    let mut observed = up.clone();
    observed.observe(&ObservationTime::new(0, 10).unwrap());
    let set = up
        .clone()
        .with_observation_time(ObservationTime::new(2, 8).unwrap());

    for (closed, observation_time, spans) in [
        (up.slice(..8), ObservationTime::new(0, 8).ok(), vec![(0, 5)]),
        (
            up.slice(..10),
            ObservationTime::new(0, 10).ok(),
            vec![(0, 5)],
        ),
        (observed, ObservationTime::new(0, 10).ok(), vec![(0, 5)]),
        (set, ObservationTime::new(2, 8).ok(), vec![(2, 5)]),
    ] {
        assert!(!closed.is_open(), "{:?}", closed.observation_time());
        assert_eq!(closed.observation_time(), observation_time);
        let bounds: Vec<_> = closed.iter().map(TimeIntervalEvent::bounds).collect();
        assert_eq!(bounds, spans);
        assert_eq!(closed.open_start(), None);
    }
}

#[test]
fn slicing_an_open_timeline_away_from_every_instant_gives_a_closed_unobserved_one() {
    let up = open_at_ten();
    for empty in [up.slice(200..), up.slice(50..50)] {
        assert!(!empty.is_open());
        assert_eq!(empty.observation_time(), None);
        assert!(empty.is_empty());
    }
}

#[test]
fn narrowing_an_open_timeline_to_start_after_its_open_instant_opens_it_there() {
    let up = open_at_ten();
    let mut later = up.slice(50..80);
    assert_eq!(later.open_start(), Some(50));
    assert_eq!(
        later
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect::<Vec<_>>(),
        [(50, 80)]
    );
    // Opened at 50 now: an end before it is refused, rather than adding back
    // what the slice cut.
    assert_eq!(later.end_at(30), Err(IntervalError::NoOpenSpan { end: 30 }));
    later.end_at(60).unwrap();
    assert_eq!(
        later
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect::<Vec<_>>(),
        [(50, 60)]
    );
}

#[test]
fn a_set_operation_whose_observation_time_ends_before_the_open_instant_is_closed() {
    let up = open_at_ten();
    let early = TimeIntervalSequence::new("early")
        .with_observation_time(ObservationTime::new(0, 8).unwrap());
    let union = up.union(&early);
    assert!(!union.is_open());
    assert_eq!(union.observation_time(), ObservationTime::new(0, 8).ok());

    // Shared from 20 on: open from there.
    let late = TimeIntervalSequence::new("late")
        .with_observation_time(ObservationTime::new(20, i64::MAX).unwrap());
    let union = up.union(&late);
    assert_eq!(union.open_start(), Some(20));
}

// The operators on timelines.

/// A random closed timeline of `label`, sometimes observed over more or less
/// than its spans, which the operators must ignore.
fn random_timeline(random: &mut common::Random, label: &str) -> TimeIntervalSequence {
    let timeline = TimeIntervalSequence::from_spans(label, common::spans(random, 6));
    match common::observation_time(random) {
        Some(observation_time) if random.chance(1, 2) => {
            timeline.with_observation_time(observation_time)
        }
        _ => timeline,
    }
}

#[test]
fn operators_give_the_spans_of_the_event_operators_under_the_label_given() {
    common::for_each_seed(common::property_cases(), |random, _| {
        let a = random_timeline(random, "a");
        let b = random_timeline(random, "b");
        let alpha = random.between(-10, 10);
        let beta = random.between(-10, 10);

        let results = [
            (
                and(&a, &b, "a and b").unwrap(),
                event_operators::and(a.as_slice(), b.as_slice()),
                "a and b",
            ),
            (
                or(&a, &b, "a or b").unwrap(),
                event_operators::or(a.as_slice(), b.as_slice()),
                "a or b",
            ),
            (
                not(&a, "not a").unwrap(),
                event_operators::not(a.as_slice()),
                "not a",
            ),
            (
                shift(&a, alpha, "a shifted").unwrap(),
                event_operators::shift(a.as_slice(), alpha),
                "a shifted",
            ),
            (
                transform(&a, alpha, beta, "a transformed").unwrap(),
                event_operators::transform(a.as_slice(), alpha, beta),
                "a transformed",
            ),
        ];
        for (result, expected, label) in results {
            assert_eq!(result.as_slice(), expected.as_slice(), "{label}");
            assert_eq!(result.label(), label);
            assert!(!result.is_open(), "{label}");
            assert_eq!(result.unit(), None, "{label}");
            assert_eq!(
                result.observation_time(),
                Some(ObservationTime::everything()),
                "{label}"
            );
        }
    });
}

#[test]
fn every_operator_result_is_observed_over_everything() {
    let a = from_spans([(0, 5), (10, 20)]).with_observation_time(window(-100, 100));
    let b = from_spans([(3, 12)]);
    let empty = TimeIntervalSequence::new("empty");

    let results = [
        and(&a, &b, "both").unwrap(),
        or(&a, &b, "either").unwrap(),
        not(&a, "neither").unwrap(),
        shift(&a, 4, "moved").unwrap(),
        transform(&a, 1, 3, "widened").unwrap(),
        and(&empty, &a, "both, one empty").unwrap(),
        or(&empty, &empty, "either, both empty").unwrap(),
        not(&empty, "not empty").unwrap(),
        shift(&empty, 3, "empty moved").unwrap(),
        transform(&empty, -2, 2, "empty widened").unwrap(),
        // Every span crosses itself out: the result is empty.
        transform(&a, 0, -20, "crossed out").unwrap(),
    ];
    for result in results {
        assert_eq!(
            result.observation_time(),
            Some(ObservationTime::everything()),
            "{}",
            result.label()
        );
        assert!(!result.is_open(), "{}", result.label());
    }
}

#[test]
fn and_with_no_common_instant_is_false_everywhere() {
    let a = from_spans([(0, 5)]);
    let b = from_spans([(10, 20)]);

    let both = and(&a, &b, "both").unwrap();

    assert!(both.is_empty());
    assert_eq!(both.observation_time(), Some(ObservationTime::everything()));
    // Nothing is unknown: its complement is the whole range, as `not` gives.
    assert_eq!(bounds(&both.complement()), [(i64::MIN, i64::MAX)]);
    assert_eq!(
        bounds(&both.complement()),
        bounds(&not(&both, "neither").unwrap())
    );
}

#[test]
fn operators_on_empty_timelines() {
    let empty = TimeIntervalSequence::new("empty");
    let some = from_spans([(0, 5)]);

    assert!(and(&empty, &some, "both").unwrap().is_empty());
    assert_eq!(bounds(&or(&empty, &some, "either").unwrap()), [(0, 5)]);
    assert_eq!(
        bounds(&not(&empty, "everything").unwrap()),
        [(i64::MIN, i64::MAX)]
    );
    assert!(shift(&empty, 3, "shifted").unwrap().is_empty());
    assert!(transform(&empty, -2, 2, "transformed").unwrap().is_empty());
}

#[test]
fn an_open_input_gives_open_interval_naming_its_label() {
    let mut open = TimeIntervalSequence::new("open");
    open.start_at(10).unwrap();
    let closed = from_spans([(0, 5)]);
    let refused = Err(OperatorError::OpenInterval {
        label: "open".to_owned(),
    });

    assert_eq!(and(&open, &closed, "r"), refused);
    assert_eq!(and(&closed, &open, "r"), refused);
    assert_eq!(or(&open, &closed, "r"), refused);
    assert_eq!(or(&closed, &open, "r"), refused);
    assert_eq!(not(&open, "r"), refused);
    assert_eq!(shift(&open, 1, "r"), refused);
    assert_eq!(transform(&open, 1, 2, "r"), refused);

    // Both open: the error names the first.
    let mut first = TimeIntervalSequence::new("first");
    first.start_at(10).unwrap();
    let mut second = TimeIntervalSequence::new("second");
    second.start_at(20).unwrap();
    let first_refused = Err(OperatorError::OpenInterval {
        label: "first".to_owned(),
    });
    assert_eq!(and(&first, &second, "r"), first_refused);
    assert_eq!(or(&first, &second, "r"), first_refused);
}

#[test]
fn the_open_interval_error_says_operators_do_not_support_it_yet() {
    let error = OperatorError::OpenInterval {
        label: "up".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "the timeline `up` has an open interval, which operators do not support yet"
    );
}
