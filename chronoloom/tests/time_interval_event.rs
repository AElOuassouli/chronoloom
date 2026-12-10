#[path = "common/random.rs"]
mod common;

use chronoloom::primitives::interval::operators::{and, not, or, shift, transform};
use chronoloom::primitives::{IntervalError, TimeIntervalEvent};
use common::{for_each_seed, property_cases, spans_within, Random};
use std::collections::BTreeSet;

#[test]
fn new_exposes_bounds_and_value() {
    let interval = TimeIntervalEvent::new(3, 9, 'x').expect("3 < 9");

    assert_eq!(interval.start(), 3);
    assert_eq!(interval.end(), 9);
    assert_eq!(interval.bounds(), (3, 9));
    assert_eq!(*interval.value(), 'x');
}

#[test]
fn empty_intervals_are_rejected() {
    assert_eq!(
        TimeIntervalEvent::new(5, 5, ()),
        Err(IntervalError::EndNotAfterStart { start: 5, end: 5 })
    );
}

#[test]
fn inverted_intervals_are_rejected() {
    assert_eq!(
        TimeIntervalEvent::new(9, 0, ()),
        Err(IntervalError::EndNotAfterStart { start: 9, end: 0 })
    );
}

#[test]
fn negative_bounds_are_accepted() {
    let interval = TimeIntervalEvent::span(-10, -4).expect("-10 < -4");

    assert_eq!(interval.bounds(), (-10, -4));
    assert_eq!(interval.duration(), 6);
}

#[test]
fn span_builds_a_valueless_interval() {
    let interval = TimeIntervalEvent::span(120, 180).expect("120 < 180");

    assert_eq!(interval.bounds(), (120, 180));
    assert_eq!(interval.into_parts(), (120, 180, ()));
    assert!(TimeIntervalEvent::span(180, 120).is_err());
}

#[test]
fn duration_saturates_at_the_extremes() {
    let widest = TimeIntervalEvent::span(i64::MIN, i64::MAX).expect("MIN < MAX");

    assert_eq!(widest.duration(), i64::MAX);
}

#[test]
fn payload_may_be_a_collection() {
    let tags = BTreeSet::from([String::from("alpha"), String::from("beta")]);
    let interval = TimeIntervalEvent::new(0, 1, tags.clone()).expect("0 < 1");

    assert_eq!(interval.value(), &tags);
}

#[test]
fn into_parts_round_trips_the_constructor_arguments() {
    let interval = TimeIntervalEvent::new(0, 60, String::from("warm-up")).expect("0 < 60");

    assert_eq!(interval.into_parts(), (0, 60, String::from("warm-up")));
}

#[test]
fn map_transforms_the_value_and_preserves_the_bounds() {
    let interval = TimeIntervalEvent::new(0, 60, 3_i32).expect("0 < 60");
    let mapped = interval.map(|v| v.to_string());

    assert_eq!(mapped.bounds(), (0, 60));
    assert_eq!(mapped.value(), "3");
}

#[test]
fn intervals_compare_on_every_field() {
    let interval = TimeIntervalEvent::new(0, 5, 'a').expect("0 < 5");

    assert_eq!(interval, TimeIntervalEvent::new(0, 5, 'a').expect("0 < 5"));
    assert_ne!(interval, TimeIntervalEvent::new(0, 6, 'a').expect("0 < 6"));
    assert_ne!(interval, TimeIntervalEvent::new(0, 5, 'b').expect("0 < 5"));
}

#[test]
fn error_displays_both_bounds() {
    let error = TimeIntervalEvent::span(9, 0).unwrap_err();

    assert_eq!(
        error.to_string(),
        "interval end (0) must be strictly after its start (9)"
    );
}

#[test]
fn overflow_error_displays_the_bound_and_the_shift() {
    let error = IntervalError::BoundOverflow {
        bound: i64::MAX,
        shift: 1,
    };

    assert_eq!(
        error.to_string(),
        format!(
            "shifting bound ({}) by (1) leaves the timestamp range",
            i64::MAX
        )
    );
}

/// Shorthand for the valueless spans both operations return.
fn span(start: i64, end: i64) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).expect("test bounds are ordered")
}

#[test]
fn overlapping_intervals_intersect_on_the_shared_span() {
    let a = span(0, 5);
    let b = span(3, 9);

    assert_eq!(a.intersection(&b), Some(span(3, 5)));
    assert_eq!(b.intersection(&a), Some(span(3, 5)));
}

#[test]
fn a_contained_interval_intersects_to_itself() {
    let outer = span(0, 10);
    let inner = span(3, 5);

    assert_eq!(outer.intersection(&inner), Some(span(3, 5)));
    assert_eq!(inner.intersection(&outer), Some(span(3, 5)));
}

#[test]
fn an_interval_intersects_itself() {
    let a = span(0, 5);

    assert_eq!(a.intersection(&a), Some(span(0, 5)));
}

#[test]
fn touching_intervals_do_not_intersect() {
    let a = span(0, 5);
    let b = span(5, 9);

    assert_eq!(a.intersection(&b), None);
    assert_eq!(b.intersection(&a), None);
}

#[test]
fn disjoint_intervals_do_not_intersect() {
    let a = span(0, 2);
    let b = span(5, 9);

    assert_eq!(a.intersection(&b), None);
    assert_eq!(b.intersection(&a), None);
}

#[test]
fn intersection_handles_negative_bounds() {
    let a = span(-10, -2);
    let b = span(-5, 5);

    assert_eq!(a.intersection(&b), Some(span(-5, -2)));
}

#[test]
fn overlapping_intervals_merge_into_one_span() {
    assert_eq!(span(0, 5).merged(&span(3, 9)), Some(span(0, 9)));
    assert_eq!(span(3, 9).merged(&span(0, 5)), Some(span(0, 9)));
}

#[test]
fn touching_intervals_merge_into_one_span() {
    assert_eq!(span(0, 5).merged(&span(5, 9)), Some(span(0, 9)));
    assert_eq!(span(5, 9).merged(&span(0, 5)), Some(span(0, 9)));
}

#[test]
fn a_contained_interval_merges_into_the_outer_one() {
    assert_eq!(span(0, 10).merged(&span(3, 5)), Some(span(0, 10)));
    assert_eq!(span(3, 5).merged(&span(0, 10)), Some(span(0, 10)));
}

#[test]
fn an_interval_merges_with_itself_into_itself() {
    assert_eq!(span(0, 5).merged(&span(0, 5)), Some(span(0, 5)));
}

#[test]
fn intervals_separated_by_a_gap_do_not_merge() {
    assert_eq!(span(0, 2).merged(&span(5, 9)), None);
    assert_eq!(span(5, 9).merged(&span(0, 2)), None);
}

#[test]
fn merged_handles_negative_bounds() {
    assert_eq!(span(-10, -2).merged(&span(-5, 5)), Some(span(-10, 5)));
}

#[test]
fn merged_agrees_with_union() {
    // `union` is written on top of `merged`; this pins that they stay
    // consistent rather than drifting into two rules.
    for (a, b) in [
        (span(0, 5), span(3, 9)),
        (span(0, 5), span(5, 9)),
        (span(0, 2), span(5, 9)),
        (span(0, 10), span(3, 5)),
    ] {
        match a.merged(&b) {
            Some(merged) => assert_eq!(a.union(&b), vec![merged]),
            None => assert_eq!(a.union(&b).len(), 2),
        }
    }
}

#[test]
fn overlapping_intervals_unite_into_one_span() {
    let a = span(0, 5);
    let b = span(3, 9);

    assert_eq!(a.union(&b), vec![span(0, 9)]);
    assert_eq!(b.union(&a), vec![span(0, 9)]);
}

#[test]
fn touching_intervals_unite_into_one_span() {
    let a = span(0, 5);
    let b = span(5, 9);

    assert_eq!(a.union(&b), vec![span(0, 9)]);
    assert_eq!(b.union(&a), vec![span(0, 9)]);
}

#[test]
fn a_contained_interval_unites_into_the_outer_span() {
    let outer = span(0, 10);
    let inner = span(3, 5);

    assert_eq!(outer.union(&inner), vec![span(0, 10)]);
    assert_eq!(inner.union(&outer), vec![span(0, 10)]);
}

#[test]
fn an_interval_unites_with_itself_into_itself() {
    let a = span(0, 5);

    assert_eq!(a.union(&a), vec![span(0, 5)]);
}

#[test]
fn disjoint_intervals_stay_apart_ordered_by_start() {
    let early = span(0, 2);
    let late = span(5, 9);
    let apart = vec![span(0, 2), span(5, 9)];

    assert_eq!(early.union(&late), apart);
    assert_eq!(late.union(&early), apart);
}

#[test]
fn union_yields_one_span_or_two_and_never_more() {
    let a = span(0, 5);

    assert_eq!(a.union(&span(3, 9)).len(), 1);
    assert_eq!(a.union(&span(5, 9)).len(), 1);
    assert_eq!(a.union(&span(20, 30)).len(), 2);
}

#[test]
fn union_handles_negative_bounds() {
    let a = span(-10, -5);
    let b = span(-5, 0);

    assert_eq!(a.union(&b), vec![span(-10, 0)]);
}

#[test]
fn operations_combine_intervals_carrying_different_value_types() {
    let measured = TimeIntervalEvent::new(0, 5, 21.5_f64).expect("0 < 5");
    let labelled = TimeIntervalEvent::new(3, 9, String::from("warm-up")).expect("3 < 9");

    assert_eq!(measured.intersection(&labelled), Some(span(3, 5)));
    assert_eq!(measured.union(&labelled), vec![span(0, 9)]);

    assert_eq!(measured.value(), &21.5);
    assert_eq!(labelled.value(), "warm-up");
}

#[test]
fn error_is_a_standard_error() {
    let error: Box<dyn std::error::Error> = Box::new(TimeIntervalEvent::span(5, 5).unwrap_err());

    assert!(error.to_string().contains("strictly after"));
}

#[test]
fn a_span_ending_at_the_end_of_time_is_an_ordinary_closed_span() {
    let made = TimeIntervalEvent::new(3, i64::MAX, 'x').expect("3 < MAX");

    assert_eq!(made.end(), i64::MAX);
    assert_eq!(made.bounds(), (3, i64::MAX));
    assert_eq!(made.into_parts(), (3, i64::MAX, 'x'));
}

#[test]
fn the_duration_of_a_span_to_the_end_of_time_saturates() {
    assert_eq!(span(i64::MAX - 10, i64::MAX).duration(), 10);
    assert_eq!(span(-1, i64::MAX).duration(), i64::MAX);
}

#[test]
fn a_span_to_the_end_of_time_intersects_and_merges_as_any_other() {
    let to_the_end = span(10, i64::MAX);

    assert_eq!(to_the_end.intersection(&span(0, 20)), Some(span(10, 20)));
    assert_eq!(span(0, 10).merged(&to_the_end), Some(span(0, i64::MAX)));
}

#[test]
fn after_open_span_error_displays_both_starts() {
    let error = IntervalError::AfterOpenSpan {
        open: 10,
        start: 20,
    };

    assert_eq!(
        error.to_string(),
        "the span starting at (20) cannot follow the open span opened at (10)"
    );
}

// The operators on lists of intervals.

/// The window the operator properties draw their intervals from.
const WINDOW_START: i64 = -64;
const WINDOW_END: i64 = 64;

/// How far the properties shift, so every instant the oracle checks stays
/// well inside the range of a timestamp.
const LARGEST_SHIFT: i64 = 8;

/// The instants the oracle checks: the window, and every instant a shift or a
/// transform can move a span to.
fn checked_instants() -> std::ops::Range<i64> {
    (WINDOW_START - 2 * LARGEST_SHIFT)..(WINDOW_END + 2 * LARGEST_SHIFT)
}

/// Random intervals inside the window, in any order, overlapping and touching.
fn window_intervals(random: &mut Random) -> Vec<TimeIntervalEvent<()>> {
    spans_within(random, 8, WINDOW_START, WINDOW_END)
}

/// A shift for the properties, in `[-LARGEST_SHIFT, LARGEST_SHIFT]`.
fn random_shift(random: &mut Random) -> i64 {
    random.between(-LARGEST_SHIFT, LARGEST_SHIFT + 1)
}

/// The oracle's truth function of a list of intervals: whether one covers
/// `instant`.
fn covers<T>(intervals: &[TimeIntervalEvent<T>], instant: i64) -> bool {
    intervals
        .iter()
        .any(|interval| interval.start() <= instant && instant < interval.end())
}

/// The maximal runs of instants inside the checked instants that `holds`,
/// found instant by instant: the normalized form of what it describes.
fn runs(holds: impl Fn(i64) -> bool) -> Vec<TimeIntervalEvent<()>> {
    let mut found = Vec::new();
    let mut run_start = None;
    for instant in checked_instants() {
        match (holds(instant), run_start) {
            (true, None) => run_start = Some(instant),
            (false, Some(start)) => {
                found.push(span(start, instant));
                run_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = run_start {
        found.push(span(start, checked_instants().end));
    }
    found
}

/// Sorted, disjoint, and no two spans touching.
fn assert_normalized(spans: &[TimeIntervalEvent<()>]) {
    for pair in spans.windows(2) {
        assert!(
            pair[0].end() < pair[1].start(),
            "{:?} and {:?} are out of order, overlap or touch",
            pair[0],
            pair[1],
        );
    }
}

/// Every checked instant is in `result` exactly when `holds` says so.
fn assert_instants(result: &[TimeIntervalEvent<()>], holds: impl Fn(i64) -> bool) {
    assert_normalized(result);
    for instant in checked_instants() {
        assert_eq!(
            covers(result, instant),
            holds(instant),
            "at instant {instant}"
        );
    }
}

#[test]
fn and_holds_exactly_where_both_do() {
    for_each_seed(property_cases(), |random, _| {
        let first = window_intervals(random);
        let second = window_intervals(random);
        assert_instants(&and(&first, &second), |t| {
            covers(&first, t) && covers(&second, t)
        });
    });
}

#[test]
fn or_holds_exactly_where_either_does() {
    for_each_seed(property_cases(), |random, _| {
        let first = window_intervals(random);
        let second = window_intervals(random);
        assert_instants(&or(&first, &second), |t| {
            covers(&first, t) || covers(&second, t)
        });
    });
}

#[test]
fn not_holds_exactly_where_the_input_does_not_up_to_both_ends_of_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let complement = not(&intervals);
        assert_instants(&complement, |t| !covers(&intervals, t));

        // Every input is inside the window, so the complement reaches both
        // ends of the range.
        assert_eq!(
            complement.first().map(TimeIntervalEvent::start),
            Some(i64::MIN)
        );
        assert_eq!(
            complement.last().map(TimeIntervalEvent::end),
            Some(i64::MAX)
        );
        assert!(covers(&complement, i64::MIN));
        assert!(covers(&complement, i64::MAX - 1));
    });
}

#[test]
fn shift_holds_exactly_where_the_input_did_before_the_shift() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let alpha = random_shift(random);
        assert_instants(&shift(&intervals, alpha), |t| covers(&intervals, t - alpha));
    });
}

#[test]
fn transform_moves_both_ends_of_every_maximal_run() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let alpha = random_shift(random);
        let beta = random_shift(random);
        // The transform reads its input as the instants it covers: each
        // maximal run `[s, e)` of them covers `[s + alpha, e + beta)`.
        let moved = runs(|t| covers(&intervals, t));
        assert_instants(&transform(&intervals, alpha, beta), |t| {
            moved
                .iter()
                .any(|run| run.start() + alpha <= t && t < run.end() + beta)
        });
    });
}

#[test]
fn transform_dilates_or_erodes_instant_by_instant() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let first = random_shift(random);
        let second = random_shift(random);
        for (alpha, beta) in [(first, second), (second, first)] {
            // With `alpha <= beta`, `t` holds where some instant of
            // `[t - beta, t - alpha]` did (a dilation); with `alpha > beta`,
            // where every instant of `[t - alpha, t - beta]` did (an erosion).
            assert_instants(&transform(&intervals, alpha, beta), |t| {
                if alpha <= beta {
                    (t - beta..=t - alpha).any(|u| covers(&intervals, u))
                } else {
                    (t - alpha..=t - beta).all(|u| covers(&intervals, u))
                }
            });
        }
    });
}

#[test]
fn and_and_or_commute() {
    for_each_seed(property_cases(), |random, _| {
        let first = window_intervals(random);
        let second = window_intervals(random);
        assert_eq!(and(&first, &second), and(&second, &first));
        assert_eq!(or(&first, &second), or(&second, &first));
    });
}

#[test]
fn not_twice_normalizes() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        assert_eq!(not(&not(&intervals)), runs(|t| covers(&intervals, t)));
    });
}

#[test]
fn shifting_back_normalizes() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let alpha = random_shift(random);
        assert_eq!(
            shift(&shift(&intervals, alpha), -alpha),
            runs(|t| covers(&intervals, t)),
        );
    });
}

#[test]
fn a_transform_by_the_same_offset_is_a_shift() {
    for_each_seed(property_cases(), |random, _| {
        let intervals = window_intervals(random);
        let alpha = random_shift(random);
        assert_eq!(
            transform(&intervals, alpha, alpha),
            shift(&intervals, alpha)
        );
    });
}

#[test]
fn operators_on_empty_inputs() {
    let empty: [TimeIntervalEvent<()>; 0] = [];

    assert_eq!(and(&empty, &empty), []);
    assert_eq!(and(&[span(0, 5)], &empty), []);
    assert_eq!(or(&empty, &empty), []);
    assert_eq!(or(&empty, &[span(0, 5)]), [span(0, 5)]);
    assert_eq!(not(&empty), [span(i64::MIN, i64::MAX)]);
    assert_eq!(shift(&empty, 3), []);
    assert_eq!(transform(&empty, 3, -3), []);
}

#[test]
fn touching_intervals_merge_under_or_and_do_not_intersect_under_and() {
    let first = [span(0, 5)];
    let second = [span(5, 9)];

    assert_eq!(or(&first, &second), [span(0, 9)]);
    assert_eq!(and(&first, &second), []);
}

#[test]
fn touching_intervals_in_one_input_come_out_merged() {
    let touching = [span(5, 9), span(0, 5)];

    assert_eq!(shift(&touching, 1), [span(1, 10)]);
    assert_eq!(not(&touching), [span(i64::MIN, 0), span(9, i64::MAX)]);
}

#[test]
fn transform_reads_its_input_normalized() {
    // Cut into two touching pieces or not, the input covers `[0, 10)`.
    assert_eq!(transform(&[span(0, 5), span(5, 10)], 2, 0), [span(2, 10)]);
}

#[test]
fn operators_drop_values_of_different_types() {
    let measured = [TimeIntervalEvent::new(0, 5, 21.5_f64).expect("0 < 5")];
    let labelled = [TimeIntervalEvent::new(3, 9, "warm-up").expect("3 < 9")];

    assert_eq!(and(&measured, &labelled), [span(3, 5)]);
    assert_eq!(or(&measured, &labelled), [span(0, 9)]);
}

#[test]
fn bounds_at_the_ends_of_the_range_stay_put() {
    assert_eq!(shift(&[span(i64::MIN, 0)], 5), [span(i64::MIN, 5)]);
    assert_eq!(shift(&[span(0, i64::MAX)], -5), [span(-5, i64::MAX)]);
    assert_eq!(
        transform(&[span(i64::MIN, i64::MAX)], 7, -7),
        [span(i64::MIN, i64::MAX)],
    );
}

#[test]
fn other_bounds_saturate_and_a_span_squeezed_to_nothing_is_dropped() {
    assert_eq!(shift(&[span(i64::MAX - 3, i64::MAX - 1)], 10), []);
    assert_eq!(shift(&[span(i64::MIN + 1, i64::MIN + 3)], -10), []);
    assert_eq!(
        shift(&[span(i64::MAX - 10, i64::MAX - 1)], 5),
        [span(i64::MAX - 5, i64::MAX)],
    );
}

#[test]
fn not_at_the_ends_of_the_range() {
    assert_eq!(not(&[span(i64::MIN, i64::MAX)]), []);
    assert_eq!(not(&[span(i64::MIN, 0)]), [span(0, i64::MAX)]);
    assert_eq!(not(&[span(0, i64::MAX)]), [span(i64::MIN, 0)]);
}

#[test]
fn a_transform_that_empties_every_interval() {
    assert_eq!(transform(&[span(0, 2), span(5, 6), span(9, 12)], 2, -2), []);
}

#[test]
fn a_transform_that_widens_intervals_merges_them() {
    assert_eq!(transform(&[span(0, 2), span(4, 6)], 0, 3), [span(0, 9)]);
}
