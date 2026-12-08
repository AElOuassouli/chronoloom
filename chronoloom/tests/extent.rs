//! Extents, and how sequences and systems keep their data inside one.

use chronoloom::{
    Extent, StreamSystem, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent,
    TimePointSequence,
};

fn span(start: i64, end: i64) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).unwrap()
}

fn bounds(timeline: &TimeIntervalSequence) -> Vec<(i64, i64)> {
    timeline.iter().map(TimeIntervalEvent::bounds).collect()
}

fn window(start: i64, end: i64) -> Extent {
    Extent::from_spans(vec![span(start, end)])
}

fn timeline(spans: &[(i64, i64)]) -> TimeIntervalSequence {
    TimeIntervalSequence::from_spans("a", spans.iter().map(|&(s, e)| span(s, e)).collect())
}

#[test]
fn nothing_is_the_default() {
    assert_eq!(Extent::default(), Extent::nothing());
}

#[test]
fn everything_excludes_only_the_last_instant() {
    let everything = Extent::everything();
    assert!(everything.contains(i64::MIN));
    assert!(everything.contains(0));
    assert!(everything.contains(i64::MAX - 1));
    assert!(!everything.contains(i64::MAX));
}

#[test]
fn nothing_observes_no_instant() {
    assert!(!Extent::nothing().contains(0));
    assert!(Extent::nothing().as_slice().is_empty());
}

#[test]
fn from_spans_takes_the_hull() {
    let extent = Extent::from_spans(vec![span(10, 20), span(0, 5), span(5, 12)]);
    assert_eq!(extent.as_slice(), [span(0, 20)]);
    assert!(extent.contains(0) && extent.contains(19) && !extent.contains(20));

    // Spans apart give one span holding both, the instants between included.
    let apart = Extent::from_spans(vec![span(30, 40), span(0, 5)]);
    assert_eq!(apart.as_slice(), [span(0, 40)]);
    assert!(apart.contains(20));
    assert_eq!(Extent::from_spans(Vec::new()), Extent::nothing());
}

#[test]
fn a_new_sequence_is_unobserved() {
    let up = TimeIntervalSequence::new("up");
    assert_eq!(up.observed(), &Extent::nothing());
    assert!(!up.is_observed(0));

    let readings = TimePointSequence::<u8>::new("r");
    assert_eq!(readings.observed(), &Extent::nothing());
    assert!(!readings.is_observed(0));

    assert_eq!(timeline(&[]).observed(), &Extent::nothing());
    assert_eq!(
        TimePointSequence::<u8>::from_events("r", Vec::new()).observed(),
        &Extent::nothing()
    );
}

#[test]
fn a_timeline_built_from_spans_is_observed_over_their_hull() {
    let up = timeline(&[(20, 30), (0, 5)]);
    assert_eq!(up.observed(), &window(0, 30));
    // Between the spans, known inactive; outside them, unknown.
    assert!(up.is_observed(10) && !up.contains(10));
    assert!(!up.is_observed(30) && !up.is_observed(-1));
    assert!(!up.is_observed(1_000_000));
}

#[test]
fn points_at_two_and_seven_are_observed_over_two_to_eight() {
    let built = TimePointSequence::from_events(
        "r",
        vec![TimePointEvent::new(7, 'b'), TimePointEvent::new(2, 'a')],
    );
    assert_eq!(built.observed(), &window(2, 8));

    let mut inserted = TimePointSequence::new("r");
    inserted.insert(TimePointEvent::new(2, 'a'));
    inserted.insert(TimePointEvent::new(7, 'b'));
    assert_eq!(inserted, built);
    assert!(inserted.is_observed(5) && inserted.get(5).is_empty());
    assert!(inserted.is_observed(7) && !inserted.is_observed(8));
    assert!(!inserted.is_observed(1));
}

#[test]
fn recording_outside_the_extent_grows_it_to_the_hull() {
    let mut up = TimeIntervalSequence::new("up");
    up.insert(span(0, 5)).unwrap();
    assert_eq!(up.observed(), &window(0, 5));
    assert!(!up.is_observed(10));

    up.insert(span(20, 30)).unwrap();
    assert_eq!(up.observed(), &window(0, 30));
    // The gap between the two reads inactive and observed.
    assert!(up.is_observed(10) && !up.contains(10));

    let mut readings = TimePointSequence::new("r");
    readings.insert(TimePointEvent::new(10, 1_u8));
    readings.insert(TimePointEvent::new(-10, 2));
    assert_eq!(readings.observed(), &window(-10, 11));
    assert!(readings.is_observed(0) && readings.get(0).is_empty());
}

#[test]
fn an_open_start_alone_is_active_at_its_instant_and_unknown_after() {
    let mut up = TimeIntervalSequence::new("up");
    up.start_at(10).unwrap();
    assert!(up.is_open());
    assert_eq!(up.observed(), &window(10, 11));
    assert_eq!(bounds(&up), [(10, 11)]);
    assert!(up.contains(10) && up.is_observed(10));
    assert!(!up.contains(11) && !up.is_observed(11));
    assert!(!up.is_observed(9));
    assert_eq!(up.active_duration(), 1);
}

#[test]
fn an_open_span_reaches_the_end_the_extent_grows_to() {
    let mut up = TimeIntervalSequence::new("up");
    up.start_at(10).unwrap();

    // A span recorded before the start grows the extent's start only.
    up.insert(span(0, 3)).unwrap();
    assert_eq!(up.observed(), &window(0, 11));
    assert_eq!(bounds(&up), [(0, 3), (10, 11)]);

    // A later instant observed, as a system observing its streams to a
    // later event does, extends the open span to the new end.
    let up = up.with_observed(window(0, 40));
    assert!(up.is_open());
    assert_eq!(bounds(&up), [(0, 3), (10, 40)]);
    assert_eq!(up.active_duration(), 33);
    assert!(!up.is_observed(40));

    // Observed always, the open span is stored to the end of time.
    let always = up.clone().with_observed(Extent::everything());
    assert!(always.is_open());
    assert_eq!(bounds(&always), [(0, 3), (10, i64::MAX)]);

    // An end closes it, and grows the extent to the closed span.
    let mut up = up;
    up.end_at(60).unwrap();
    assert!(!up.is_open());
    assert_eq!(bounds(&up), [(0, 3), (10, 60)]);
    assert_eq!(up.observed(), &window(0, 60));
}

#[test]
fn a_new_timeline_observed_always_is_observed_everywhere() {
    let up = timeline(&[(0, 5)]).with_observed(Extent::everything());
    assert_eq!(up.observed(), &Extent::everything());
    assert!(up.is_observed(1_000_000));
}

#[test]
fn with_observed_clips_a_timeline() {
    let up = timeline(&[(0, 10), (20, 30)]).with_observed(window(5, 25));
    assert_eq!(bounds(&up), [(5, 10), (20, 25)]);
    assert_eq!(up.active_duration(), 10);
    assert!(up.is_observed(7) && !up.is_observed(4));
}

#[test]
fn with_observed_drops_points_outside() {
    let readings = TimePointSequence::from_events(
        "r",
        vec![
            TimePointEvent::new(1, 'a'),
            TimePointEvent::new(7, 'b'),
            TimePointEvent::new(9, 'c'),
        ],
    )
    .with_observed(window(5, 9));
    let kept: Vec<i64> = readings.iter().map(TimePointEvent::timestamp).collect();
    assert_eq!(kept, [7]);
    assert!(readings.is_observed(8) && !readings.is_observed(9));
}

#[test]
fn inserting_a_span_outside_the_extent_grows_it() {
    let mut up = timeline(&[]).with_observed(window(0, 10));
    up.insert(span(8, 15)).unwrap();
    up.insert(span(30, 40)).unwrap();
    assert_eq!(up.observed().as_slice(), [span(0, 40)]);
    assert_eq!(bounds(&up), [(8, 15), (30, 40)]);
    // Between the old extent and the span, known inactive.
    assert!(up.is_observed(20) && !up.contains(20));

    up.insert(span(-10, -5)).unwrap();
    assert_eq!(up.observed(), &window(-10, 40));
}

#[test]
fn extending_a_timeline_grows_the_extent() {
    let mut up = timeline(&[]).with_observed(window(0, 10));
    up.extend([span(5, 12), span(20, 21)]);
    assert_eq!(up.observed().as_slice(), [span(0, 21)]);
}

#[test]
fn inserting_a_point_outside_the_extent_grows_it() {
    let mut readings = TimePointSequence::<u8>::new("r").with_observed(window(0, 10));
    readings.insert(TimePointEvent::new(10, 1));
    readings.insert(TimePointEvent::new(50, 2));
    readings.extend([TimePointEvent::new(3, 3), TimePointEvent::new(51, 4)]);
    assert_eq!(readings.observed().as_slice(), [span(0, 52)]);
    assert!(readings.is_observed(30));
}

#[test]
fn a_point_at_the_last_instant_is_kept_and_adds_nothing() {
    let mut readings = TimePointSequence::<u8>::new("r");
    readings.insert(TimePointEvent::new(i64::MAX, 1));
    assert_eq!(readings.observed(), &Extent::nothing());
    assert_eq!(readings.len(), 1);

    readings.insert(TimePointEvent::new(5, 2));
    assert_eq!(readings.observed(), &window(5, 6));
    assert_eq!(readings.len(), 2);

    let built = TimePointSequence::from_events(
        "r",
        vec![
            TimePointEvent::new(i64::MAX, 1_u8),
            TimePointEvent::new(5, 2),
        ],
    );
    assert_eq!(built.observed(), &window(5, 6));
    assert_eq!(built.len(), 2);

    // The last point below `i64::MAX` bounds the extent.
    let built = TimePointSequence::from_events(
        "r",
        vec![
            TimePointEvent::new(2, 1_u8),
            TimePointEvent::new(i64::MAX, 2),
            TimePointEvent::new(7, 3),
        ],
    );
    assert_eq!(built.observed(), &window(2, 8));
}

#[test]
fn extents_of_everything_never_grow_or_change_equality() {
    let mut readings = TimePointSequence::<u8>::new("r").with_observed(Extent::everything());
    readings.insert(TimePointEvent::new(i64::MAX, 1));
    readings.insert(TimePointEvent::new(i64::MIN, 2));
    assert_eq!(readings.observed(), &Extent::everything());
    assert_eq!(readings.len(), 2);

    let mut up = timeline(&[]).with_observed(Extent::everything());
    up.insert(TimeIntervalEvent::span(i64::MIN, i64::MAX).unwrap())
        .unwrap();
    assert_eq!(up.observed(), &Extent::everything());
}

#[test]
fn equality_includes_the_extent_but_covers_same_does_not() {
    let whole = timeline(&[(0, 5)]).with_observed(Extent::everything());
    let partial = timeline(&[(0, 5)]).with_observed(window(0, 10));
    assert_ne!(whole, partial);
    assert!(whole.covers_same(&partial));
}

#[test]
fn complement_flips_within_the_extent() {
    let up = timeline(&[(2, 4)]).with_observed(window(0, 6));
    let down = up.complement();
    assert_eq!(bounds(&down), [(0, 2), (4, 6)]);
    assert_eq!(down.observed(), up.observed());
    assert_eq!(down.to_string(), "¬a");
}

#[test]
fn complement_of_everything_stays_inside_the_range() {
    let down = timeline(&[(0, 5)])
        .with_observed(Extent::everything())
        .complement();
    assert_eq!(bounds(&down), [(i64::MIN, 0), (5, i64::MAX)]);
}

#[test]
fn complement_labels_group_where_needed() {
    let a = timeline(&[(0, 1)]).with_observed(window(-100, 100));
    let b = TimeIntervalSequence::new("b");
    assert_eq!(a.union(&b).complement().to_string(), "¬(a ∪ b)");
    assert_eq!(a.complement().union(&b).to_string(), "¬a ∪ b");
    assert_eq!(
        a.complement().transform(1, 2).unwrap().to_string(),
        "(¬a)[1, 2]"
    );
    assert_eq!(
        a.transform(1, 2).unwrap().complement().to_string(),
        "¬a[1, 2]"
    );
}

#[test]
fn set_operations_are_observed_where_both_operands_are() {
    let a = timeline(&[(0, 5), (12, 18)]).with_observed(window(0, 20));
    let b = TimeIntervalSequence::from_spans("b", vec![span(10, 15), span(22, 28)])
        .with_observed(window(10, 30));

    let either = a.union(&b);
    assert_eq!(either.observed(), &window(10, 20));
    // What either side knew outside the overlap is cut.
    assert_eq!(bounds(&either), [(10, 18)]);

    let both = a.intersection(&b);
    assert_eq!(both.observed(), &window(10, 20));
    assert_eq!(bounds(&both), [(12, 15)]);

    let only_a = a.difference(&b);
    assert_eq!(only_a.observed(), &window(10, 20));
    assert_eq!(bounds(&only_a), [(15, 18)]);

    let one = a.symmetric_difference(&b);
    assert_eq!(one.observed(), &window(10, 20));
    assert_eq!(bounds(&one), [(10, 12), (15, 18)]);
}

#[test]
fn set_operations_over_disjoint_extents_observe_nothing() {
    let a = timeline(&[(0, 5)]).with_observed(window(0, 10));
    let b = TimeIntervalSequence::from_spans("b", vec![span(20, 25)]).with_observed(window(20, 30));

    for result in [
        a.union(&b),
        a.intersection(&b),
        a.difference(&b),
        a.symmetric_difference(&b),
    ] {
        assert_eq!(result.observed(), &Extent::nothing(), "{result}");
        assert!(result.is_empty(), "{result}");
    }

    let blind = TimeIntervalSequence::new("b").with_observed(Extent::nothing());
    assert_eq!(a.union(&blind).observed(), &Extent::nothing());
}

#[test]
fn a_widening_transform_is_observed_where_its_whole_window_is() {
    let up = timeline(&[(0, 2), (8, 10)]).with_observed(window(0, 10));
    let widened = up.transform(-2, 3).unwrap();
    // At `t` it reads `[t - 3, t + 2]`, inside [0, 10) from 3 to 7.
    assert_eq!(widened.observed(), &window(3, 8));
    assert!(!widened.is_observed(2) && !widened.is_observed(8));
    assert_eq!(bounds(&widened), [(3, 5), (6, 8)]);
}

#[test]
fn a_narrowing_transform_is_observed_where_its_whole_window_is() {
    let up = timeline(&[(0, 6)]).with_observed(window(0, 10));
    let narrowed = up.transform(2, 0).unwrap();
    // At `t` it reads `[t - 2, t]`, inside [0, 10) from 2 to 9.
    assert_eq!(narrowed.observed(), &window(2, 10));
    assert!(!narrowed.is_observed(1));
    assert_eq!(bounds(&narrowed), [(2, 6)]);

    // A window wider than the extent leaves nothing observed.
    assert_eq!(up.transform(12, 0).unwrap().observed(), &Extent::nothing());
}

#[test]
fn a_transform_keeps_the_extent_of_everything() {
    let up = timeline(&[(0, 6)]).with_observed(Extent::everything());
    assert_eq!(
        up.transform(3, -2).unwrap().observed(),
        &Extent::everything()
    );
    assert_eq!(
        up.transform(-2, 3).unwrap().observed(),
        &Extent::everything()
    );
}

#[test]
fn a_system_observe_narrows_every_member() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(timeline(&[(0, 50)]).with_observed(Extent::everything()))
        .unwrap();
    system
        .insert_stream(
            TimePointSequence::from_events(
                "r",
                vec![
                    TimePointEvent::new(5, 1.0_f64),
                    TimePointEvent::new(30, 2.0),
                ],
            )
            .with_observed(Extent::everything()),
        )
        .unwrap();

    system.observe(&window(0, 20)).unwrap();

    let up = system.get("a").unwrap().as_time_interval().unwrap();
    assert_eq!(bounds(up), [(0, 20)]);
    let readings = system.points::<f64>("r").unwrap();
    assert_eq!(readings.len(), 1);
    assert_eq!(system.get("r").unwrap().observed(), &window(0, 20));

    // Narrowing only ever narrows.
    system.observe(&window(10, 100)).unwrap();
    assert_eq!(system.get("a").unwrap().observed(), &window(10, 20));
}
