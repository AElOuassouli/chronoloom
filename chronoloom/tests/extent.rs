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
fn everything_is_the_default_and_excludes_only_the_last_instant() {
    let everything = Extent::everything();
    assert_eq!(Extent::default(), everything);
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
fn a_new_timeline_is_observed_everywhere() {
    let up = timeline(&[(0, 5)]);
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
fn default_extents_never_grow_or_change_equality() {
    let mut readings = TimePointSequence::<u8>::new("r");
    readings.insert(TimePointEvent::new(i64::MAX, 1));
    readings.insert(TimePointEvent::new(i64::MIN, 2));
    assert_eq!(readings.observed(), &Extent::everything());
    assert_eq!(readings.len(), 2);

    let mut up = timeline(&[]);
    up.insert(TimeIntervalEvent::span(i64::MIN, i64::MAX).unwrap())
        .unwrap();
    assert_eq!(up.observed(), &Extent::everything());
}

#[test]
fn equality_includes_the_extent_but_covers_same_does_not() {
    let whole = timeline(&[(0, 5)]);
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
    let down = timeline(&[(0, 5)]).complement();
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
    let up = timeline(&[(0, 6)]);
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
    system.insert_stream(timeline(&[(0, 50)])).unwrap();
    system
        .insert_stream(TimePointSequence::from_events(
            "r",
            vec![
                TimePointEvent::new(5, 1.0_f64),
                TimePointEvent::new(30, 2.0),
            ],
        ))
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
