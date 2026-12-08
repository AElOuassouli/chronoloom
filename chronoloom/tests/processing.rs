//! Conditions, formulas and processors: what each leaf and node means, checked
//! against literal expectations and, for the three leaves that read points,
//! against definitions stated one instant at a time over random inputs.

#[path = "common/between.rs"]
mod between;
#[path = "common/random.rs"]
mod common;
#[path = "common/observed_over.rs"]
mod observed_over;
#[path = "common/update.rs"]
mod update;

use chronoloom::{
    Condition, Event, Events, Formula, ObservationTime, Pattern, ProcessError, Processor, Recipe,
    StreamSystem, TimeIntervalSequence, TimePointEvent, TimePointSequence, Unit, Value,
};

use between::between_states;
use update::Evaluate;

use common::{
    bounds, for_each_seed, observation_time, property_cases, span, Random, DOMAIN_END, DOMAIN_START,
};
use observed_over::ObservedOver;

/// First and one past the last instant the per-instant oracles look at: the
/// domain, and a margin on each side where nothing ever happens.
const CHECK: std::ops::Range<i64> = (DOMAIN_START - 20)..(DOMAIN_END + 20);

fn window(start: i64, end: i64) -> ObservationTime {
    ObservationTime::new(start, end).unwrap()
}

fn words(label: &str, events: &[(i64, &str)]) -> TimePointSequence<String> {
    TimePointSequence::from_events(
        label,
        events
            .iter()
            .map(|&(timestamp, word)| TimePointEvent::new(timestamp, word.to_owned()))
            .collect(),
    )
}

fn numbers(label: &str, events: &[(i64, i64)]) -> TimePointSequence<i64> {
    TimePointSequence::from_events(
        label,
        events
            .iter()
            .map(|&(timestamp, number)| TimePointEvent::new(timestamp, number))
            .collect(),
    )
}

fn word(id: &str, value: &str) -> Pattern {
    Pattern::new(id, Condition::Equals(value.to_owned()))
}

fn motion_between() -> Formula {
    Formula::between(word("motion", "start"), word("motion", "end"))
}

fn system_with(motion: TimePointSequence<String>) -> StreamSystem {
    let mut system = StreamSystem::batch();
    system.insert_stream(motion).unwrap();
    system
}

fn motion_spans(events: &[(i64, &'static str)]) -> Vec<(i64, i64)> {
    let timeline = motion_between()
        .evaluate_over(&system_with(words("motion", events)))
        .unwrap();
    bounds(&timeline)
}

fn observed_bounds(observation_time: Option<ObservationTime>) -> Vec<(i64, i64)> {
    observation_time
        .map(|observed| (observed.start(), observed.end()))
        .into_iter()
        .collect()
}

fn timeline(label: &str, spans: &[(i64, i64)]) -> TimeIntervalSequence {
    TimeIntervalSequence::from_spans(label, spans.iter().map(|&(s, e)| span(s, e)).collect())
}

// Conditions

#[test]
fn comparisons_match_as_written() {
    assert!(Condition::Any.matches(&3));
    assert!(Condition::Equals(3).matches(&3) && !Condition::Equals(3).matches(&4));
    assert!(Condition::NotEquals(3).matches(&4) && !Condition::NotEquals(3).matches(&3));
    assert!(Condition::Less(3).matches(&2) && !Condition::Less(3).matches(&3));
    assert!(Condition::LessOrEqual(3).matches(&3) && !Condition::LessOrEqual(3).matches(&4));
    assert!(Condition::Greater(3).matches(&4) && !Condition::Greater(3).matches(&3));
    assert!(Condition::GreaterOrEqual(3).matches(&3) && !Condition::GreaterOrEqual(3).matches(&2));
    assert!(Condition::In(vec![1, 3]).matches(&3) && !Condition::In(vec![1, 3]).matches(&2));
    assert!(!Condition::<i64>::In(vec![]).matches(&2));
}

#[test]
fn within_is_half_open() {
    let range = Condition::Within { low: 5, high: 10 };
    assert!(!range.matches(&4) && range.matches(&5) && range.matches(&9) && !range.matches(&10));
}

#[test]
fn a_value_that_does_not_compare_matches_no_ordering() {
    let nan = f64::NAN;
    for condition in [
        Condition::Less(1.0),
        Condition::LessOrEqual(1.0),
        Condition::Greater(1.0),
        Condition::GreaterOrEqual(1.0),
        Condition::Within {
            low: 0.0,
            high: 2.0,
        },
        Condition::Equals(1.0),
        Condition::In(vec![1.0]),
    ] {
        assert!(!condition.matches(&nan), "{condition}");
    }
    assert!(Condition::NotEquals(1.0).matches(&nan));
    assert!(Condition::Any.matches(&nan));
}

#[test]
fn conditions_combine() {
    let moderate = Condition::And(vec![Condition::Greater(2), Condition::Less(6)]);
    assert!(moderate.matches(&3) && !moderate.matches(&6) && !moderate.matches(&2));

    let extreme = Condition::Or(vec![Condition::Less(2), Condition::Greater(6)]);
    assert!(extreme.matches(&1) && extreme.matches(&7) && !extreme.matches(&4));

    let unusual = Condition::Not(Box::new(Condition::Equals(4)));
    assert!(unusual.matches(&3) && !unusual.matches(&4));

    assert!(Condition::<i64>::And(vec![]).matches(&0));
    assert!(!Condition::<i64>::Or(vec![]).matches(&0));
}

#[test]
fn conditions_and_formulas_are_written_in_the_documented_notation() {
    assert_eq!(
        Condition::Equals("start".to_owned()).to_string(),
        "value = \"start\""
    );
    assert_eq!(
        Condition::Within { low: 5, high: 10 }.to_string(),
        "5 <= value < 10"
    );
    assert_eq!(Condition::In(vec![1, 2]).to_string(), "value in {1, 2}");
    assert_eq!(
        Condition::Not(Box::new(Condition::Or(vec![
            Condition::Less(1),
            Condition::Greater(2)
        ])))
        .to_string(),
        "¬(value < 1 ∨ value > 2)"
    );
    assert_eq!(Condition::<i64>::And(vec![]).to_string(), "⊤");

    let motion = motion_between();
    assert_eq!(
        motion.to_string(),
        "between(motion = \"start\", motion = \"end\")"
    );

    let crowded = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)));
    let door = Formula::occurs(word("door", "open"));
    assert_eq!(crowded.to_string(), "while(count > 5)");
    assert_eq!(door.to_string(), "occurs(door = \"open\")");

    let mixed = crowded.clone().and(door.clone()).or(Formula::state("up"));
    assert_eq!(
        mixed.to_string(),
        "(while(count > 5) ∧ occurs(door = \"open\")) ∨ up"
    );
    assert_eq!(
        (!crowded.clone().or(door.clone())).to_string(),
        "¬(while(count > 5) ∨ occurs(door = \"open\"))"
    );
    assert_eq!(
        (!crowded.clone()).shift(1, 2).to_string(),
        "(¬while(count > 5))[1, 2]"
    );
    assert_eq!(
        door.shift(0, 2).to_string(),
        "occurs(door = \"open\")[0, 2]"
    );
    assert_eq!(Formula::And(vec![]).to_string(), "⊤");
    assert_eq!(Formula::Or(vec![]).to_string(), "⊥");
}

#[test]
fn patterns_compare_by_stream_value_type_and_condition() {
    let pattern = Pattern::new("count", Condition::Greater(5_i64));
    assert_eq!(pattern, pattern.clone());
    assert_ne!(pattern, Pattern::new("count", Condition::Greater(6_i64)));
    assert_ne!(pattern, Pattern::new("other", Condition::Greater(5_i64)));
    assert_ne!(pattern, Pattern::new("count", Condition::Greater(5.0_f64)));
    assert_eq!(pattern.stream().as_str(), "count");
    assert_eq!(pattern.value_type_name(), "i64");
    assert_eq!(
        format!("{pattern:?}"),
        "Pattern { stream: \"count\", condition: Greater(5) }"
    );
}

#[test]
fn chained_and_and_or_stay_flat() {
    let (a, b, c) = (
        Formula::state("a"),
        Formula::state("b"),
        Formula::state("c"),
    );
    assert_eq!(
        a.clone().and(b.clone()).and(c.clone()),
        Formula::And(vec![a.clone(), b.clone(), c.clone()])
    );
    assert_eq!(
        a.clone().or(b.clone()).or(c.clone()),
        Formula::Or(vec![a, b, c])
    );
}

// Between

#[test]
fn between_spans_from_a_start_to_the_next_end() {
    let events = [(10, "start"), (25, "end"), (40, "start"), (50, "end")];
    let system = system_with(words("motion", &events));
    let active = motion_between().evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(10, 25), (40, 50)]);
    // Observed from the first point to the last, as the points are.
    assert_eq!(active.observation_time(), Some(window(10, 51)));
    assert_eq!(
        active.label(),
        "between(motion = \"start\", motion = \"end\")"
    );
}

#[test]
fn between_ignores_what_does_not_apply() {
    // A start while open does nothing.
    assert_eq!(
        motion_spans(&[(3, "start"), (5, "start"), (9, "end")]),
        [(3, 9)]
    );
    // An end while inactive does nothing: the formula is total.
    assert_eq!(
        motion_spans(&[(2, "end"), (4, "start"), (8, "end"), (9, "end")]),
        [(4, 8)]
    );
    // Points matching neither pattern say nothing.
    assert_eq!(
        motion_spans(&[(1, "noise"), (3, "start"), (5, "noise"), (9, "end")]),
        [(3, 9)]
    );
}

#[test]
fn between_ties_follow_the_order_of_recording() {
    // An end at the instant the span opened lasts one tick.
    assert_eq!(motion_spans(&[(7, "start"), (7, "end")]), [(7, 8)]);
    // End then start at one instant: the span carries on.
    assert_eq!(
        motion_spans(&[(3, "start"), (7, "end"), (7, "start"), (9, "end")]),
        [(3, 9)]
    );
    // Start recorded after the end: the end is an orphan.
    assert_eq!(
        motion_spans(&[(7, "end"), (7, "start"), (9, "end")]),
        [(7, 9)]
    );
}

#[test]
fn one_point_matching_both_patterns_opens_while_inactive_and_closes_while_active() {
    let both = Formula::between(
        Pattern::new("signal", Condition::<i64>::Any),
        Pattern::new("signal", Condition::<i64>::Any),
    );
    let mut system = StreamSystem::batch();
    system
        .insert_stream(numbers("signal", &[(1, 0), (4, 0), (6, 0)]))
        .unwrap();

    // Opens at 1, closes at 4, opens at 6, and stays open, known at 6 only,
    // the last instant observed.
    let active = both.evaluate_over(&system).unwrap();
    assert_eq!(bounds(&active), [(1, 4), (6, 7)]);
    assert_eq!(active.open_start(), Some(6));
}

#[test]
fn an_open_span_stops_at_the_end_of_its_run_of_the_observation_time() {
    let open = [(4, "start")];

    // Grown from the one point: known at the start only.
    let grown = system_with(words("motion", &open));
    let active = motion_between().evaluate_over(&grown).unwrap();
    assert_eq!(bounds(&active), [(4, 5)]);
    assert_eq!(observed_bounds(active.observation_time()), [(4, 5)]);

    let bounded = system_with(words("motion", &open).with_observation_time(window(0, 30)));
    let active = motion_between().evaluate_over(&bounded).unwrap();
    assert_eq!(bounds(&active), [(4, 30)]);
    assert_eq!(observed_bounds(active.observation_time()), [(0, 30)]);
    assert!(!active.contains(30) && !active.is_observed(30));
}

#[test]
fn a_start_with_no_end_is_an_open_span() {
    // Grown from the one point, open and known at its start only, as a start
    // on a new timeline is.
    let system = system_with(words("motion", &[(4, "start")]));
    let active = motion_between().evaluate_over(&system).unwrap();
    assert_eq!(bounds(&active), [(4, 5)]);
    assert_eq!(active.open_start(), Some(4));
    let mut started = TimeIntervalSequence::new("motion");
    started.start_at(4).unwrap();
    assert!(active.covers_same(&started));
    assert_eq!(active.observation_time(), started.observation_time());

    // Over a bounded observation time, known up to its end and unknown after.
    let bounded = system_with(
        words("motion", &[(1, "start"), (2, "end"), (4, "start")])
            .with_observation_time(window(0, 30)),
    );
    let mut active = motion_between().evaluate_over(&bounded).unwrap();
    assert_eq!(bounds(&active), [(1, 2), (4, 30)]);
    assert_eq!(active.open_start(), Some(4));
    assert!(!active.is_observed(30));

    // Closing it is what an end at that instant would have given.
    active.end_at(40).unwrap();
    let ended = system_with(
        words(
            "motion",
            &[(1, "start"), (2, "end"), (4, "start"), (40, "end")],
        )
        .with_observation_time(window(0, 41)),
    );
    let expected = motion_between().evaluate_over(&ended).unwrap();
    assert!(active.covers_same(&expected));
    assert_eq!(observed_bounds(active.observation_time()), [(0, 40)]);
}

#[test]
fn a_span_left_open_is_known_to_the_end_of_the_observation_time_as_a_start_is() {
    let seen = window(0, 60);
    let earlier = system_with(words("motion", &[(10, "start")]).with_observation_time(seen));
    let active = motion_between().evaluate_over(&earlier).unwrap();
    assert_eq!(bounds(&active), [(10, 60)]);
    assert_eq!(active.open_start(), Some(10));
    assert_eq!(active.observation_time(), Some(seen));

    // As a start on a timeline over the same observation time.
    let mut started = TimeIntervalSequence::new("motion").with_observation_time(seen);
    started.start_at(10).unwrap();
    assert!(active.covers_same(&started));
    assert_eq!(active.observation_time(), started.observation_time());
    assert_eq!(active.open_start(), started.open_start());

    // A later start finds the span still open, so it is read as the timeline
    // would refuse it: the span stays open since 10.
    let restarted =
        system_with(words("motion", &[(10, "start"), (35, "start")]).with_observation_time(seen));
    let active = motion_between().evaluate_over(&restarted).unwrap();
    assert_eq!(bounds(&active), [(10, 60)]);
    assert_eq!(active.open_start(), Some(10));

    // Closed, then opened again: the last span is open.
    let last = system_with(
        words("motion", &[(10, "start"), (35, "end"), (40, "start")]).with_observation_time(seen),
    );
    let active = motion_between().evaluate_over(&last).unwrap();
    assert_eq!(bounds(&active), [(10, 35), (40, 60)]);
    assert_eq!(active.open_start(), Some(40));

    // An end at the instant of the start lasts one tick, closed.
    let tick = system_with(
        words("motion", &[(7, "start"), (7, "end")]).with_observation_time(window(0, 8)),
    );
    let active = motion_between().evaluate_over(&tick).unwrap();
    assert_eq!(bounds(&active), [(7, 8)]);
    assert!(!active.is_open());
}

#[test]
fn formulas_over_open_timelines_are_open_where_they_are_ongoing() {
    let observed = window(0, 100);
    let open_at = |label: &str, at: i64| {
        let mut timeline = TimeIntervalSequence::new(label).with_observation_time(observed);
        timeline.start_at(at).unwrap();
        timeline
    };
    let mut system = StreamSystem::batch();
    system.insert_stream(open_at("a", 10)).unwrap();
    system.insert_stream(open_at("b", 30)).unwrap();
    system
        .insert_stream(
            TimeIntervalSequence::from_spans("closed", vec![span(0, 100)])
                .with_observation_time(observed),
        )
        .unwrap();
    let open_start = |formula: Formula| formula.evaluate_over(&system).unwrap().open_start();

    assert_eq!(open_start(Formula::state("a")), Some(10));
    assert_eq!(
        open_start(Formula::state("a").and(Formula::state("b"))),
        Some(30)
    );
    assert_eq!(
        open_start(Formula::state("a").or(Formula::state("b"))),
        Some(10)
    );
    assert_eq!(
        open_start(Formula::state("a").or(Formula::state("closed"))),
        Some(0)
    );
    // Ended by what is not ongoing: a closed input unknown after its observation time,
    // a complement, a shift.
    assert_eq!(
        open_start(Formula::state("a").and(Formula::state("closed"))),
        None
    );
    assert_eq!(open_start(!Formula::state("a")), None);
    assert_eq!(
        open_start(Formula::state("a").and(!Formula::state("b"))),
        None
    );
    assert_eq!(open_start(Formula::state("a").shift(0, 0)), None);
    assert_eq!(open_start(Formula::state("a").shift(-2, 3)), None);
}

#[test]
fn an_or_with_a_span_apart_from_the_open_one_is_closed() {
    // `b` records `[50, 60)` after the instant `a` was opened, apart from it:
    // an end of the `Or` at 30 would cut it off, so the `Or` is closed
    // although `a` is still ongoing.
    let mut a = TimeIntervalSequence::new("a").with_observation_time(window(0, 100));
    a.start_at(20).unwrap();
    let b = TimeIntervalSequence::from_spans("b", vec![span(50, 60)])
        .with_observation_time(window(0, 100));
    let mut system = StreamSystem::batch();
    system.insert_stream(a).unwrap();
    system.insert_stream(b).unwrap();

    let either = Formula::state("a")
        .or(Formula::state("b"))
        .evaluate_over(&system)
        .unwrap();
    assert!(!either.is_open());
    assert_eq!(bounds(&either), [(20, 100)]);
}

#[test]
fn openness_depends_on_how_the_formula_is_written() {
    // `a` open since 93 with closed spans apart from it, `b` open since 10.
    let mut a = TimeIntervalSequence::from_spans("a", vec![span(62, 63), span(72, 82)])
        .with_observation_time(window(0, 100));
    a.start_at(93).unwrap();
    let mut b = TimeIntervalSequence::new("b").with_observation_time(window(0, 100));
    b.start_at(10).unwrap();
    let mut system = StreamSystem::batch();
    system.insert_stream(a).unwrap();
    system.insert_stream(b).unwrap();
    let evaluate = |formula: Formula| formula.evaluate_over(&system).unwrap();

    let flat = evaluate(Formula::state("a").or(Formula::state("b")));
    let nested = evaluate(
        Formula::state("a").or(Formula::Or(vec![Formula::state("a"), Formula::state("b")])),
    );
    let grouped = evaluate(Formula::Or(vec![
        Formula::Or(vec![Formula::state("a"), Formula::state("a")]),
        Formula::state("b"),
    ]));

    // The same spans and observation time, three times.
    for result in [&nested, &grouped] {
        assert!(result.covers_same(&flat));
        assert_eq!(result.observation_time(), flat.observation_time());
    }
    // But `a ∨ b` is closed by the spans of `a` apart from its open block,
    // while the outer `Or` of `a ∨ (a ∨ b)` is open since `a` is.
    assert_eq!(flat.open_start(), None);
    assert_eq!(grouped.open_start(), None);
    assert_eq!(nested.open_start(), Some(10));
    assert_ne!(nested, flat);

    // The normal form keeps spans and observation time, not openness.
    let normal = evaluate(
        Formula::state("a")
            .or(Formula::Or(vec![Formula::state("a"), Formula::state("b")]))
            .conjunctive_normal_form(),
    );
    assert!(normal.covers_same(&nested));
    assert_eq!(normal.observation_time(), nested.observation_time());
}

#[test]
fn between_two_members_is_observed_where_the_system_is() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(words("door", &[(5, "open"), (10, "open"), (60, "open")]))
        .unwrap();
    system
        .insert_stream(words("light", &[(5, "off"), (30, "off"), (70, "off")]))
        .unwrap();
    system.set_observation_time(window(0, 100)).unwrap();
    system.observe(&window(0, 50)).unwrap();
    // A point at the end of time, which no observation time covers, is kept
    // when recorded, and outside the observation time all the same.
    system
        .record_stream_event(
            "door",
            Event::Point(TimePointEvent::new(i64::MAX, Value::from("open"))),
        )
        .unwrap();
    let door = system.points::<String>("door").unwrap();
    assert_eq!(door.last().map(|event| event.timestamp()), Some(i64::MAX));
    assert_eq!(observed_bounds(system.observation_time()), [(0, 50)]);
    let formula = Formula::between(word("door", "open"), word("light", "off"));
    let active = formula.evaluate_over(&system).unwrap();

    // At 5 the start comes before the end, so the span lasts one tick; then
    // 10 opens another until 30. The points past 50, the one at the end of
    // time included, are outside the observation time.
    assert_eq!(bounds(&active), [(5, 6), (10, 30)]);
    assert_eq!(observed_bounds(active.observation_time()), [(0, 50)]);
}

// While

#[test]
fn while_holds_the_last_sample() {
    let counts = [1, 7, 9, 3, 2, 6, 8, 4, 1];
    let events: Vec<(i64, i64)> = counts
        .iter()
        .enumerate()
        .map(|(index, count)| (index as i64 * 10, *count))
        .collect();
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("count", &events).with_observation_time(ObservationTime::everything()),
        )
        .unwrap();
    let crowded = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)));
    let active = crowded.evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(10, 30), (50, 70)]);
    assert_eq!(active.label(), "while(count > 5)");
    // Unknown before the first sample, known from it on.
    assert!(!active.is_observed(-1) && active.is_observed(0));
    assert_eq!(observed_bounds(active.observation_time()), [(0, i64::MAX)]);
}

#[test]
fn while_holds_the_last_sample_to_the_end_of_the_observation_time() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(numbers("count", &[(10, 2), (20, 9)]).with_observation_time(window(0, 100)))
        .unwrap();
    let active = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)))
        .evaluate_over(&system)
        .unwrap();

    assert_eq!(bounds(&active), [(20, 100)]);
    assert_eq!(observed_bounds(active.observation_time()), [(10, 100)]);
}

#[test]
fn while_takes_the_last_recorded_of_the_samples_sharing_an_instant() {
    let crowded = Formula::while_matching(Pattern::new("count", Condition::Greater(5_i64)));
    let spans_of = |events: &[(i64, i64)]| {
        let mut system = StreamSystem::batch();
        system
            .insert_stream(numbers("count", events).with_observation_time(window(0, 40)))
            .unwrap();
        bounds(&crowded.evaluate_over(&system).unwrap())
    };

    assert_eq!(spans_of(&[(10, 9), (10, 2)]), []);
    assert_eq!(spans_of(&[(10, 2), (10, 9)]), [(10, 40)]);
}

#[test]
fn while_within_reads_a_range() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("level", &[(0, 4), (10, 5), (20, 9), (30, 10)])
                .with_observation_time(window(0, 50)),
        )
        .unwrap();
    let active = Formula::while_matching(Pattern::new(
        "level",
        Condition::Within {
            low: 5_i64,
            high: 10,
        },
    ))
    .evaluate_over(&system)
    .unwrap();

    assert_eq!(bounds(&active), [(10, 30)]);
}

// Occurs

#[test]
fn occurs_is_active_on_the_instant_of_each_matching_point() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            words(
                "door",
                &[(5, "open"), (9, "open"), (9, "open"), (12, "close")],
            )
            .with_observation_time(window(0, 20)),
        )
        .unwrap();
    let opened = Formula::occurs(word("door", "open"));
    let active = opened.evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(5, 6), (9, 10)]);
    assert_eq!(observed_bounds(active.observation_time()), [(0, 20)]);
    assert!(active.is_observed(7) && !active.contains(7));

    // Holding an event for three ticks is a shift of the upper bound.
    let held = opened.shift(0, 2).evaluate_over(&system).unwrap();
    assert_eq!(bounds(&held), [(5, 8), (9, 12)]);
}

// Combinations

fn two_states() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(timeline("a", &[(0, 10), (20, 30)]).with_observation_time(window(0, 40)))
        .unwrap();
    system
        .insert_stream(timeline("b", &[(5, 25)]).with_observation_time(window(0, 50)))
        .unwrap();
    system
}

#[test]
fn the_algebra_nodes_are_the_operations_of_the_sequences() {
    let system = two_states();
    let a = system.intervals("a").unwrap();
    let b = system.intervals("b").unwrap();
    let same = |formula: Formula, expected: &TimeIntervalSequence| {
        let evaluated = formula.evaluate_over(&system).unwrap();
        assert!(evaluated.covers_same(expected), "{formula}");
        assert_eq!(
            evaluated.observation_time(),
            expected.observation_time(),
            "{formula}"
        );
        assert_eq!(evaluated.label(), formula.to_string());
    };
    let (fa, fb) = (Formula::state("a"), Formula::state("b"));

    same(fa.clone(), a);
    same(fa.clone().and(fb.clone()), &a.intersection(b));
    same(fa.clone().or(fb.clone()), &a.union(b));
    same(!fa.clone(), &a.complement());
    same(fa.clone().shift(-2, 3), &a.transform(-2, 3).unwrap());
    same(
        !(fa.clone().and(fb.clone())).shift(1, 1),
        &a.intersection(b).transform(1, 1).unwrap().complement(),
    );
}

#[test]
fn an_empty_and_is_everywhere_and_an_empty_or_nowhere() {
    let system = StreamSystem::batch();
    let everywhere = Formula::And(vec![]).evaluate_over(&system).unwrap();
    assert_eq!(bounds(&everywhere), [(i64::MIN, i64::MAX)]);
    assert_eq!(
        everywhere.observation_time(),
        Some(ObservationTime::everything())
    );

    let nowhere = Formula::Or(vec![]).evaluate_over(&system).unwrap();
    assert!(nowhere.is_empty());
    assert_eq!(
        nowhere.observation_time(),
        Some(ObservationTime::everything())
    );
}

// Errors

#[test]
fn evaluation_names_what_went_wrong() {
    let mut system = StreamSystem::batch();
    system.insert_stream(numbers("count", &[(1, 1)])).unwrap();
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();
    let count = |condition| Formula::while_matching(Pattern::new("count", condition));

    assert_eq!(
        Formula::state("nope").evaluate_over(&system),
        Err(ProcessError::UnknownStream {
            stream: "nope".into()
        })
    );
    assert_eq!(
        Formula::occurs(Pattern::new("nope", Condition::<i64>::Any)).evaluate_over(&system),
        Err(ProcessError::UnknownStream {
            stream: "nope".into()
        })
    );
    assert_eq!(
        Formula::state("count").evaluate_over(&system),
        Err(ProcessError::NotATimeline {
            stream: "count".into()
        })
    );
    assert_eq!(
        Formula::while_matching(Pattern::new("up", Condition::<i64>::Any)).evaluate_over(&system),
        Err(ProcessError::NotPoints {
            stream: "up".into()
        })
    );
    assert_eq!(
        count(Condition::Equals(1.0_f64)).evaluate_over(&system),
        Err(ProcessError::ValueTypeMismatch {
            stream: "count".into(),
            expected: "i64",
            found: "f64",
        })
    );
    // The end pattern is checked too, even over the same member.
    let wrong_end = Formula::between(
        Pattern::new("count", Condition::Equals(1_i64)),
        Pattern::new("count", Condition::Equals("end".to_owned())),
    );
    assert!(matches!(
        wrong_end.evaluate_over(&system),
        Err(ProcessError::ValueTypeMismatch { .. })
    ));
    assert!(!ProcessError::UnknownStream { stream: "x".into() }
        .to_string()
        .is_empty());
}

#[test]
fn a_shift_keeps_the_end_of_time_and_saturates_other_bounds() {
    // Over an observation time to the end of time an open span reaches it; shifting it
    // must neither fail nor move that end.
    let system =
        system_with(words("motion", &[(10, "start")]).with_observation_time(window(0, i64::MAX)));
    let widened = motion_between()
        .shift(-2, 5)
        .evaluate_over(&system)
        .unwrap();
    assert_eq!(bounds(&widened), [(8, i64::MAX)]);

    // A shift too large for a bounded span saturates rather than failing.
    let mut system = StreamSystem::batch();
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();
    let pushed = Formula::state("up")
        .shift(i64::MAX, i64::MAX)
        .evaluate_over(&system)
        .unwrap();
    assert!(pushed.is_empty());
}

#[test]
fn nested_algebra_over_between_while_and_shift_matches_the_sequence_algebra() {
    let system = system_with(words(
        "motion",
        &[(10, "start"), (20, "stop"), (40, "start")],
    ));
    let between = motion_between();
    let held = Formula::While {
        pattern: word("motion", "start"),
        timeout: None,
    };
    let occurs = Formula::Occurs(word("motion", "stop"));
    let evaluate = |formula: &Formula| formula.evaluate_over(&system).unwrap();
    let (shifted, held_timeline, stops) = (
        evaluate(&between.clone().shift(-1, 2)),
        evaluate(&held),
        evaluate(&occurs),
    );

    let formula = !(between
        .clone()
        .shift(-1, 2)
        .and(held.clone())
        .or(occurs.clone()));
    let expected = shifted
        .intersection(&held_timeline)
        .union(&stops)
        .complement();
    let evaluated = evaluate(&formula);
    assert!(evaluated.covers_same(&expected), "{formula}");
    assert_eq!(evaluated.observation_time(), expected.observation_time());
}

#[test]
fn an_error_inside_any_node_surfaces_unchanged() {
    let system = two_states();
    let missing = || Formula::state("nope");
    let error = || {
        Err(ProcessError::UnknownStream {
            stream: "nope".into(),
        })
    };
    let state = || Formula::state("a");

    assert_eq!(
        missing().shift(1, 1).evaluate_over(&system).map(|_| ()),
        error()
    );
    assert_eq!((!missing()).evaluate_over(&system).map(|_| ()), error());
    assert_eq!(
        state().and(missing()).evaluate_over(&system).map(|_| ()),
        error()
    );
    assert_eq!(
        missing().or(state()).evaluate_over(&system).map(|_| ()),
        error()
    );
    assert_eq!(
        Formula::Occurs(word("nope", "x"))
            .and(state())
            .evaluate_over(&system)
            .map(|_| ()),
        error()
    );
}

#[test]
fn a_recipe_evaluates_like_its_formula_and_keeps_the_label() {
    let system = two_states();
    let formula = Formula::state("a").and(!Formula::state("b"));
    let direct = formula.evaluate_over(&system).unwrap();
    let through = Recipe::Timeline(formula.clone())
        .evaluate_over(&system)
        .unwrap();
    let timeline = through.as_time_interval().expect("a timeline");
    assert!(timeline.covers_same(&direct));
    assert_eq!(timeline.observation_time(), direct.observation_time());
    assert_eq!(timeline.label(), formula.to_string());

    assert_eq!(
        Recipe::Timeline(Formula::state("nope"))
            .evaluate_over(&system)
            .map(|_| ()),
        Err(ProcessError::UnknownStream {
            stream: "nope".into()
        })
    );
}

#[test]
fn every_points_recipe_evaluates_like_its_events() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(words("door", &[(5, "open"), (7, "open"), (9, "close")]))
        .unwrap();
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();
    for events in [
        Events::Matching(word("door", "open")),
        Events::changes("door"),
    ] {
        let through = Recipe::Points(events.clone()).evaluate_over(&system);
        assert_eq!(through, events.evaluate_over(&system));
        assert!(through.is_ok(), "{events}");
    }
}

// Events

#[test]
fn matching_keeps_the_points_and_their_values() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            words("door", &[(5, "open"), (7, "close"), (9, "open")])
                .with_observation_time(window(0, 20)),
        )
        .unwrap();
    let matched = Events::Matching(word("door", "open"))
        .evaluate_over(&system)
        .unwrap();
    let points = matched.as_time_point::<String>().unwrap();

    let listed: Vec<(i64, &str)> = points
        .iter()
        .map(|event| (event.timestamp(), event.value().as_str()))
        .collect();
    assert_eq!(listed, [(5, "open"), (9, "open")]);
    assert_eq!(points.label(), "matching(door = \"open\")");
    assert_eq!(points.observation_time(), Some(window(0, 20)));

    assert!(matches!(
        Events::Matching(Pattern::new("door", Condition::Equals(1_i64))).evaluate_over(&system),
        Err(ProcessError::ValueTypeMismatch { .. })
    ));
}

#[test]
fn matching_and_between_report_what_cannot_be_read() {
    let mut system = system_with(words("motion", &[(10, "start")]));
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();

    assert_eq!(
        Events::Matching(word("nothing", "x")).evaluate_over(&system),
        Err(ProcessError::UnknownStream {
            stream: "nothing".into()
        })
    );
    assert_eq!(
        Events::Matching(Pattern::new("up", Condition::<i64>::Any)).evaluate_over(&system),
        Err(ProcessError::NotPoints {
            stream: "up".into()
        })
    );
    // Both patterns of a between are read, whichever fails.
    for (start, end) in [("nothing", "motion"), ("motion", "nothing")] {
        let formula = Formula::between(word(start, "start"), word(end, "stop"));
        assert_eq!(
            formula.evaluate_over(&system).map(|_| ()),
            Err(ProcessError::UnknownStream {
                stream: "nothing".into()
            })
        );
    }
}

#[test]
fn changes_drop_the_repeats_and_keep_the_first_point_of_the_observation_time() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            words(
                "door",
                &[
                    (5, "open"),
                    (7, "open"),
                    (9, "close"),
                    (12, "close"),
                    (30, "close"),
                    (32, "open"),
                ],
            )
            .with_observation_time(window(7, 40)),
        )
        .unwrap();
    let changes = Events::changes("door").evaluate_over(&system).unwrap();
    let points = changes.as_time_point::<String>().unwrap();

    let listed: Vec<(i64, &str)> = points
        .iter()
        .map(|event| (event.timestamp(), event.value().as_str()))
        .collect();
    // 7 is the first point of the observation time, so it is kept although it repeats
    // the point at 5 dropped outside the observation time.
    assert_eq!(listed, [(7, "open"), (9, "close"), (32, "open")]);
    assert_eq!(points.label(), "changes(door)");
    assert_eq!(
        points.observation_time(),
        system.points::<String>("door").unwrap().observation_time()
    );
}

#[test]
fn matching_points_and_changes_keep_the_unit_of_their_input() {
    for unit in [Some(Unit::Milliseconds), None] {
        let mut door = words("door", &[(5, "open"), (9, "close"), (12, "open")]);
        door.set_unit(unit);
        let mut system = StreamSystem::batch();
        system.insert_stream(door).unwrap();

        let matched = Events::Matching(word("door", "open"))
            .evaluate_over(&system)
            .unwrap();
        let changes = Events::changes("door").evaluate_over(&system).unwrap();

        assert_eq!(matched.unit(), unit);
        assert_eq!(changes.unit(), unit);
    }
}

#[test]
fn changes_take_the_last_recorded_of_the_points_sharing_an_instant() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(numbers(
            "count",
            &[(5, 1), (10, 2), (10, 1), (15, 1), (20, 3), (20, 3)],
        ))
        .unwrap();
    let changes = Events::changes("count").evaluate_over(&system).unwrap();
    let points = changes.as_time_point::<i64>().unwrap();

    let listed: Vec<(i64, i64)> = points
        .iter()
        .map(|event| (event.timestamp(), *event.value()))
        .collect();
    assert_eq!(listed, [(5, 1), (20, 3)]);
}

#[test]
fn changes_report_what_cannot_be_read() {
    let system = system_with(words("motion", &[(10, "start")]));
    let mut with_timeline = system.clone();
    with_timeline
        .insert_stream(timeline("up", &[(0, 5)]))
        .unwrap();

    assert!(matches!(
        Events::changes("nothing").evaluate_over(&system),
        Err(ProcessError::UnknownStream { .. })
    ));
    assert!(matches!(
        Events::changes("up").evaluate_over(&with_timeline),
        Err(ProcessError::NotPoints { .. })
    ));
}

#[test]
fn changes_are_idempotent_and_leave_while_unchanged() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, _) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points).unwrap();

        let processor = vec![
            Processor::new("changes", "changes", Events::changes("p")),
            Processor::new("again", "again", Events::changes("changes")),
        ];
        let derived = update::run(&system, &processor).unwrap();
        let once = derived.points::<i64>("changes").unwrap();
        let twice = derived.points::<i64>("again").unwrap();
        assert!(once.iter().eq(twice.iter()), "applying it twice");
        assert_eq!(once.observation_time(), twice.observation_time());

        // No two consecutive samples are equal unless an unobserved instant
        // lies between them.
        let kept: Vec<_> = once.iter().collect();
        assert!(kept.windows(2).all(|pair| {
            let (before, after) = (pair[0], pair[1]);
            before.timestamp() < after.timestamp()
                && (before.value() != after.value()
                    || (before.timestamp()..after.timestamp())
                        .any(|instant| !once.is_observed(instant)))
        }));

        let mut together = system.clone();
        together.insert_stream(once.clone()).unwrap();
        let original = Formula::while_matching(Pattern::new("p", condition.clone()))
            .evaluate_over(&together)
            .unwrap();
        let reduced = Formula::while_matching(Pattern::new("changes", condition))
            .evaluate_over(&together)
            .unwrap();
        assert!(original.covers_same(&reduced));
        assert_eq!(original.observation_time(), reduced.observation_time());
    });
}

// Processors

/// The outputs of `processors` filed into `system`, all or nothing.
fn apply(system: &mut StreamSystem, processors: &[Processor]) -> Result<(), ProcessError> {
    let derived = update::run(system, processors)?;
    for id in derived.derived() {
        let sequence = derived.get(id).expect("listed").clone();
        system.insert_stream(sequence).unwrap();
    }
    Ok(())
}

#[test]
fn each_processor_files_its_output_under_its_id() {
    let mut system = system_with(words("motion", &[(10, "start"), (25, "end")]));
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();

    let processor = vec![
        Processor::new("active", "active", motion_between()),
        Processor::new("changes", "changes", Events::changes("motion")),
    ];
    assert_eq!(processor[0].output(), "active");
    assert_eq!(processor[0].recipe(), &Recipe::Timeline(motion_between()));

    let derived = update::run(&system, &processor).unwrap();
    assert!(derived.derived().eq(["active", "changes"]));
    assert_eq!(bounds(derived.intervals("active").unwrap()), [(10, 25)]);
    assert!(derived.points::<String>("changes").is_some());
}

#[test]
fn outputs_that_read_no_other_output_see_the_system_as_it_was() {
    let system = system_with(words("motion", &[(10, "start"), (25, "end")]));
    let processor = vec![
        Processor::new("a", "a", motion_between()),
        Processor::new("b", "b", Formula::state("missing")),
    ];

    assert_eq!(
        update::run(&system, &processor).map(drop),
        Err(ProcessError::UnknownStream {
            stream: "missing".into()
        })
    );
}

#[test]
fn a_failing_output_leaves_the_system_untouched() {
    let mut system = system_with(words("motion", &[(10, "start"), (25, "end")]));
    let before = system.clone();

    let processor = vec![
        Processor::new("good", "good", motion_between()),
        Processor::new("zzz-bad", "zzz-bad", Formula::state("missing")),
    ];

    assert_eq!(
        apply(&mut system, &processor),
        Err(ProcessError::UnknownStream {
            stream: "missing".into()
        })
    );
    assert_eq!(system, before);
}

// Per-instant oracles

/// A random point sequence of small numbers, observed over a random observation time.
fn random_numbers(random: &mut Random) -> TimePointSequence<i64> {
    let drawn = random.below(13);
    let events = (0..drawn)
        .map(|_| {
            TimePointEvent::new(
                random.between(DOMAIN_START, DOMAIN_END),
                random.between(0, 4),
            )
        })
        .collect();
    TimePointSequence::from_events("p", events).with_observed_over(observation_time(random))
}

/// A random condition on the small numbers, with its meaning as a closure.
fn random_test(random: &mut Random) -> (Condition<i64>, Box<dyn Fn(i64) -> bool>) {
    let bound = random.between(0, 4);
    match random.below(4) {
        0 => (Condition::Equals(bound), Box::new(move |v| v == bound)),
        1 => (Condition::Less(bound), Box::new(move |v| v < bound)),
        2 => (
            Condition::GreaterOrEqual(bound),
            Box::new(move |v| v >= bound),
        ),
        _ => (Condition::Any, Box::new(|_| true)),
    }
}

/// What is known of `timeline` at `instant`: `None` when unobserved.
fn state(timeline: &TimeIntervalSequence, instant: i64) -> Option<bool> {
    if timeline.is_observed(instant) {
        Some(timeline.contains(instant))
    } else {
        assert!(
            !timeline.contains(instant),
            "active but unobserved at {instant}"
        );
        None
    }
}

/// The first observed instant of the stretch of `observed` instants that holds
/// `instant`, with nothing happening before the domain.
fn observed_start(instant: i64, observed: &dyn Fn(i64) -> bool) -> i64 {
    let mut start = instant;
    while start > DOMAIN_START - 1 && observed(start - 1) {
        start -= 1;
    }
    start
}

#[test]
fn occurs_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let active = Formula::occurs(Pattern::new("p", condition))
            .evaluate_over(&system)
            .unwrap();

        for instant in CHECK {
            let expected = points
                .is_observed(instant)
                .then(|| points.get(instant).iter().any(|event| test(*event.value())));
            assert_eq!(state(&active, instant), expected, "instant {instant}");
        }
    });
}

#[test]
fn hold_is_active_for_a_duration_from_each_matching_point() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            words("p", &[(0, "a"), (2, "a"), (3, "b"), (10, "a"), (20, "a")])
                .with_observation_time(ObservationTime::everything()),
        )
        .unwrap();
    let pattern = word("p", "a");

    // Holds [0, 3) and [2, 5) merge, [10, 13) stands alone, and the one at 20
    // lasts three ticks.
    let held = Formula::hold(pattern.clone(), 3)
        .evaluate_over(&system)
        .unwrap();
    assert_eq!(bounds(&held), [(0, 5), (10, 13), (20, 23)]);

    // Holds that touch merge too.
    let touching = Formula::hold(pattern.clone(), 2)
        .evaluate_over(&system)
        .unwrap();
    assert_eq!(bounds(&touching), [(0, 4), (10, 12), (20, 22)]);

    // One tick is `Occurs`, and a hold is the shift it stands for.
    assert_eq!(
        Formula::hold(pattern.clone(), 1),
        Formula::occurs(pattern.clone()).shift(0, 0)
    );
    assert_eq!(
        Formula::hold(pattern.clone(), 4),
        Formula::Shift {
            formula: Box::new(Formula::Occurs(pattern)),
            alpha: 0,
            beta: 3,
        }
    );
}

#[test]
#[should_panic(expected = "a hold lasts at least one tick")]
fn a_hold_of_no_duration_panics() {
    let _ = Formula::hold(word("p", "a"), 0);
}

#[test]
#[should_panic(expected = "a hold lasts at least one tick")]
fn a_hold_of_a_negative_duration_panics() {
    let _ = Formula::hold(word("p", "a"), -2);
}

#[test]
fn hold_equals_its_shifted_occurs_and_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let ticks = random.between(1, 6);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let pattern = Pattern::new("p", condition);
        let held = Formula::hold(pattern.clone(), ticks)
            .evaluate_over(&system)
            .unwrap();
        let definition = Formula::occurs(pattern)
            .shift(0, ticks - 1)
            .evaluate_over(&system)
            .unwrap();
        assert_eq!(held, definition);

        // Active at `instant` when a matching point `t` has t <= instant <
        // t + ticks. Known when the whole window of points that could have
        // made it active, `instant - ticks < t <= instant`, was observed.
        for instant in CHECK {
            let active = points.iter().any(|event| {
                test(*event.value())
                    && event.timestamp() <= instant
                    && instant < event.timestamp() + ticks
            });
            let window_seen = (instant - ticks + 1..=instant).all(|t| points.is_observed(t));
            let expected = window_seen.then_some(active);
            assert_eq!(state(&held, instant), expected, "instant {instant}");
        }
    });
}

#[test]
fn while_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let active = Formula::while_matching(Pattern::new("p", condition))
            .evaluate_over(&system)
            .unwrap();

        for instant in CHECK {
            let expected = if points.is_observed(instant) {
                let from = observed_start(instant, &|t| points.is_observed(t));
                // The last sample at or before the instant, in the observation time.
                points
                    .iter()
                    .rfind(|event| (from..=instant).contains(&event.timestamp()))
                    .map(|event| test(*event.value()))
            } else {
                None
            };
            assert_eq!(state(&active, instant), expected, "instant {instant}");
        }
    });
}

#[test]
fn while_within_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, test) = random_test(random);
        let timeout = random.between(1, 12);
        let mut system = StreamSystem::batch();
        system.insert_stream(points.clone()).unwrap();

        let active = Formula::while_within(Pattern::new("p", condition), timeout)
            .evaluate_over(&system)
            .unwrap();

        for instant in CHECK {
            let expected = if points.is_observed(instant) {
                let from = observed_start(instant, &|t| points.is_observed(t));
                // The last sample at or before the instant, in the observation time, holds
                // for `timeout` ticks; then inactive until a later sample, and
                // unknown when none comes.
                let later = points.iter().any(|event| {
                    event.timestamp() > instant && points.is_observed(event.timestamp())
                });
                points
                    .iter()
                    .rfind(|event| (from..=instant).contains(&event.timestamp()))
                    .and_then(|event| {
                        if instant - event.timestamp() < timeout {
                            Some(test(*event.value()))
                        } else {
                            later.then_some(false)
                        }
                    })
            } else {
                None
            };
            assert_eq!(
                state(&active, instant),
                expected,
                "instant {instant}, timeout {timeout}"
            );
        }
    });
}

#[test]
fn while_within_equals_while_matching_when_no_gap_outlasts_the_timeout() {
    for_each_seed(property_cases(), |random, _| {
        let points = random_numbers(random);
        let (condition, _) = random_test(random);
        let mut system = StreamSystem::batch();
        system.insert_stream(points).unwrap();

        let pattern = || Pattern::new("p", condition.clone());
        // Longer than the domain, so no sample or run is ever that long.
        let within = Formula::while_within(pattern(), 10 * (DOMAIN_END - DOMAIN_START) + 100)
            .evaluate_over(&system)
            .unwrap();
        let matching = Formula::while_matching(pattern())
            .evaluate_over(&system)
            .unwrap();

        // The timeout only matters past the domain, where the last sample
        // would hold to the end of time.
        for instant in CHECK {
            assert_eq!(
                state(&within, instant),
                state(&matching, instant),
                "instant {instant}"
            );
        }
    });
}

#[test]
fn while_within_is_inactive_after_a_timeout_and_unknown_after_the_last() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            numbers("count", &[(10, 9), (50, 1), (60, 9)]).with_observation_time(window(0, 100)),
        )
        .unwrap();
    let crowded = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 15);
    let active = crowded.evaluate_over(&system).unwrap();

    assert_eq!(bounds(&active), [(10, 25), (60, 75)]);
    // Inactive from a timeout to the next sample, and unknown from the last
    // timeout to the end of the observation time.
    assert_eq!(observed_bounds(active.observation_time()), [(10, 75)]);
    assert!(active.is_observed(30) && !active.contains(30));
    assert!(!active.is_observed(90));
    assert_eq!(active.label(), "while(count > 5, within 15)");
    assert_eq!(crowded.to_string(), "while(count > 5, within 15)");
}

#[test]
fn while_within_is_an_atom_of_the_normal_form() {
    let sample = Formula::while_within(Pattern::new("count", Condition::Greater(5_i64)), 15);
    let formula = !(sample.clone().and(Formula::state("up")));

    assert_eq!(
        formula.conjunctive_normal_form().to_string(),
        "(¬while(count > 5, within 15) ∨ ¬up)"
    );
}

#[test]
#[should_panic(expected = "a sample holds at least one tick")]
fn while_within_refuses_a_timeout_that_is_not_positive() {
    let _ = Formula::while_within(Pattern::new("count", Condition::Any::<i64>), 0);
}

#[test]
fn not_of_a_state_started_on_a_new_timeline_is_unknown_after_the_start() {
    let mut up = TimeIntervalSequence::new("up");
    up.insert(span(0, 5)).unwrap();
    up.start_at(10).unwrap();
    let mut system = StreamSystem::batch();
    system.insert_stream(up).unwrap();

    let not_up = (!Formula::state("up")).evaluate_over(&system).unwrap();
    assert_eq!(bounds(&not_up), [(5, 10)]);
    assert!(not_up.is_observed(10) && !not_up.contains(10));
    for after in [11, 50, i64::MAX - 1] {
        assert!(!not_up.is_observed(after) && !not_up.contains(after));
    }
    assert!(!not_up.is_open());
}

#[test]
fn state_over_a_timeline_fed_by_starts_and_ends_is_between_over_its_points() {
    for_each_seed(property_cases(), |random, _| {
        // A bounded observation time, the case where the two could part.
        let Some(observed_over) =
            observation_time(random).filter(|drawn| *drawn != ObservationTime::everything())
        else {
            return;
        };
        // Starts and ends taking turns at observed instants, in time order,
        // the last start sometimes left open.
        let inputs: Vec<(i64, &str)> = (DOMAIN_START..DOMAIN_END)
            .filter(|&instant| observed_over.contains(instant) && random.chance(1, 6))
            .enumerate()
            .map(|(index, instant)| (instant, if index % 2 == 0 { "start" } else { "end" }))
            .collect();

        // The timeline fed by them, then observed over the observation time.
        let mut fed = TimeIntervalSequence::new("fed");
        for &(instant, word) in &inputs {
            if word == "start" {
                fed.start_at(instant).unwrap();
            } else {
                fed.end_at(instant).unwrap();
            }
        }
        let mut system = system_with(words("motion", &inputs).with_observation_time(observed_over));
        system
            .insert_stream(fed.with_observation_time(observed_over))
            .unwrap();

        let state = Formula::state("fed").evaluate_over(&system).unwrap();
        let between = motion_between().evaluate_over(&system).unwrap();
        assert_eq!(bounds(&state), bounds(&between), "{inputs:?}");
        assert_eq!(
            state.observation_time(),
            between.observation_time(),
            "{inputs:?}"
        );
        assert_eq!(state.open_start(), between.open_start(), "{inputs:?}");
    });
}

#[test]
fn between_matches_its_definition_at_every_instant() {
    for_each_seed(property_cases(), |random, _| {
        let first = random_numbers(random);
        let mut second = random_numbers(random);
        second.set_label("q");
        let same_member = random.chance(1, 2);
        let (start_condition, starts) = random_test(random);
        let (end_condition, ends) = random_test(random);

        let mut system = StreamSystem::batch();
        system.insert_stream(first).unwrap();
        system.insert_stream(second).unwrap();
        // The streams as the system holds them, sharing its observation time.
        let first = system.points::<i64>("p").unwrap().clone();
        let second = system.points::<i64>("q").unwrap().clone();
        let end_key = if same_member { "p" } else { "q" };
        let closing = if same_member { &first } else { &second };

        let formula = Formula::between(
            Pattern::new("p", start_condition),
            Pattern::new(end_key, end_condition),
        );
        let active = formula.evaluate_over(&system).unwrap();

        let oracle = between_states(&first, closing, same_member, &starts, &ends, CHECK);
        for instant in CHECK {
            assert_eq!(
                state(&active, instant),
                oracle.state(instant),
                "instant {instant}"
            );
        }

        // Open exactly when a span is open after every point, its last span
        // ending where the observation time does.
        assert_eq!(active.open_start().is_some(), oracle.ongoing.is_some());
        if oracle.ongoing.is_some() {
            let observed_end = active
                .observation_time()
                .as_slice()
                .last()
                .map(|observed| observed.end());
            assert!(active
                .last()
                .is_some_and(|last| Some(last.end()) == observed_end));
        }
    });
}

// Chained outputs

#[test]
fn point_outputs_can_read_point_outputs() {
    let system = system_with(words(
        "motion",
        &[(0, "open"), (2, "open"), (5, "close"), (8, "open")],
    ));

    let processor = vec![
        Processor::new("changes", "changes", Events::changes("motion")),
        Processor::new(
            "opened",
            "opened",
            Events::Matching(word("changes", "open")),
        ),
    ];
    let derived = update::run(&system, &processor).unwrap();

    assert_eq!(derived.points::<String>("opened").unwrap().len(), 2);
    assert_eq!(derived.points::<String>("changes").unwrap().len(), 3);
}

#[test]
fn a_formula_that_reads_its_own_output_is_a_cycle() {
    let processor = Processor::new("a", "a", !Formula::state("a"));
    let cycle = ProcessError::Cycle {
        streams: vec!["a".into()],
    };

    assert_eq!(processor.check(), Err(cycle.clone()));
    assert_eq!(processor.validate(), Err(vec![cycle.clone()]));
    assert_eq!(
        update::run(&StreamSystem::batch(), &[processor]).map(drop),
        Err(cycle)
    );
}

#[test]
fn check_accepts_a_processor_that_reads_another_output_or_a_member() {
    for processor in [
        Processor::new("b", "b", Formula::state("a")),
        Processor::new("c", "c", Formula::state("b").and(Formula::state("outside"))),
    ] {
        assert_eq!(processor.check(), Ok(()), "{processor}");
    }
}

#[test]
fn a_failure_in_a_chain_leaves_the_system_as_it_was() {
    let mut system = StreamSystem::batch();
    system.insert_stream(timeline("up", &[(0, 5)])).unwrap();
    let untouched = system.clone();

    let processor = vec![
        Processor::new("first", "first", Formula::state("up")),
        Processor::new(
            "second",
            "second",
            Formula::state("first").and(Formula::state("missing")),
        ),
    ];

    assert_eq!(
        apply(&mut system, &processor),
        Err(ProcessError::UnknownStream {
            stream: "missing".into()
        })
    );
    assert_eq!(system, untouched);
}
