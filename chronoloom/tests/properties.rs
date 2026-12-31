//! Properties of timelines checked against the instant-set oracle, over many
//! seeded random inputs. A failure names its seed: replay it by running the
//! property with `for_each_seed` narrowed to that one seed.

mod common;
#[path = "common/expressions.rs"]
mod expressions;
#[path = "common/open_spans.rs"]
mod open_spans;
#[path = "common/streams.rs"]
mod streams;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use chronoloom::expression::{EvaluationError, EventList, Expression, Operator, SequenceBindings};
use chronoloom::{
    DType, Event, IntervalError, ObservationTime, Sequence, StreamSystem, TimeIntervalEvent,
    TimeIntervalSequence, TimePointEvent, TimePointSequence, Value,
};

use common::{
    assert_knows, bounds, for_each_seed, instants, observation_time, observed_instants,
    point_events, property_cases, span, spans, spans_in_time_order, InstantSet, Knowledge,
    ObservedOver, Random, Truth, Window, CHECK_END, DOMAIN_END, DOMAIN_START,
};
use expressions::{
    any_points, mixed_tree, point_tree, singleton_points, Leaves, Oracle, PointShifts,
    INTERVAL_NAMES,
};
use open_spans::{assert_open_span_observed, maybe_open_timeline};

/// Most spans an operand is built from.
const SPAN_COUNT: u64 = 12;

/// A random timeline, observed always, and the oracle of the instants it
/// covers.
fn timeline(random: &mut Random, label: &str) -> (TimeIntervalSequence, InstantSet) {
    let drawn = spans(random, SPAN_COUNT);
    let oracle = InstantSet::from_spans(&drawn);
    (
        TimeIntervalSequence::from_spans(label, drawn)
            .with_observation_time(ObservationTime::everything()),
        oracle,
    )
}

/// The observation time recorded data grows: the instants from the first to the last
/// one, or none.
fn hull_of(instants: &InstantSet) -> Vec<(i64, i64)> {
    instants.hull(instants).to_spans()
}

#[test]
fn recorded_points_grow_the_observation_time_to_their_hull() {
    for_each_seed(property_cases(), |random, _| {
        let mut events = point_events(random, 8);
        if random.chance(1, 4) {
            events.push(TimePointEvent::new(i64::MAX, 99));
        }
        let mut recorded = TimePointSequence::new("p");
        let mut oracle = InstantSet::default();
        for event in &events {
            recorded.insert(*event);
            let at = event.timestamp();
            // A point at `i64::MAX` adds nothing.
            if at != i64::MAX {
                oracle = oracle.union(&InstantSet::from_spans(&[span(at, at + 1)]));
            }
            let observed: Vec<(i64, i64)> = recorded
                .observation_time()
                .map(|observed| (observed.start(), observed.end()))
                .into_iter()
                .collect();
            assert_eq!(observed, hull_of(&oracle), "{events:?}");
        }
        assert_eq!(recorded.len(), events.len());
        let built = TimePointSequence::from_events("p", events.clone());
        assert_eq!(
            built.observation_time(),
            recorded.observation_time(),
            "{events:?}"
        );
    });
}

#[test]
fn recorded_spans_grow_the_observation_time_to_their_hull() {
    for_each_seed(property_cases(), |random, _| {
        let drawn = spans(random, SPAN_COUNT);
        let mut recorded = TimeIntervalSequence::new("a");
        let mut oracle = InstantSet::default();
        for piece in &drawn {
            recorded.insert(*piece).unwrap();
            oracle = oracle.union(&InstantSet::from_spans(&[*piece]));
            let observed: Vec<(i64, i64)> = recorded
                .observation_time()
                .map(|observed| (observed.start(), observed.end()))
                .into_iter()
                .collect();
            assert_eq!(observed, hull_of(&oracle), "{drawn:?}");
        }
        let built = TimeIntervalSequence::from_spans("a", drawn.clone());
        assert_eq!(
            built.observation_time(),
            recorded.observation_time(),
            "{drawn:?}"
        );
        assert_eq!(built, recorded);
    });
}

#[test]
fn union_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, a_instants) = timeline(random, "a");
        let (b, b_instants) = timeline(random, "b");
        assert_eq!(
            bounds(&a.union(&b)),
            a_instants.union(&b_instants).to_spans()
        );
    });
}

#[test]
fn intersection_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, a_instants) = timeline(random, "a");
        let (b, b_instants) = timeline(random, "b");
        assert_eq!(
            bounds(&a.intersection(&b)),
            a_instants.intersection(&b_instants).to_spans()
        );
    });
}

#[test]
fn difference_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, a_instants) = timeline(random, "a");
        let (b, b_instants) = timeline(random, "b");
        assert_eq!(
            bounds(&a.difference(&b)),
            a_instants.difference(&b_instants).to_spans()
        );
    });
}

#[test]
fn symmetric_difference_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, a_instants) = timeline(random, "a");
        let (b, b_instants) = timeline(random, "b");
        assert_eq!(
            bounds(&a.symmetric_difference(&b)),
            a_instants.symmetric_difference(&b_instants).to_spans()
        );
    });
}

#[test]
fn transform_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, oracle) = timeline(random, "a");
        let alpha = random.between(-8, 9);
        let beta = random.between(-8, 9);
        let transformed = timeline
            .transform(alpha, beta)
            .expect("shifts this small never overflow");
        assert_eq!(
            bounds(&transformed),
            oracle.transform(alpha, beta).to_spans(),
            "alpha {alpha}, beta {beta}"
        );
    });
}

#[test]
fn from_spans_is_normalized_and_measured() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, oracle) = timeline(random, "a");
        let spans = bounds(&timeline);

        // Sorted, disjoint and never touching: each span ends strictly before
        // the next starts.
        for pair in spans.windows(2) {
            assert!(
                pair[0].1 < pair[1].0,
                "{:?} and {:?} should have merged",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(timeline.active_duration(), oracle.len());
    });
}

#[test]
fn contains_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, oracle) = timeline(random, "a");
        for _ in 0..16 {
            let instant = instants(random);
            assert_eq!(
                timeline.contains(instant),
                oracle.contains(instant),
                "instant {instant}"
            );
        }
    });
}

#[test]
fn building_twice_gives_identical_output() {
    for_each_seed(property_cases(), |random, _| {
        let drawn = spans(random, SPAN_COUNT);
        let first = TimeIntervalSequence::from_spans("a", drawn.clone());
        let second = TimeIntervalSequence::from_spans("a", drawn);
        assert_eq!(first.as_slice(), second.as_slice());

        let events = point_events(random, SPAN_COUNT);
        let first = TimePointSequence::from_events("p", events.clone());
        let second = TimePointSequence::from_events("p", events);
        assert_eq!(first.as_slice(), second.as_slice());
    });
}

#[test]
fn generated_inputs_stay_in_the_domain() {
    for_each_seed(property_cases(), |random, _| {
        for span in spans(random, SPAN_COUNT) {
            assert!(span.start() >= 0 && span.end() <= DOMAIN_END);
        }
        for event in point_events(random, SPAN_COUNT) {
            assert!((0..DOMAIN_END).contains(&event.timestamp()));
        }
    });
}

/// A random timeline observed over a random observation time, with what the oracle knows
/// of it.
fn observed_timeline(random: &mut Random, label: &str) -> (TimeIntervalSequence, Knowledge) {
    let drawn = spans(random, SPAN_COUNT);
    let observed_over = observation_time(random);
    let knowledge = Knowledge::new(
        observed_instants(observed_over),
        &InstantSet::from_spans(&drawn),
    );
    let timeline = TimeIntervalSequence::from_spans(label, drawn).with_observed_over(observed_over);
    (timeline, knowledge)
}

#[test]
fn observed_timelines_match_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, knowledge) = observed_timeline(random, "a");
        assert_knows(&timeline, &knowledge, "construction");
    });
}

#[test]
fn three_valued_union_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, known_a) = observed_timeline(random, "a");
        let (b, known_b) = observed_timeline(random, "b");
        assert_knows(&a.union(&b), &known_a.union(&known_b), "union");
    });
}

#[test]
fn three_valued_intersection_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, known_a) = observed_timeline(random, "a");
        let (b, known_b) = observed_timeline(random, "b");
        assert_knows(
            &a.intersection(&b),
            &known_a.intersection(&known_b),
            "intersection",
        );
    });
}

#[test]
fn three_valued_difference_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, known_a) = observed_timeline(random, "a");
        let (b, known_b) = observed_timeline(random, "b");
        assert_knows(
            &a.difference(&b),
            &known_a.difference(&known_b),
            "difference",
        );
    });
}

#[test]
fn three_valued_symmetric_difference_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (a, known_a) = observed_timeline(random, "a");
        let (b, known_b) = observed_timeline(random, "b");
        assert_knows(
            &a.symmetric_difference(&b),
            &known_a.symmetric_difference(&known_b),
            "symmetric difference",
        );
    });
}

#[test]
fn three_valued_complement_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, knowledge) = observed_timeline(random, "a");
        assert_knows(
            &timeline.complement(),
            &knowledge.complement(),
            "complement",
        );
    });
}

#[test]
fn three_valued_transform_matches_the_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, knowledge) = observed_timeline(random, "a");
        let alpha = random.between(-8, 9);
        let beta = random.between(-8, 9);
        let transformed = timeline.transform(alpha, beta).expect("small shifts");
        assert_knows(
            &transformed,
            &knowledge.transform(alpha, beta),
            &format!("transform({alpha}, {beta})"),
        );
    });
}

#[test]
fn complementing_twice_covers_the_same_within_the_observation_time() {
    for_each_seed(property_cases(), |random, _| {
        let (timeline, _) = observed_timeline(random, "a");
        let twice = timeline.complement().complement();
        assert!(twice.covers_same(&timeline));
        assert_eq!(twice.observation_time(), timeline.observation_time());
    });
}

/// The transform's observation time checked against its meaning: wherever the result
/// is observed, every way of filling in the unknown instants gives it the
/// state it reads.
#[test]
fn transform_is_observed_only_where_every_completion_agrees() {
    for_each_seed(property_cases(), |random, _| {
        // Observed over one span inside [0, 10); the rest of [0, 10) is unknown.
        let start = random.between(0, 10);
        let end = random.between(start + 1, 11);
        let holes: Vec<i64> = (0..10)
            .filter(|instant| !(start..end).contains(instant))
            .collect();
        let active: Vec<TimeIntervalEvent<()>> = (start..end)
            .filter(|_| random.chance(1, 2))
            .map(|instant| span(instant, instant + 1))
            .collect();
        let timeline = TimeIntervalSequence::from_spans("a", active.clone())
            .with_observation_time(ObservationTime::new(start, end).unwrap());

        let alpha = random.between(-4, 5);
        let beta = random.between(-4, 5);
        let transformed = timeline.transform(alpha, beta).expect("small shifts");

        for fill in 0..(1_u32 << holes.len()) {
            let mut completed = active.clone();
            for (bit, &hole) in holes.iter().enumerate() {
                if (fill >> bit) & 1 == 1 {
                    completed.push(span(hole, hole + 1));
                }
            }
            let result = InstantSet::from_spans(&completed).transform(alpha, beta);
            // Far enough inside [0, 10) that the window never reads past it.
            for instant in 4..6 {
                if transformed.is_observed(instant) {
                    assert_eq!(
                        transformed.contains(instant),
                        result.contains(instant),
                        "instant {instant}, transform({alpha}, {beta}), observed [{start}, {end}), fill {fill}"
                    );
                }
            }
        }
    });
}

/// First instant a generated slice range can start at.
const RANGE_START: i64 = -4;

/// A random range of time around the domain, as its two bounds.
fn range(random: &mut Random) -> (i64, i64) {
    let start = random.between(RANGE_START, DOMAIN_END - 1);
    (start, start + random.between(1, DOMAIN_END - start + 1))
}

#[test]
fn slicing_a_timeline_intersects_spans_and_observation_time_with_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let (start, end) = range(random);
        let (timeline, _) = timeline(random, "a");
        let timeline = timeline.with_observed_over(observation_time(random));
        let window = InstantSet::from_spans(&[span(start, end)]);

        let sliced = timeline.slice(start..end);

        let covered = InstantSet::from_spans(timeline.iter());
        assert_eq!(bounds(&sliced), covered.intersection(&window).to_spans());
        let observed = observed_instants(timeline.observation_time()).intersection(&window);
        assert_eq!(observed_instants(sliced.observation_time()), observed);
        assert_eq!(sliced.label(), timeline.label());
    });
}

#[test]
fn slicing_points_keeps_the_events_and_observation_time_inside_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let (start, end) = range(random);
        let drawn = point_events(random, SPAN_COUNT);
        let readings = TimePointSequence::from_events("readings", drawn)
            .with_observed_over(observation_time(random));
        let window = InstantSet::from_spans(&[span(start, end)]);

        let sliced = readings.slice(start..end);

        let expected: Vec<_> = readings
            .iter()
            .filter(|event| (start..end).contains(&event.timestamp()))
            .cloned()
            .collect();
        assert_eq!(sliced.as_slice(), expected.as_slice());
        let observed = observed_instants(readings.observation_time()).intersection(&window);
        assert_eq!(observed_instants(sliced.observation_time()), observed);
        assert_eq!(sliced.label(), "readings");
    });
}

#[test]
fn slicing_twice_is_slicing_once_to_the_overlap() {
    for_each_seed(property_cases(), |random, _| {
        let (a, b) = range(random);
        let (c, d) = range(random);
        let (timeline, _) = timeline(random, "a");
        let timeline = timeline.with_observed_over(observation_time(random));
        assert_eq!(
            timeline.slice(a..b).slice(c..d),
            timeline.slice(a.max(c)..b.min(d))
        );

        let readings = TimePointSequence::from_events("r", point_events(random, SPAN_COUNT))
            .with_observed_over(observation_time(random));
        assert_eq!(
            readings.slice(a..b).slice(c..d),
            readings.slice(a.max(c)..b.min(d))
        );
    });
}

/// Instants a tied batch draws from: few, so most events share one.
const TIED_INSTANTS: i64 = 6;

/// Up to `count` point events on a few instants, in no particular order, each
/// carrying its arrival order as its value.
fn tied_point_events(random: &mut Random, count: u64) -> Vec<TimePointEvent<i64>> {
    let drawn = random.below(count + 1);
    let base = random.between(DOMAIN_START, DOMAIN_END - TIED_INSTANTS);
    (0..drawn)
        .map(|order| {
            let at = base + random.between(0, TIED_INSTANTS);
            TimePointEvent::new(at, order as i64)
        })
        .collect()
}

/// `events` cut into consecutive batches of random sizes, in arrival order.
fn cut_into_batches<T: Clone>(random: &mut Random, events: &[T]) -> Vec<Vec<T>> {
    let mut batches = Vec::new();
    let mut rest = events;
    while !rest.is_empty() {
        let size = 1 + random.below(rest.len() as u64) as usize;
        let (batch, after) = rest.split_at(size);
        batches.push(batch.to_vec());
        rest = after;
    }
    batches
}

/// Checks `sequence` against the tie-order oracle: at each instant, the
/// events of `arrivals` at it in the order they arrived, and nothing else.
fn assert_ties_keep_arrival_order(
    sequence: &TimePointSequence<i64>,
    arrivals: &[TimePointEvent<i64>],
    route: &str,
) {
    let instants: BTreeSet<i64> = arrivals.iter().map(TimePointEvent::timestamp).collect();
    for &instant in &instants {
        let expected: Vec<i64> = arrivals
            .iter()
            .filter(|event| event.timestamp() == instant)
            .map(|event| *event.value())
            .collect();
        let held: Vec<i64> = sequence
            .get(instant)
            .iter()
            .map(|event| *event.value())
            .collect();
        assert_eq!(held, expected, "{route}: the events at {instant}");
    }
    assert_eq!(
        sequence.len(),
        arrivals.len(),
        "{route}: no event lost or added"
    );
    assert_eq!(sequence.instant_count(), instants.len(), "{route}");
    assert!(
        sequence
            .as_slice()
            .is_sorted_by_key(TimePointEvent::timestamp),
        "{route}: events in time order"
    );
}

#[test]
fn events_sharing_an_instant_keep_their_arrival_order_however_they_are_recorded() {
    let mut tied = 0;
    for_each_seed(property_cases(), |random, _| {
        let arrivals = tied_point_events(random, 2 * SPAN_COUNT);
        let batches = cut_into_batches(random, &arrivals);
        let instants: BTreeSet<i64> = arrivals.iter().map(TimePointEvent::timestamp).collect();
        if instants.len() < arrivals.len() {
            tied += 1;
        }

        let built = TimePointSequence::from_events("r", arrivals.clone());
        assert_ties_keep_arrival_order(&built, &arrivals, "from_events");

        let mut inserted = TimePointSequence::new("r");
        for event in arrivals.iter().cloned() {
            inserted.insert(event);
        }
        assert_ties_keep_arrival_order(&inserted, &arrivals, "insert");

        let mut extended = TimePointSequence::new("r");
        for batch in &batches {
            extended.extend(batch.iter().cloned());
        }
        assert_ties_keep_arrival_order(&extended, &arrivals, "extend");

        let as_event = |event: &TimePointEvent<i64>| {
            Event::Point(TimePointEvent::new(
                event.timestamp(),
                Value::from(*event.value()),
            ))
        };
        let mut recorded = Sequence::from(TimePointSequence::<i64>::new("r"));
        for batch in &batches {
            recorded
                .record_batch(batch.iter().map(as_event))
                .expect("integer points are accepted");
        }
        let recorded = recorded.as_time_point::<i64>().expect("a point sequence");
        assert_ties_keep_arrival_order(recorded, &arrivals, "Sequence::record_batch");

        let mut system = StreamSystem::batch();
        system
            .insert_stream(TimePointSequence::<i64>::new("r"))
            .unwrap();
        for batch in &batches {
            system
                .record_batch(BTreeMap::from([(
                    "r".to_owned(),
                    batch.iter().map(as_event).collect(),
                )]))
                .expect("integer points are accepted");
        }
        let through_system = system.points::<i64>("r").expect("a point stream");
        assert_ties_keep_arrival_order(through_system, &arrivals, "StreamSystem::record_batch");

        // Every route is observed over the hull of the arrivals, a point at
        // `t` adding `[t, t + 1)`, however the arrivals were cut.
        let hull = arrivals
            .iter()
            .map(TimePointEvent::timestamp)
            .min()
            .zip(arrivals.iter().map(TimePointEvent::timestamp).max())
            .map(|(first, last)| ObservationTime::new(first, last + 1).unwrap());
        for (route, observed) in [
            ("from_events", built.observation_time()),
            ("insert", inserted.observation_time()),
            ("extend", extended.observation_time()),
            ("Sequence::record_batch", recorded.observation_time()),
            (
                "StreamSystem::record_batch",
                through_system.observation_time(),
            ),
            ("the system", system.observation_time()),
        ] {
            assert_eq!(observed, hull, "{route}: the observation time");
        }

        let mut cut_otherwise = StreamSystem::batch();
        cut_otherwise
            .insert_stream(TimePointSequence::<i64>::new("r"))
            .unwrap();
        for batch in cut_into_batches(random, &arrivals) {
            cut_otherwise
                .record_batch(BTreeMap::from([(
                    "r".to_owned(),
                    batch.iter().map(as_event).collect(),
                )]))
                .expect("integer points are accepted");
        }
        assert_eq!(
            cut_otherwise.observation_time(),
            system.observation_time(),
            "another cut into batches: the system observation time"
        );
    });
    assert!(
        tied * 2 > property_cases(),
        "most batches share instants: {tied} did"
    );
}

/// A random system for trees to read: two point members of small numbers
/// and two timelines, each observed over a random observation time, with what
/// the oracle knows of the timelines. The point members only widen the
/// observation time the members share.
struct World {
    system: StreamSystem,
    states: [Knowledge; 2],
}

const POINT_KEYS: [&str; 2] = ["p", "q"];
const STATE_KEYS: [&str; 2] = ["s", "t"];

fn world(random: &mut Random) -> World {
    let mut system = StreamSystem::batch();
    for id in POINT_KEYS {
        let drawn = random.below(SPAN_COUNT + 1);
        let events = (0..drawn)
            .map(|_| TimePointEvent::new(random.between(0, DOMAIN_END), random.between(0, 4)))
            .collect();
        let sequence = TimePointSequence::<i64>::from_events(id, events)
            .with_observed_over(observation_time(random));
        system.insert_stream(sequence).unwrap();
    }
    let states = STATE_KEYS.map(|id| {
        let (timeline, knowledge) = observed_timeline(random, id);
        system.insert_stream(timeline).unwrap();
        knowledge
    });

    // Every member shares the system's observation time, the hull of the
    // drawn ones, and widening it adds no active instant.
    let observed = observed_instants(system.observation_time());
    let states = states.map(|knowledge| Knowledge::new(observed.clone(), &knowledge.active));

    World { system, states }
}

/// The instants a transform in a [`Tree`] reads: far wider than the instants
/// checked and the windows of nested transforms, and narrow enough that no
/// bound moved by a transform leaves the timestamp range.
const REACH: Range<i64> = (DOMAIN_START - 1000)..(DOMAIN_END + 1000);

/// A tree of the sequence operations a timeline is derived by, its leaves
/// the timelines of a system labelled with the key they hold.
#[derive(Debug, Clone)]
enum Tree {
    Leaf(&'static str),
    Complement(Box<Tree>),
    /// The inner timeline sliced to [`REACH`], then transformed.
    Transform(Box<Tree>, i64, i64),
    /// Empty, active and observed everywhere.
    Intersection(Vec<Tree>),
    /// Empty, active nowhere and observed everywhere.
    Union(Vec<Tree>),
}

impl Tree {
    /// The timeline the tree derives from the timelines of `system`.
    fn evaluate(&self, system: &StreamSystem) -> TimeIntervalSequence {
        match self {
            Self::Leaf(key) => system
                .intervals(key)
                .expect("a tree reads only timelines of its system")
                .clone(),
            Self::Complement(inner) => inner.evaluate(system).complement(),
            Self::Transform(inner, alpha, beta) => inner
                .evaluate(system)
                .slice(REACH)
                .transform(*alpha, *beta)
                .expect("a small transform of a timeline inside REACH stays in the range"),
            Self::Intersection(parts) => match parts.split_first() {
                None => TimeIntervalSequence::from_spans("⊤", vec![span(i64::MIN, i64::MAX)])
                    .with_observation_time(ObservationTime::everything()),
                Some((first, rest)) => rest.iter().fold(first.evaluate(system), |all, next| {
                    all.intersection(&next.evaluate(system))
                }),
            },
            Self::Union(parts) => match parts.split_first() {
                None => TimeIntervalSequence::new("⊥")
                    .with_observation_time(ObservationTime::everything()),
                Some((first, rest)) => rest.iter().fold(first.evaluate(system), |all, next| {
                    all.union(&next.evaluate(system))
                }),
            },
        }
    }
}

/// A random tree of at most `depth` levels above its leaves, the world's
/// timelines, and what the oracle knows of the timeline it derives.
fn tree(random: &mut Random, world: &World, depth: u32) -> (Tree, Knowledge) {
    if depth == 0 || random.chance(1, 3) {
        let index = random.below(2) as usize;
        return (Tree::Leaf(STATE_KEYS[index]), world.states[index].clone());
    }

    match random.below(4) {
        0 => {
            let (inner, known) = tree(random, world, depth - 1);
            (Tree::Complement(Box::new(inner)), known.complement())
        }
        1 => {
            let (alpha, beta) = (random.between(-3, 4), random.between(-3, 4));
            let (inner, known) = tree(random, world, depth - 1);
            (
                Tree::Transform(Box::new(inner), alpha, beta),
                known.transform(alpha, beta),
            )
        }
        choice => {
            // Now and then no part: an empty intersection is active
            // everywhere and an empty union nowhere, both known everywhere.
            let count = if random.chance(1, 4) {
                0
            } else {
                random.between(2, 4)
            };
            let (trees, known): (Vec<Tree>, Vec<Knowledge>) =
                (0..count).map(|_| tree(random, world, depth - 1)).unzip();
            if choice == 2 {
                let everything = Knowledge::from_states(|_| Truth::Active);
                let combined = known
                    .iter()
                    .fold(everything, |all, next| all.intersection(next));
                (Tree::Intersection(trees), combined)
            } else {
                let nothing = Knowledge::from_states(|_| Truth::Inactive);
                let combined = known.iter().fold(nothing, |all, next| all.union(next));
                (Tree::Union(trees), combined)
            }
        }
    }
}

#[test]
fn random_operation_trees_match_the_three_valued_oracle() {
    for_each_seed(property_cases(), |random, _| {
        let world = world(random);
        let (tree, expected) = tree(random, &world, 3);
        let timeline = tree.evaluate(&world.system);

        // Far enough inside the range the oracle knows that the windows of
        // nested transforms never reach past it.
        for instant in (DOMAIN_START - 8)..(DOMAIN_END + 8) {
            let state = expected.state(instant);
            assert_eq!(
                timeline.is_observed(instant),
                state != Truth::Unknown,
                "is_observed({instant}), {tree:?}"
            );
            assert_eq!(
                timeline.contains(instant),
                state == Truth::Active,
                "contains({instant}), {tree:?}"
            );
        }
    });
}

#[test]
fn starts_and_ends_match_the_spans_inserted_and_an_open_span_is_known_up_to_the_observation_time() {
    for_each_seed(property_cases(), |random, _| {
        let observed_over = observation_time(random);
        // Some start where the span before ends, re-opening it.
        let pieces = spans_in_time_order(random, SPAN_COUNT);
        let leave_open = !pieces.is_empty() && random.chance(1, 2);

        // What each start and end tells: a start, its own instant; an end,
        // the span it closes, inserted whole.
        let mut fed = TimeIntervalSequence::new("a").with_observed_over(observed_over);
        let mut observed = observed_instants(observed_over);
        let mut closed = Vec::new();
        for (index, &(start, end)) in pieces.iter().enumerate() {
            fed.start_at(start).unwrap();
            // A start is evidence of its own instant.
            observed = observed.hull(&InstantSet::from_spans(&[span(start, start + 1)]));
            if leave_open && index + 1 == pieces.len() {
                break;
            }
            fed.end_at(end).unwrap();
            closed.push(span(start, end));
            observed = observed.hull(&InstantSet::from_spans(&[span(start, end)]));
        }
        let ended = InstantSet::from_spans(&closed);

        if !leave_open {
            assert!(!fed.is_open());
            assert_knows(&fed, &Knowledge::new(observed, &ended), "closed");
            let mut inserted =
                TimeIntervalSequence::new("a").with_observed_over(fed.observation_time());
            inserted.extend(closed);
            assert_eq!(fed, inserted);
            return;
        }

        // Open from `start`: active over the observed instants from it on, and
        // unknown after them.
        let (start, _) = pieces[pieces.len() - 1];
        let active = ended.union(&InstantSet::from_spans(&[span(start, DOMAIN_END + 40)]));
        let knowledge = Knowledge::new(observed.clone(), &active);
        // A span it re-opened reads as one span with it, and with the spans
        // before that touch it in turn.
        let opened_from = closed
            .iter()
            .rev()
            .try_fold(start, |from, piece| {
                if piece.end() == from {
                    Ok(piece.start())
                } else {
                    Err(from)
                }
            })
            .unwrap_or_else(|from| from);
        assert_eq!(fed.open_start(), Some(opened_from));
        assert_knows(&fed, &knowledge, "open");
        assert_knows(&fed.complement(), &knowledge.complement(), "complement");
        assert!(!fed.complement().is_open());

        // An end at or before the instant it was opened is refused, even inside
        // the span it re-opened.
        let early = random.between(DOMAIN_START - 4, start + 1);
        let before = fed.clone();
        assert_eq!(
            fed.end_at(early),
            Err(IntervalError::NoOpenSpan { end: early })
        );
        assert_eq!(fed, before);

        // Closing it, even past the observation time, records the span inserted whole.
        let end = start + random.between(1, 40);
        fed.end_at(end).unwrap();
        let whole = span(start, end.min(CHECK_END));
        let observed = observed.hull(&InstantSet::from_spans(&[whole]));
        let active = ended.union(&InstantSet::from_spans(&[whole]));
        assert!(!fed.is_open());
        assert_knows(&fed, &Knowledge::new(observed, &active), "ended");
    });
}

#[test]
fn extend_is_inserting_one_by_one_the_spans_insert_accepts() {
    for_each_seed(property_cases(), |random, _| {
        let mut timeline = TimeIntervalSequence::from_spans("a", spans(random, SPAN_COUNT))
            .with_observed_over(observation_time(random));
        // Open two times in three, at or after the end of the last span.
        let open = random.chance(2, 3).then(|| {
            let after = timeline.last().map_or(DOMAIN_START, |last| last.end());
            let at = after + random.between(0, 8);
            timeline.start_at(at).unwrap();
            at
        });

        let fed = spans(random, SPAN_COUNT);
        let mut extended = timeline.clone();
        extended.extend(fed.clone());

        let mut inserted = timeline.clone();
        for each in fed {
            match inserted.insert(each) {
                Ok(()) => {}
                Err(
                    IntervalError::AfterOpenSpan { .. } | IntervalError::StartBeforeLastEnd { .. },
                ) => {
                    assert!(timeline.is_open(), "only an open timeline refuses a span");
                }
                Err(other) => panic!("an unexpected refusal: {other}"),
            }
        }
        assert_eq!(extended, inserted);

        // Ending both alike keeps them equal: what was skipped is not known.
        if let Some(at) = open {
            let end = at + random.between(1, 40);
            extended.end_at(end).unwrap();
            inserted.end_at(end).unwrap();
            assert_eq!(extended, inserted);
        }
    });
}

/// The timelines the closing property reads.
const ONGOING_KEYS: [&str; 3] = ["a", "b", "c"];

/// Closed spans, all of them starting before `common`.
fn spans_before(random: &mut Random, common: i64) -> Vec<TimeIntervalEvent<()>> {
    spans(random, SPAN_COUNT)
        .into_iter()
        .filter_map(|drawn| drawn.intersection(&span(i64::MIN, common)))
        .collect()
}

/// An observation time from a random instant at or before `common` to `end`.
fn observed_until(random: &mut Random, common: i64, end: i64) -> ObservationTime {
    let start = if random.chance(1, 4) {
        i64::MIN
    } else {
        random.between(common - 12, common + 1)
    };
    ObservationTime::new(start, end).unwrap()
}

/// A timeline for the closing property, and the instant its span was opened
/// if it is open. Every closed span starts before `common`.
///
/// Open always when `all_open`, two times in three otherwise: observed from
/// `common` to `horizon`,
/// opened at or after `common`, at the end of the last span one time in two,
/// and one time in two with a span inserted up to the open instant, merging
/// into the open span.
/// Closed otherwise, with what it says from `horizon` on already its last
/// word: observed to the end of time, inactive or active.
fn ongoing_input(
    random: &mut Random,
    id: &str,
    common: i64,
    horizon: i64,
    all_open: bool,
) -> (TimeIntervalSequence, Option<i64>) {
    let closed = spans_before(random, common);
    if all_open || random.chance(2, 3) {
        let mut timeline = TimeIntervalSequence::from_spans(id, closed)
            .with_observation_time(observed_until(random, common, horizon));
        let last_end = timeline
            .last()
            .map_or(common, |last| last.end().max(common));
        let at = if random.chance(1, 2) {
            last_end
        } else {
            random.between(last_end, horizon)
        };
        timeline.start_at(at).unwrap();
        if random.chance(1, 2) {
            let touching = span(random.between(common - 8, common), at);
            timeline.insert(touching).unwrap();
        }
        return (timeline, Some(at));
    }
    let mut timeline = TimeIntervalSequence::from_spans(id, closed)
        .with_observation_time(observed_until(random, common, i64::MAX));
    if random.chance(1, 2) {
        timeline
            .insert(span(random.between(common - 10, common), i64::MAX))
            .unwrap();
    }
    (timeline, None)
}

/// A random tree of intersections and unions over the ongoing inputs,
/// complemented at the leaves only, and whether it holds a complement.
fn ongoing_tree(random: &mut Random, depth: u32) -> (Tree, bool) {
    if depth == 0 || random.chance(1, 3) {
        let leaf = Tree::Leaf(ONGOING_KEYS[random.below(3) as usize]);
        return if random.chance(1, 6) {
            (Tree::Complement(Box::new(leaf)), true)
        } else {
            (leaf, false)
        };
    }
    let count = random.between(2, 4);
    let (parts, negated): (Vec<Tree>, Vec<bool>) =
        (0..count).map(|_| ongoing_tree(random, depth - 1)).unzip();
    let negated = negated.contains(&true);
    if random.chance(1, 2) {
        (Tree::Intersection(parts), negated)
    } else {
        (Tree::Union(parts), negated)
    }
}

/// Closing every open input at `end` then evaluating against evaluating then
/// closing the result at `end`.
///
/// The precondition, without which closing an input reveals instants that no
/// open span of the result can say: every open input is observed from a
/// common instant to a common end and opened after that instant, every closed
/// input is observed to the end of time, and every closed span starts before
/// the common instant, so what each input says from the common end on is
/// already its last word. Complements sit at the leaves.
///
/// Past the common end, the spans agree, and what the result knows the closed
/// evaluation knows too; with no complement and an open result the timelines are
/// equal. A closed result is not ended, so it does not grow its observation time as
/// the closed inputs do. Before it, closing removes rather than reveals: the
/// spans agree, and a complemented open input changes them, so only trees
/// without complement are compared there. A result opened after `end` refuses
/// the end, as documented.
#[test]
fn closing_the_open_inputs_then_evaluating_is_closing_the_result() {
    let mut bounded = 0;
    for_each_seed(property_cases(), |random, _| {
        let common = random.between(DOMAIN_START, DOMAIN_END);
        let horizon = random.between(common + 1, DOMAIN_END + 1);
        // A closed input is observed to the end of time, and so is every
        // input once the system shares its observation time: half the seeds
        // draw only open inputs, so that the common end is `horizon` and the
        // ends past it are checked.
        let all_open = random.chance(1, 2);
        let inputs = ONGOING_KEYS.map(|id| ongoing_input(random, id, common, horizon, all_open));
        let (tree, negated) = ongoing_tree(random, 3);
        let latest = inputs
            .iter()
            .filter_map(|(_, opened)| *opened)
            .max()
            .unwrap_or(common);
        let mut system = StreamSystem::batch();
        for (input, _) in &inputs {
            system.insert_stream(input.clone()).unwrap();
        }
        // The inputs as the system holds them, sharing its observation time:
        // to the end of time when one is closed, so its common end is then
        // the end of time.
        let inputs = inputs.map(|(input, opened)| {
            let shared = system.intervals(input.label()).unwrap().clone();
            (shared, opened)
        });
        let common_end = system
            .observation_time()
            .map_or(horizon, |observed| observed.end());
        if common_end < i64::MAX {
            bounded += 1;
        }
        let result = tree.evaluate(&system);

        // Two ends inside the observation times where there is room, and two past them.
        let inside = (latest + 1 < horizon).then(|| random.between(latest + 1, horizon));
        let inside_again = (latest + 1 < horizon).then(|| random.between(latest + 1, horizon));
        let past = random.between(horizon.max(latest + 1), horizon + 20);
        let past_again = random.between(horizon.max(latest + 1), horizon + 20);
        for end in [inside, inside_again, Some(past), Some(past_again)]
            .into_iter()
            .flatten()
        {
            check_closing(&tree, negated, &inputs, &result, end, common_end);
        }
    });
    assert!(
        bounded * 5 > property_cases() * 2,
        "the ends past a bounded common end are checked often: {bounded} seeds did"
    );
}

/// One end of the closing property.
fn check_closing(
    tree: &Tree,
    negated: bool,
    inputs: &[(TimeIntervalSequence, Option<i64>)],
    result: &TimeIntervalSequence,
    end: i64,
    horizon: i64,
) {
    let mut closed_system = StreamSystem::batch();
    for (input, _) in inputs {
        let mut closed = input.clone();
        if closed.is_open() {
            closed.end_at(end).unwrap();
        }
        closed_system.insert_stream(closed).unwrap();
    }
    let evaluated_closed = tree.evaluate(&closed_system);
    assert!(!evaluated_closed.is_open(), "{tree:?}");

    let mut closed_result = result.clone();
    if closed_result.is_open() && closed_result.end_at(end).is_err() {
        // Opened after `end`: refused, and left as it was, and what is known
        // before it opened is what closing the inputs gives.
        assert_eq!(&closed_result, result, "{tree:?}");
        let opened = result.open_start().expect("only an open result refuses");
        assert!(
            evaluated_closed
                .slice(..opened)
                .covers_same(&result.slice(..opened)),
            "{tree:?}, ended at {end} before {opened}"
        );
        return;
    }
    if end < horizon && negated {
        return;
    }

    // A closed result has no end to grow its observation time with, where the inputs
    // do: the two agree over the result's observation time.
    let mut seen = evaluated_closed.clone();
    if !result.is_open() {
        seen.narrow_to(closed_result.observation_time());
    }
    assert!(
        seen.covers_same(&closed_result),
        "{tree:?}, ended at {end}: {:?} vs {:?}",
        bounds(&seen),
        bounds(&closed_result)
    );
    if end < horizon {
        return;
    }
    if negated || !result.is_open() {
        for instant in (DOMAIN_START - 30)..(DOMAIN_END + 30) {
            if closed_result.is_observed(instant) {
                assert!(
                    evaluated_closed.is_observed(instant),
                    "{tree:?} at {instant}"
                );
            }
        }
    } else {
        assert_eq!(evaluated_closed, closed_result, "{tree:?}");
    }
}

/// The closed fallback, which the closing property's precondition never
/// reaches: a union with an open timeline is closed exactly when the other
/// operand's spans from the open instant on are more than one block from it,
/// since an end would cut them off, or when the shared observation time ends
/// at or before that instant.
#[test]
fn a_union_is_closed_where_an_end_would_cut_off_the_other_operand() {
    for_each_seed(property_cases(), |random, _| {
        let opened = random.between(DOMAIN_START, DOMAIN_END);
        let mut a = TimeIntervalSequence::new("a")
            .with_observation_time(ObservationTime::new(DOMAIN_START, DOMAIN_END).unwrap());
        a.start_at(opened).unwrap();
        let c = TimeIntervalSequence::from_spans("c", spans(random, SPAN_COUNT))
            .with_observed_over(observation_time(random));

        // The result is open from the open instant, moved to the start of the
        // shared observation time when that is later, and closed when nothing
        // observed is left from it on.
        let since = c
            .observation_time()
            .filter(|observed| opened < observed.end().min(DOMAIN_END))
            .map(|observed| opened.max(observed.start()));
        let kept = since.is_some_and(|since| {
            let after: Vec<(i64, i64)> = bounds(&c)
                .into_iter()
                .filter(|&(_, end)| end > since)
                .map(|(start, end)| (start.max(since), end))
                .collect();
            match after.as_slice() {
                [] => true,
                [(start, _)] => *start == since,
                _ => false,
            }
        });

        let union = a.union(&c);
        assert_eq!(union.is_open(), kept, "{:?} opened at {opened}", bounds(&c));
        if let Some(since) = since.filter(|_| kept) {
            // Closing it keeps what `c` covers after the open instant, where
            // `c` is observed: the end grows the result's observation time past it.
            let end = random.between(since + 1, DOMAIN_END + 1);
            let mut ended = union.clone();
            ended.end_at(end).unwrap();
            ended.narrow_to(c.observation_time());
            let mut a_ended = a.clone();
            a_ended.end_at(end).unwrap();
            assert!(ended.covers_same(&a_ended.union(&c)), "ended at {end}");
        }
    });
}

// The ends of the timestamp range. The oracles above know a bounded stretch
// around the domain only, so these properties draw the domain inside a
// `Window` at `i64::MIN` or at `i64::MAX`, check results in offsets against
// the instant-set oracle, and place the expected bounds in the range.

/// A random timeline inside `window`, observed always, and the oracle of its
/// instants in offsets.
fn timeline_at(
    random: &mut Random,
    window: Window,
    label: &str,
) -> (TimeIntervalSequence, Vec<TimeIntervalEvent<()>>) {
    let offsets = window.offset_spans(random, SPAN_COUNT);
    let timeline = TimeIntervalSequence::from_spans(label, window.placed(&offsets))
        .with_observation_time(ObservationTime::everything());
    (timeline, offsets)
}

#[test]
fn set_operations_at_the_ends_of_the_range_match_the_oracle_in_a_window() {
    for_each_seed(property_cases(), |random, _| {
        let window = Window::draw(random);
        let (a, a_offsets) = timeline_at(random, window, "a");
        let (b, b_offsets) = timeline_at(random, window, "b");
        let (left, right) = (
            InstantSet::from_spans(&a_offsets),
            InstantSet::from_spans(&b_offsets),
        );

        assert_eq!(bounds(&a), window.bounds(&left.to_spans()), "{window:?}");
        assert_eq!(a.active_duration(), left.len());
        for offset in (DOMAIN_START - 4)..(DOMAIN_END + 4) {
            if let Some(instant) = window.place(offset, 0) {
                assert_eq!(a.contains(instant), left.contains(offset), "{instant}");
            }
        }
        assert!(!a.contains(i64::MAX), "no span covers the instant i64::MAX");

        let cases = [
            (a.union(&b), left.union(&right)),
            (a.intersection(&b), left.intersection(&right)),
            (a.difference(&b), left.difference(&right)),
            (
                a.symmetric_difference(&b),
                left.symmetric_difference(&right),
            ),
        ];
        for (result, expected) in cases {
            assert_eq!(
                bounds(&result),
                window.bounds(&expected.to_spans()),
                "{window:?}"
            );
            assert_eq!(result.active_duration(), expected.len());
        }
    });
}

#[test]
fn the_complement_over_everything_reaches_both_ends_of_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let window = Window::draw(random);
        let (timeline, offsets) = timeline_at(random, window, "a");
        assert_eq!(
            timeline.observation_time(),
            Some(ObservationTime::everything())
        );

        // One instant past the window on each side stands for the rest of the
        // range, except on the side where the window already reaches it.
        let (first, past) = match window {
            Window::AtStart => (DOMAIN_START, DOMAIN_END + 1),
            Window::AtEnd => (DOMAIN_START - 1, DOMAIN_END),
        };
        let whole = InstantSet::from_spans(&[span(first, past)]);
        let expected: Vec<(i64, i64)> = whole
            .difference(&InstantSet::from_spans(&offsets))
            .to_spans()
            .into_iter()
            .map(|(start, end)| {
                let start = if start == first {
                    i64::MIN
                } else {
                    window.place(start, 0).expect("inside the window")
                };
                let end = if end == past {
                    i64::MAX
                } else {
                    window.place(end, 0).expect("inside the window")
                };
                (start, end)
            })
            .collect();

        let complement = timeline.complement();
        assert_eq!(bounds(&complement), expected, "{window:?}");
        assert_eq!(
            complement.observation_time(),
            Some(ObservationTime::everything())
        );
        assert_eq!(
            complement.active_duration() + timeline.active_duration(),
            u64::MAX,
            "together they cover every instant from i64::MIN to i64::MAX - 1"
        );
        assert_eq!(bounds(&complement.complement()), bounds(&timeline));
    });
}

/// A shift that moves the window: near its limit of the range three times in
/// four, so that it crosses the limit about as often as not, otherwise
/// anywhere a shift can be drawn without the small part pushing it out of
/// `i64`.
fn window_shift(random: &mut Random) -> i64 {
    if random.chance(3, 4) {
        random.between(-2 * DOMAIN_END, 2 * DOMAIN_END)
    } else {
        random.between(i64::MIN + 16, i64::MAX - 16)
    }
}

#[test]
fn transform_overflows_exactly_when_a_shifted_bound_leaves_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let window = Window::draw(random);
        let (timeline, offsets) = timeline_at(random, window, "a");
        let shift = window_shift(random);
        let (small_alpha, small_beta) = (random.between(-8, 9), random.between(-8, 9));
        let (alpha, beta) = (shift + small_alpha, shift + small_beta);

        // Every stored bound is shifted, those of spans that narrow away
        // included, starts by `alpha` and ends by `beta`, in time order: the
        // first one to leave the range is the one reported.
        let runs = InstantSet::from_spans(&offsets);
        let overflow = runs.to_spans().into_iter().find_map(|(start, end)| {
            let bound = |offset| window.place(offset, 0).expect("inside the window");
            if window.place(start, alpha).is_none() {
                Some(IntervalError::BoundOverflow {
                    bound: bound(start),
                    shift: alpha,
                })
            } else if window.place(end, beta).is_none() {
                Some(IntervalError::BoundOverflow {
                    bound: bound(end),
                    shift: beta,
                })
            } else {
                None
            }
        });

        let context = format!("{window:?}, alpha {alpha}, beta {beta}");
        match (timeline.transform(alpha, beta), overflow) {
            (Err(error), Some(expected)) => assert_eq!(error, expected, "{context}"),
            (Ok(transformed), None) => {
                // Every bound stayed in the range, so the transform is the
                // small one, translated by the common part of the shifts.
                let expected: Vec<(i64, i64)> = runs
                    .transform(small_alpha, small_beta)
                    .to_spans()
                    .into_iter()
                    .map(|(start, end)| {
                        let place = |offset| window.place(offset, shift).expect("in the range");
                        (place(start), place(end))
                    })
                    .collect();
                assert_eq!(bounds(&transformed), expected, "{context}");
            }
            (result, expected) => panic!("{context}: got {result:?}, expected {expected:?}"),
        }
    });
}

#[test]
fn a_transform_in_an_expression_saturates_at_the_ends_of_the_range() {
    for_each_seed(property_cases(), |random, _| {
        let window = Window::draw(random);
        let (timeline, offsets) = timeline_at(random, window, "a");
        let shift = window_shift(random);
        let (small_alpha, small_beta) = (random.between(-8, 9), random.between(-8, 9));
        let (alpha, beta) = (shift + small_alpha, shift + small_beta);

        let mut system = StreamSystem::batch();
        system.insert_stream(timeline).unwrap();
        let expression = Expression::leaf("a").transform(alpha, beta);
        let shifted = system
            .evaluate(&expression)
            .expect("the expression reads the one closed timeline of the system")
            .as_time_interval()
            .expect("a transform derives a timeline")
            .clone();

        // A bound at a limit of the range means "without end", so it stays;
        // the oracle computes the transform exactly and the range clamps it.
        let expected = window.saturated(
            &window
                .without_end(&offsets)
                .transform(small_alpha, small_beta)
                .to_spans(),
            shift,
        );
        assert_eq!(
            bounds(&shifted),
            expected,
            "{window:?}, alpha {alpha}, beta {beta}"
        );
        assert_eq!(
            shifted.observation_time(),
            Some(ObservationTime::everything())
        );
    });
}

/// The instants a stream holds data at: its spans, and a point stamped `t` as
/// `[t, t + 1)`, but for a point at `i64::MAX`, which no observation time
/// covers.
fn data_of(stream: &Sequence) -> Vec<(i64, i64)> {
    let instants = |timestamps: Vec<i64>| {
        timestamps
            .into_iter()
            .filter(|&timestamp| timestamp < i64::MAX)
            .map(|timestamp| (timestamp, timestamp + 1))
            .collect()
    };
    if let Some(timeline) = stream.as_time_interval() {
        bounds(timeline)
    } else if let Some(points) = stream.as_time_point::<i64>() {
        instants(points.iter().map(TimePointEvent::timestamp).collect())
    } else if let Some(points) = stream.as_time_point::<String>() {
        instants(points.iter().map(TimePointEvent::timestamp).collect())
    } else {
        unreachable!("the generator makes integers, texts and timelines")
    }
}

/// Every stream observed over the system's observation time, which covers its
/// data.
fn assert_shares_its_observation_time(system: &StreamSystem, step: &str) {
    let shared = system.observation_time();
    for label in system.labels() {
        let stream = system.get(label).unwrap();
        assert_eq!(stream.observation_time(), shared, "{step}: `{label}`");
        for (start, end) in data_of(stream) {
            assert!(
                shared.is_some_and(|observed| observed.start() <= start && end <= observed.end()),
                "{step}: `{label}` holds [{start}, {end}) outside {shared:?}"
            );
        }
    }
}

/// An observation time around the system's, wider or narrower at either end,
/// or a random one when the system has none.
fn around(random: &mut Random, current: Option<ObservationTime>) -> Option<ObservationTime> {
    let Some(current) = current else {
        return observation_time(random);
    };
    let move_by = |random: &mut Random, bound: i64| {
        if bound == i64::MIN || bound == i64::MAX {
            bound
        } else {
            bound + random.between(-6, 7)
        }
    };
    let start = move_by(random, current.start());
    let end = move_by(random, current.end());
    ObservationTime::new(start, end).ok()
}

#[test]
fn every_stream_shares_the_observation_time_of_its_system() {
    for_each_seed(property_cases(), |random, _| {
        let drawn = streams::stream(random);
        let mut updates = streams::updates(random, &drawn).into_iter();
        let mut system = streams::empty_streams();
        let mut inserted = 0;
        assert_shares_its_observation_time(&system, "empty");

        for _ in 0..random.between(4, 16) {
            let before = system.clone();
            let step = match random.below(7) {
                0 | 1 => {
                    let Some((batch, _)) = updates.next() else {
                        continue;
                    };
                    // Refused after an open span the batch comes before.
                    if system.record_batch(batch).is_err() {
                        assert_eq!(system, before);
                    }
                    "record"
                }
                2 => {
                    // An open span, refused when it starts before what `s` holds.
                    let start = random.between(DOMAIN_START, DOMAIN_END);
                    let event = Event::Interval { start, end: None };
                    if system.record_stream_event("s", event).is_err() {
                        assert_eq!(system, before);
                    }
                    "open"
                }
                3 => {
                    inserted += 1;
                    let label = format!("inserted {inserted}");
                    let observed_over = observation_time(random);
                    if random.chance(1, 2) {
                        let timeline = TimeIntervalSequence::from_spans(label, spans(random, 4))
                            .with_observed_over(observed_over);
                        system.insert_stream(timeline).unwrap();
                    } else {
                        let points = TimePointSequence::from_events(
                            label,
                            point_events(random, 4)
                                .into_iter()
                                .map(|event| TimePointEvent::new(event.timestamp(), 0_i64))
                                .collect(),
                        )
                        .with_observed_over(observed_over);
                        system.insert_stream(points).unwrap();
                    }
                    "insert"
                }
                4 => {
                    let Some(requested) = around(random, system.observation_time()) else {
                        continue;
                    };
                    let covers = before.observation_time().is_none_or(|current| {
                        requested.start() <= current.start() && current.end() <= requested.end()
                    });
                    match system.set_observation_time(requested) {
                        Ok(()) => {
                            assert!(covers);
                            assert_eq!(system.observation_time(), Some(requested));
                        }
                        Err(_) => {
                            assert!(!covers);
                            assert_eq!(system, before);
                        }
                    }
                    "set"
                }
                5 => {
                    let Some(window) = around(random, system.observation_time()) else {
                        continue;
                    };
                    system.observe(&window).unwrap();
                    "observe"
                }
                _ => {
                    let start = random.between(DOMAIN_START - 5, DOMAIN_END + 5);
                    let end = random.between(DOMAIN_START - 5, DOMAIN_END + 5);
                    system = system.slice(start..end);
                    "slice"
                }
            };
            assert_shares_its_observation_time(&system, step);
        }
    });
}

/// An open timeline is observed over its open span, whatever the operations
/// that built it: narrowing, setting the observation time, and the set
/// operations with another timeline, open or closed.
#[test]
fn an_open_timeline_is_observed_over_its_open_instant() {
    let mut stayed_open = 0;
    for_each_seed(property_cases(), |random, _| {
        let mut timeline = maybe_open_timeline(random, "a");
        assert_open_span_observed(&timeline, "drawn");
        for step in 0..6 {
            let other = maybe_open_timeline(random, "b");
            let before = timeline.clone();
            timeline = match random.below(8) {
                0 => {
                    let mut observed = timeline;
                    if let Some(over) = observation_time(random) {
                        observed.observe(&over);
                    }
                    observed
                }
                1 => {
                    let (from, to) = (instants(random), instants(random));
                    timeline.slice(from..to)
                }
                2 => {
                    let from = instants(random);
                    timeline.slice(from..)
                }
                3 => match observation_time(random) {
                    Some(over) => timeline.with_observation_time(over),
                    None => timeline,
                },
                4 => timeline.union(&other),
                5 => timeline.intersection(&other),
                6 => timeline.difference(&other),
                _ => timeline.symmetric_difference(&other),
            };
            let context = format!(
                "step {step}: {:?} from {:?}",
                bounds(&timeline),
                bounds(&before)
            );
            assert_open_span_observed(&timeline, &context);
            stayed_open += u64::from(timeline.is_open());
        }
    });
    assert!(
        stayed_open * 4 > property_cases(),
        "some results stay open: {stayed_open} did"
    );
}

// Expressions over points and intervals against the brute-force oracle

/// The depth of the random trees over points and intervals.
const MIXED_DEPTH: u64 = 4;

/// Whether `expression` holds a node of `operator`.
fn holds_operator(expression: &Expression, operator: &dyn Fn(&Operator) -> bool) -> bool {
    match expression {
        Expression::Apply {
            operator: node,
            arguments,
        } => {
            operator(node)
                || arguments
                    .iter()
                    .any(|argument| holds_operator(argument, operator))
        }
        _ => false,
    }
}

/// Random trees of the singleton case, of intervals and of points, over
/// intervals and the points of one sequence with one value per instant and
/// no `shift` under a `∧` or `∨` of points, give at the events layer what
/// the oracle gives; between them they hold point leaves, value operators,
/// set operators over points and `state_active_between`.
#[test]
fn random_trees_over_points_and_intervals_agree_with_the_oracle() {
    let oracle = Oracle::for_depth(MIXED_DEPTH);
    let (mut value, mut set, mut between) = (0, 0, 0);
    for_each_seed(property_cases(), |random, seed| {
        let points = singleton_points(random, 10);
        let leaves = Leaves::random(random, &INTERVAL_NAMES, points);
        let bindings = leaves.events();
        let trees = [
            mixed_tree(
                random,
                MIXED_DEPTH,
                &INTERVAL_NAMES,
                PointShifts::OutsideSetOperators,
            ),
            point_tree(random, MIXED_DEPTH, PointShifts::OutsideSetOperators),
        ];
        for tree in trees {
            value += u64::from(holds_operator(&tree, &|operator| {
                matches!(
                    operator,
                    Operator::Equals { .. } | Operator::Less { .. } | Operator::Greater { .. }
                )
            }));
            between += u64::from(holds_operator(&tree, &|operator| {
                *operator == Operator::StateActiveBetween
            }));
            let expected = oracle.evaluate(&tree, &leaves).unwrap_or_else(|several| {
                panic!("seed {seed}: {tree} is in the singleton case: {several:?}")
            });
            set += u64::from(
                matches!(expected, expressions::OracleValue::Points(_))
                    && holds_operator(&tree, &|operator| {
                        matches!(operator, Operator::And | Operator::Or)
                    }),
            );
            let result = tree
                .evaluate(&bindings)
                .unwrap_or_else(|error| panic!("seed {seed}: {tree}: {error}"));
            assert_eq!(result, oracle.expected(&expected), "seed {seed}: {tree}");
        }
    });
    for (count, what) in [
        (value, "a value operator"),
        (set, "a set operator over points"),
        (between, "state_active_between"),
    ] {
        assert!(
            count * 4 > property_cases(),
            "some trees hold {what}: {count} did"
        );
    }
}

/// `sequence`, a result of the sequences engine over [`Leaves`], as the
/// events engine gives it.
fn as_event_list(sequence: &Sequence) -> EventList {
    match sequence.as_time_interval() {
        Some(intervals) => EventList::Intervals(intervals.as_slice().to_vec()),
        None => EventList::Points {
            dtype: DType::Integer,
            points: sequence
                .as_time_point::<i64>()
                .expect("the points of the leaves are integers")
                .iter()
                .map(|point| point.map(Value::from))
                .collect(),
        },
    }
}

/// Outside the singleton case (two values at one instant, a `shift` under a
/// `∧` or `∨` of points), a tree gives, over events and over sequences, what
/// the oracle gives where every instant of a set operator over points has one
/// value, and `EvaluationError::SeveralValues` for the operator at the
/// instant the oracle finds, the same on both engines, never a wrong result,
/// where one has several.
#[test]
fn random_trees_outside_the_singleton_case_report_several_values() {
    let oracle = Oracle::for_depth(MIXED_DEPTH);
    let (mut agreed, mut refused) = (0, 0);
    for_each_seed(property_cases(), |random, seed| {
        let points = if random.chance(1, 2) {
            any_points(random, 16)
        } else {
            singleton_points(random, 16)
        };
        let leaves = Leaves::random(random, &INTERVAL_NAMES, points);
        let bindings = leaves.events();
        let sequences = leaves.sequences();
        let over_sequences =
            SequenceBindings::new(&sequences).expect("the leaves have different names");
        // A set operator over a tree and a shifted tree meets two values
        // often, the random trees now and then.
        let operator = if random.chance(1, 2) {
            Operator::And
        } else {
            Operator::Or
        };
        let shifted = Expression::apply(
            operator,
            vec![
                point_tree(random, 2, PointShifts::Anywhere),
                point_tree(random, 2, PointShifts::Anywhere).shift(random.between(-2, 3)),
            ],
        );
        let trees = [
            mixed_tree(random, MIXED_DEPTH, &INTERVAL_NAMES, PointShifts::Anywhere),
            point_tree(random, MIXED_DEPTH, PointShifts::Anywhere),
            shifted,
        ];
        for tree in trees {
            let from_sequences = tree.evaluate(&over_sequences);
            match (oracle.evaluate(&tree, &leaves), tree.evaluate(&bindings)) {
                (Ok(expected), Ok(result)) => {
                    agreed += 1;
                    assert_eq!(result, oracle.expected(&expected), "seed {seed}: {tree}");
                    let from_sequences = from_sequences.unwrap_or_else(|error| {
                        panic!("seed {seed}: {tree}: the sequences engine gives {error:?}")
                    });
                    assert_eq!(
                        as_event_list(&from_sequences),
                        result,
                        "seed {seed}: {tree}"
                    );
                }
                (
                    Err(expected),
                    Err(EvaluationError::SeveralValues {
                        operator,
                        timestamp,
                    }),
                ) => {
                    refused += 1;
                    assert!(
                        matches!(operator, Operator::And | Operator::Or),
                        "seed {seed}: {tree}: {operator:?}"
                    );
                    assert_eq!(timestamp, expected.timestamp, "seed {seed}: {tree}");
                    assert_eq!(
                        from_sequences.map(|_| ()),
                        Err(EvaluationError::SeveralValues {
                            operator,
                            timestamp
                        }),
                        "seed {seed}: {tree}"
                    );
                }
                (expected, result) => {
                    panic!(
                        "seed {seed}: {tree}: the oracle gives {expected:?}, the engine {result:?}"
                    )
                }
            }
        }
    });
    assert!(
        refused * 4 > property_cases() && agreed * 4 > property_cases(),
        "{agreed} agreed, {refused} refused"
    );
}
