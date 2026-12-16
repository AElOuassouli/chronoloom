//! The three layers, each used alone: primitives with no sequence, a sequence
//! with no system, and a system built on both, which records by delegating to
//! its sequences, all or nothing across them, and saves and loads them. And
//! expressions over points and intervals give the same at the layer of events
//! and the layer of sequences.

#[path = "common/random.rs"]
mod common;
#[path = "common/events.rs"]
mod events;
#[path = "common/expressions.rs"]
mod expressions;

use std::collections::BTreeMap;

use chronoloom::stream_system::{RecordError, StreamSystem};
use chronoloom::{
    DType, Event, IntervalError, Sequence, SequenceError, Temporal, TimeIntervalEvent,
    TimeIntervalSequence, TimePointEvent, TimePointSequence, Value,
};

use chronoloom::expression::{Expression, SequenceBindings};
use common::{bounds, for_each_seed, observation_time, property_cases, span, spans, Random};

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

// ------------------------------------------------------------- primitives

/// Allen's thirteen relations between two intervals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Allen {
    Before,
    Meets,
    Overlaps,
    Starts,
    During,
    Finishes,
    Equals,
    FinishedBy,
    Contains,
    StartedBy,
    OverlappedBy,
    MetBy,
    After,
}

impl Allen {
    /// The relation of `b` to `a` when `self` is the relation of `a` to `b`.
    const fn inverse(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::Meets => Self::MetBy,
            Self::Overlaps => Self::OverlappedBy,
            Self::Starts => Self::StartedBy,
            Self::During => Self::Contains,
            Self::Finishes => Self::FinishedBy,
            Self::Equals => Self::Equals,
            Self::FinishedBy => Self::Finishes,
            Self::Contains => Self::During,
            Self::StartedBy => Self::Starts,
            Self::OverlappedBy => Self::Overlaps,
            Self::MetBy => Self::Meets,
            Self::After => Self::Before,
        }
    }
}

/// The Allen relation of `a` to `b`, read from their bounds alone: the ends
/// are excluded, so `[0, 5)` meets `[5, 9)`.
fn allen<T, U>(a: &TimeIntervalEvent<T>, b: &TimeIntervalEvent<U>) -> Allen {
    use std::cmp::Ordering::{Equal, Greater, Less};

    let ((a_start, a_end), (b_start, b_end)) = (a.bounds(), b.bounds());
    if a_end < b_start {
        return Allen::Before;
    }
    if a_end == b_start {
        return Allen::Meets;
    }
    if b_end < a_start {
        return Allen::After;
    }
    if b_end == a_start {
        return Allen::MetBy;
    }
    match (a_start.cmp(&b_start), a_end.cmp(&b_end)) {
        (Less, Less) => Allen::Overlaps,
        (Less, Equal) => Allen::FinishedBy,
        (Less, Greater) => Allen::Contains,
        (Equal, Less) => Allen::Starts,
        (Equal, Equal) => Allen::Equals,
        (Equal, Greater) => Allen::StartedBy,
        (Greater, Less) => Allen::During,
        (Greater, Equal) => Allen::Finishes,
        (Greater, Greater) => Allen::OverlappedBy,
    }
}

#[test]
fn two_interval_events_alone_give_each_of_the_thirteen_allen_relations() {
    let door = TimeIntervalEvent::new(10, 20, "door").unwrap();
    let cases = [
        ((0, 5), Allen::Before),
        ((0, 10), Allen::Meets),
        ((5, 15), Allen::Overlaps),
        ((10, 15), Allen::Starts),
        ((12, 18), Allen::During),
        ((15, 20), Allen::Finishes),
        ((10, 20), Allen::Equals),
        ((5, 20), Allen::FinishedBy),
        ((5, 25), Allen::Contains),
        ((10, 25), Allen::StartedBy),
        ((15, 25), Allen::OverlappedBy),
        ((20, 25), Allen::MetBy),
        ((21, 25), Allen::After),
    ];
    for ((start, end), relation) in cases {
        let other = TimeIntervalEvent::new(start, end, 7_i64).unwrap();
        assert_eq!(allen(&other, &door), relation, "[{start}, {end})");
        assert_eq!(allen(&door, &other), relation.inverse(), "[{start}, {end})");
    }
}

#[test]
fn the_operations_of_two_interval_events_agree_with_their_allen_relation() {
    for_each_seed(property_cases(), |random, _| {
        let drawn = spans(random, 8);
        for a in &drawn {
            for b in &drawn {
                let relation = allen(a, b);
                assert_eq!(allen(b, a), relation.inverse());

                // Half-open intervals share an instant unless one ends
                // where, or before, the other starts.
                let apart = matches!(
                    relation,
                    Allen::Before | Allen::Meets | Allen::MetBy | Allen::After
                );
                assert_eq!(
                    a.intersection(b).is_none(),
                    apart,
                    "{a:?} {relation:?} {b:?}"
                );
                // They cover one span together unless a gap separates them.
                let gap = matches!(relation, Allen::Before | Allen::After);
                assert_eq!(a.merged(b).is_none(), gap, "{a:?} {relation:?} {b:?}");
                assert_eq!(a.union(b).len(), if gap { 2 } else { 1 });
                if relation == Allen::Equals {
                    assert_eq!(a.intersection(b), Some(*a));
                }
            }
        }
    });
}

#[test]
fn values_and_events_alone_name_their_dtype_and_their_times() {
    assert_eq!(Value::from(21.5).dtype(), DType::Float);
    assert_eq!(Value::from(true).dtype(), DType::Bool);
    assert_eq!(Value::from(3_i64).dtype(), DType::Integer);
    assert_eq!(Value::from("open").dtype(), DType::Text);
    assert_eq!(f64::try_from(Value::from(21.5)), Ok(21.5));

    let reading = point(10, 21.5);
    assert_eq!((reading.start(), reading.end()), (10, Some(10)));
    let open = interval(3, None);
    assert_eq!((open.start(), open.end()), (3, None));
    let closed = interval(3, Some(8));
    assert_eq!((closed.start(), closed.end()), (3, Some(8)));

    // The trait reads every shape the same way, from generic code.
    fn times(event: &impl Temporal) -> (i64, Option<i64>) {
        (event.start(), event.end())
    }
    assert_eq!(times(&TimePointEvent::new(4, ())), (4, Some(4)));
    assert_eq!(times(&span(0, 5)), (0, Some(5)));
    assert_eq!(times(&open), (3, None));
}

// ------------------------------------------------------------- one sequence

#[test]
fn a_sequence_alone_records_a_batch_of_points_in_time_order() {
    let mut temperature = Sequence::from(TimePointSequence::<f64>::new("temperature"));
    temperature
        .record_batch([point(11, 21.7), point(10, 21.5), point(11, 21.9)])
        .unwrap();

    let points = temperature.as_time_point::<f64>().unwrap();
    let recorded: Vec<(i64, f64)> = points
        .iter()
        .map(|event| (event.timestamp(), *event.value()))
        .collect();
    assert_eq!(recorded, [(10, 21.5), (11, 21.7), (11, 21.9)]);

    // A text value, or an interval, is refused, and nothing is recorded.
    let before = temperature.clone();
    assert_eq!(
        temperature.record_batch([point(12, 22.0), point(13, "hot")]),
        Err(SequenceError::DTypeMismatch {
            expected: DType::Float,
            found: DType::Text,
        })
    );
    assert_eq!(
        temperature.record_batch([point(12, 22.0), interval(13, Some(14))]),
        Err(SequenceError::ShapeMismatch)
    );
    assert_eq!(temperature, before);
}

#[test]
fn a_sequence_alone_records_a_batch_of_intervals_all_or_nothing() {
    let mut door = Sequence::from(TimeIntervalSequence::new("door"));

    let empty = door.clone();

    // `[5, 8)` comes while the span opened at 0 is open: the whole batch is
    // refused, the span at 0 with it.
    assert_eq!(
        door.record_batch([interval(5, Some(8)), interval(0, None)]),
        Err(SequenceError::Interval(IntervalError::AfterOpenSpan {
            open: 0,
            start: 5
        }))
    );
    assert_eq!(door, empty);
    // A span opened at 10 starts before the end of `[0, 20)`: refused too.
    assert_eq!(
        door.record_batch([interval(0, Some(20)), interval(10, None)]),
        Err(SequenceError::Interval(IntervalError::StartBeforeLastEnd {
            end: 20,
            start: 10
        }))
    );
    assert_eq!(door, empty);

    // A closed span inside a closed one is merged into it, not refused.
    let mut merged = door.clone();
    merged
        .record_batch([interval(0, Some(20)), interval(5, Some(8))])
        .unwrap();
    assert_eq!(bounds(merged.as_time_interval().unwrap()), [(0, 20)]);

    // Opened at 20 and closed at 25 by a later batch.
    door.record_event(interval(20, None)).unwrap();
    door.record_batch([interval(20, Some(25))]).unwrap();
    let timeline = door.as_time_interval().unwrap();
    assert_eq!(bounds(timeline), [(20, 25)]);
    assert_eq!(timeline.open_start(), None);

    // In one batch, an interval not closed and one closed at its start are a
    // span open since that start, holding the closed one whatever its end.
    let mut recorded_across = empty.clone();
    recorded_across
        .record_batch([interval(0, None), interval(0, Some(20))])
        .unwrap();
    let timeline = recorded_across.as_time_interval().unwrap();
    assert_eq!(bounds(timeline), [(0, 20)]);
    assert_eq!(timeline.open_start(), Some(0));

    // An interval not closed stays open, and a point is refused.
    door.record_event(interval(30, None)).unwrap();
    assert_eq!(door.as_time_interval().unwrap().open_start(), Some(30));
    assert_eq!(
        door.record_event(point(40, true)),
        Err(SequenceError::ShapeMismatch)
    );
}

// ------------------------------------------------------------- the system

#[test]
fn a_system_built_on_sequences_records_points_and_intervals_together() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::<f64>::new("temperature"))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::new("door"))
        .unwrap();

    system
        .record_batch(BTreeMap::from([
            (
                "temperature".to_owned(),
                vec![point(11, 21.7), point(10, 21.5)],
            ),
            (
                "door".to_owned(),
                vec![interval(0, Some(10)), interval(15, None)],
            ),
        ]))
        .unwrap();

    let temperature = system.points::<f64>("temperature").unwrap();
    let times: Vec<i64> = temperature.iter().map(TimePointEvent::timestamp).collect();
    assert_eq!(times, [10, 11]);
    let door = system.intervals("door").unwrap();
    assert_eq!(door.open_start(), Some(15));
    // The open span is held over the one instant recorded so far.
    assert_eq!(bounds(door), [(0, 10), (15, 16)]);
}

/// A system of up to four random sequences under distinct labels, the
/// labels holding spaces and symbols, narrowed to a random observation time one
/// time in four when one is drawn.
fn random_system(random: &mut Random) -> StreamSystem {
    let mut system = StreamSystem::batch();
    for label in ["room 1 / temperature (°C)", "door: open?", "log", "état #2"] {
        if system.is_empty() || random.chance(2, 3) {
            system
                .insert_stream(events::sequence(random, label))
                .expect("the labels are distinct");
        }
    }
    if random.chance(1, 4) {
        if let Some(observation_time) = observation_time(random) {
            system
                .observe(&observation_time)
                .expect("observing never fails");
        }
    }
    system
}

#[test]
fn the_system_records_a_stream_as_its_sequence_records_on_a_copy() {
    let (mut accepted, mut refused) = (0, 0);
    for_each_seed(property_cases(), |random, _| {
        let mut system = random_system(random);
        let labels: Vec<String> = system.labels().map(str::to_owned).collect();
        let label = &labels[random.below(labels.len() as u64) as usize];
        let mut copy = system.get(label).unwrap().clone();
        let before = system.clone();
        let events = events::batch(random, &copy);

        let through_system = system.record_batch(BTreeMap::from([(label.clone(), events.clone())]));
        let alone = copy.record_batch(events);

        match alone {
            Ok(()) => {
                accepted += 1;
                assert_eq!(through_system, Ok(()));
                // Recording through the system is recording on the copy and
                // putting it back: the system then shares the observation
                // time the copy grew with every stream.
                let mut expected = before.clone();
                expected.remove_stream(label);
                expected.insert_stream(copy).expect("its label was freed");
                assert_eq!(system, expected);
            }
            Err(error) => {
                refused += 1;
                assert_eq!(
                    through_system,
                    Err(RecordError::Refused {
                        stream: label.clone(),
                        error,
                    })
                );
                assert_eq!(system, before);
            }
        }
    });
    assert!(
        accepted > 0 && refused > 0,
        "{accepted} accepted, {refused} refused"
    );
}

#[test]
fn when_any_stream_refuses_its_batch_the_whole_system_is_unchanged() {
    let (mut accepted, mut refused) = (0, 0);
    for_each_seed(property_cases(), |random, _| {
        let mut system = random_system(random);
        let before = system.clone();

        let mut batch: BTreeMap<String, Vec<Event>> = BTreeMap::new();
        let mut expected = system.clone();
        let mut first_refusal: Option<RecordError> = None;
        for label in before.labels() {
            if random.chance(1, 4) {
                continue;
            }
            let sequence = before.get(label).unwrap();
            let events = events::batch(random, sequence);
            let mut copy = sequence.clone();
            match copy.record_batch(events.clone()) {
                Ok(()) => {
                    expected.remove_stream(label);
                    expected.insert_stream(copy).unwrap();
                }
                Err(error) => {
                    first_refusal.get_or_insert(RecordError::Refused {
                        stream: label.to_owned(),
                        error,
                    });
                }
            }
            batch.insert(label.to_owned(), events);
        }
        // Sometimes a label the system does not hold: reported before any refusal.
        if random.chance(1, 6) {
            batch.insert("window".to_owned(), vec![interval(0, Some(5))]);
            first_refusal = Some(RecordError::Unknown {
                stream: "window".to_owned(),
            });
        }

        let outcome = system.record_batch(batch.clone());

        match first_refusal {
            None => {
                accepted += 1;
                assert_eq!(outcome, Ok(()));
                assert_eq!(system, expected);
                // The same as recording it stream by stream through the system.
                let mut stream_by_stream = before.clone();
                for (label, events) in batch {
                    stream_by_stream
                        .record_batch(BTreeMap::from([(label, events)]))
                        .expect("each stream accepts its events alone");
                }
                assert_eq!(system, stream_by_stream);
            }
            Some(error) => {
                refused += 1;
                assert_eq!(outcome, Err(error));
                assert_eq!(system, before);
            }
        }
    });
    assert!(
        accepted > 0 && refused > 0,
        "{accepted} accepted, {refused} refused"
    );
}

// ------------------------------------------------------------- the two layers of expressions

/// `expression` at the events layer and at the sequences layer over the
/// same `leaves`: the same events, the sequence labelled with the expression.
fn assert_layers_agree(expression: &Expression, leaves: &expressions::Leaves, context: &str) {
    let over_events = expression
        .evaluate(&leaves.events())
        .unwrap_or_else(|error| panic!("{context}: {expression} over events: {error}"));
    let sequences = leaves.sequences();
    let bindings = SequenceBindings::new(&sequences).expect("the leaves have distinct names");
    let over_sequences = expression
        .evaluate(&bindings)
        .unwrap_or_else(|error| panic!("{context}: {expression} over sequences: {error}"));
    assert_eq!(over_sequences.label(), expression.to_string(), "{context}");
    assert_eq!(
        expressions::event_list(&over_sequences),
        over_events,
        "{context}: {expression}"
    );
}

#[test]
fn random_expressions_over_points_and_intervals_agree_at_both_layers() {
    use expressions::{mixed_tree, point_tree, singleton_points, Leaves, PointShifts};

    for_each_seed(property_cases(), |random, seed| {
        let points = singleton_points(random, 10);
        let leaves = Leaves::random(random, &expressions::INTERVAL_NAMES, points);
        let shifts = PointShifts::OutsideSetOperators;
        let intervals = mixed_tree(random, 4, &expressions::INTERVAL_NAMES, shifts);
        assert_layers_agree(&intervals, &leaves, &format!("seed {seed}"));
        let points = point_tree(random, 4, shifts);
        assert_layers_agree(&points, &leaves, &format!("seed {seed}"));
    });
}

// ------------------------------------------------------------- saving

#[cfg(feature = "serde")]
mod saving {
    use serde_json::Value as Json;

    use chronoloom::stream_system::{StreamSystem, SystemDescription};
    use chronoloom::{TimeIntervalSequence, TimePointEvent, TimePointSequence, Unit};

    use super::common::{for_each_seed, property_cases, span};
    use super::{interval, random_system};

    /// The system built back from the description of `system`, saved and
    /// loaded, and the saved description.
    fn round_trip(system: &StreamSystem) -> (StreamSystem, Json) {
        let description = system.description();
        let document = serde_json::to_value(&description).expect("the description serialises");
        let text = serde_json::to_string(&description).expect("the description serialises");
        let loaded: SystemDescription = serde_json::from_str(&text).expect("the description loads");
        let built = StreamSystem::from_description(&loaded).expect("the description builds");
        (built, document)
    }

    /// The keys anywhere in `document` named `name`, with the path to each.
    fn keys_named(document: &Json, name: &str, path: &str, found: &mut Vec<String>) {
        match document {
            Json::Object(fields) => {
                for (key, inner) in fields {
                    let inner_path = format!("{path}.{key}");
                    if key == name {
                        found.push(inner_path.clone());
                    }
                    keys_named(inner, name, &inner_path, found);
                }
            }
            Json::Array(items) => {
                for (index, inner) in items.iter().enumerate() {
                    keys_named(inner, name, &format!("{path}[{index}]"), found);
                }
            }
            _ => {}
        }
    }

    fn assert_no_stream_or_attribute(document: &Json) {
        for name in ["stream", "attribute"] {
            let mut found = Vec::new();
            keys_named(document, name, "", &mut found);
            assert!(found.is_empty(), "`{name}` at {found:?} in {document}");
        }
    }

    #[test]
    fn a_system_of_every_dtype_and_a_timeline_is_described_by_label() {
        let mut switch = TimePointSequence::from_events(
            "switch: on/off",
            vec![TimePointEvent::new(1, true), TimePointEvent::new(4, false)],
        );
        switch.set_unit(Some(Unit::Seconds));
        let count = TimePointSequence::from_events(
            "people (count)",
            vec![TimePointEvent::new(2, 3_i64), TimePointEvent::new(2, -1)],
        );
        let mut temperature = TimePointSequence::from_events(
            "room 1 / temperature °C",
            vec![TimePointEvent::new(3, 21.5), TimePointEvent::new(5, -0.25)],
        );
        temperature.set_unit(Some(Unit::Milliseconds));
        let log = TimePointSequence::from_events(
            "log \"main\" #1",
            vec![TimePointEvent::new(0, String::from("boot, then idle"))],
        );
        let mut door = TimeIntervalSequence::from_spans("door [front] & back", vec![span(0, 10)]);
        door.set_unit(Some(Unit::Seconds));

        let mut system = StreamSystem::batch();
        system.insert_stream(switch).unwrap();
        system.insert_stream(count).unwrap();
        system.insert_stream(temperature).unwrap();
        system.insert_stream(log).unwrap();
        system.insert_stream(door).unwrap();
        system
            .record_stream_event("door [front] & back", interval(20, None))
            .unwrap();
        assert_eq!(
            system
                .intervals("door [front] & back")
                .unwrap()
                .open_start(),
            Some(20)
        );

        let (loaded, document) = round_trip(&system);

        assert_eq!(loaded.description(), system.description());
        assert!(loaded.labels().eq(system.labels()));
        for label in system.labels() {
            let (saved, held) = (loaded.get(label).unwrap(), system.get(label).unwrap());
            assert_eq!(saved.label(), label);
            assert_eq!(saved.unit(), held.unit());
            assert_eq!(saved.dtype(), held.dtype());
        }
        let labels: Vec<&str> = document["streams"]
            .as_array()
            .expect("the streams are a list")
            .iter()
            .map(|stream| stream["label"].as_str().expect("every stream has a label"))
            .collect();
        assert!(system.labels().eq(labels));
        assert_no_stream_or_attribute(&document);
    }

    #[test]
    fn random_system_descriptions_hold_no_stream_or_attribute_field() {
        for_each_seed(property_cases(), |random, _| {
            let system = random_system(random);
            let (loaded, document) = round_trip(&system);
            assert_eq!(loaded.description(), system.description());
            assert_no_stream_or_attribute(&document);
        });
    }
}
