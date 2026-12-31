//! A stream system: its mode and its sequences by label, recording by
//! delegating to them, evaluating expressions over them and deriving streams
//! from them.

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;
#[path = "common/time_order.rs"]
mod time_order;

use std::collections::{BTreeMap, HashSet};
use std::error::Error as _;

use chronoloom::expression::{EvaluationError, Expression, SequenceBindings, ShapeError};
use chronoloom::stream_system::{DatasetMode, DeriveError, RecordError, StreamSystem};
use chronoloom::{
    DType, Event, IntervalError, ObservationTime, Sequence, SequenceError, TimeIntervalSequence,
    TimePointEvent, TimePointSequence, Value,
};

use common::{bounds, for_each_seed, property_cases, span};
use streams::{empty_streams, stream, updates};
use time_order::spans_in_time_order;

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

/// Events by the label of the stream they go to.
fn batch<const N: usize>(entries: [(&str, Vec<Event>); N]) -> BTreeMap<String, Vec<Event>> {
    entries
        .into_iter()
        .map(|(label, events)| (label.to_owned(), events))
        .collect()
}

/// A system holding `motion`, text points, and `door`, a timeline.
fn room() -> StreamSystem {
    let mut room = StreamSystem::batch();
    room.insert_stream(TimePointSequence::<String>::new("motion"))
        .unwrap();
    room.insert_stream(TimeIntervalSequence::from_spans("door", vec![span(40, 50)]))
        .unwrap();
    room
}

// Inserting and relabelling

#[test]
fn a_stream_is_held_under_its_label() {
    let room = room();
    assert!(room.contains("motion") && room.contains("door"));
    assert_eq!(room.get("motion").map(Sequence::label), Some("motion"));
    assert_eq!(room.get("door").map(Sequence::label), Some("door"));
    assert_eq!(room.len(), 2);
}

#[test]
fn inserting_a_label_already_held_is_refused_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();

    assert_eq!(
        room.insert_stream(TimePointSequence::<i64>::new("door")),
        Err(RecordError::Duplicate {
            stream: "door".to_owned()
        })
    );
    assert_eq!(room, before);
    assert!(room.intervals("door").is_some());
}

#[test]
fn labels_are_in_label_order_however_the_system_was_built() {
    let mut system = StreamSystem::batch();
    for label in ["zeta", "alpha", "mu", "Beta"] {
        system
            .insert_stream(TimeIntervalSequence::new(label))
            .unwrap();
    }
    assert!(system.labels().eq(["Beta", "alpha", "mu", "zeta"]));
    assert!(StreamSystem::batch().labels().next().is_none());
}

#[test]
fn relabel_moves_the_stream_to_its_new_label_with_its_data() {
    let mut room = room();
    let door = room.get("door").unwrap().clone();

    room.relabel("door", "entrance").unwrap();

    assert!(!room.contains("door"));
    let entrance = room.get("entrance").unwrap();
    assert_eq!(entrance.label(), "entrance");
    assert_eq!(bounds(room.intervals("entrance").unwrap()), [(40, 50)]);
    assert_eq!(entrance.observation_time(), door.observation_time());
    assert!(room.labels().eq(["entrance", "motion"]));
}

#[test]
fn relabelling_an_unknown_label_is_refused_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();
    assert_eq!(
        room.relabel("window", "pane"),
        Err(RecordError::Unknown {
            stream: "window".to_owned()
        })
    );
    assert_eq!(room, before);
}

#[test]
fn relabelling_to_a_label_another_stream_holds_is_refused_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();
    assert_eq!(
        room.relabel("door", "motion"),
        Err(RecordError::Duplicate {
            stream: "motion".to_owned()
        })
    );
    assert_eq!(room, before);
}

#[test]
fn relabelling_to_the_same_label_changes_nothing() {
    let mut room = room();
    let before = room.clone();
    assert_eq!(room.relabel("door", "door"), Ok(()));
    assert_eq!(room, before);
}

#[test]
fn removing_a_stream_frees_its_label() {
    let mut room = room();
    let door = room.remove_stream("door").unwrap();
    assert_eq!(door.label(), "door");
    assert_eq!(room.remove_stream("door"), None);
    room.insert_stream(TimePointSequence::<bool>::new("door"))
        .unwrap();
    assert!(room.points::<bool>("door").is_some());
}

// Recording

#[test]
fn record_stream_event_records_into_the_stream_under_the_label() {
    let mut room = room();
    room.record_stream_event("motion", point(10, "start"))
        .unwrap();
    room.record_stream_event("door", interval(60, None))
        .unwrap();

    let motion = room.points::<String>("motion").unwrap();
    assert_eq!(motion.len(), 1);
    assert_eq!(
        motion
            .iter()
            .map(TimePointEvent::timestamp)
            .collect::<Vec<_>>(),
        [10]
    );
    let door = room.intervals("door").unwrap();
    assert_eq!(door.open_start(), Some(60));
}

#[test]
fn record_stream_event_refuses_an_unknown_label_or_a_refused_event_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();

    assert_eq!(
        room.record_stream_event("window", interval(0, Some(5))),
        Err(RecordError::Unknown {
            stream: "window".to_owned()
        })
    );
    assert_eq!(
        room.record_stream_event("motion", point(10, 3_i64)),
        Err(RecordError::Refused {
            stream: "motion".to_owned(),
            error: SequenceError::DTypeMismatch {
                expected: DType::Text,
                found: DType::Integer,
            },
        })
    );
    assert_eq!(
        room.record_stream_event("door", point(10, true)),
        Err(RecordError::Refused {
            stream: "door".to_owned(),
            error: SequenceError::ShapeMismatch,
        })
    );
    assert_eq!(
        room.record_stream_event("door", interval(45, None)),
        Err(RecordError::Refused {
            stream: "door".to_owned(),
            error: SequenceError::Interval(IntervalError::StartBeforeLastEnd {
                end: 50,
                start: 45
            }),
        })
    );
    assert_eq!(room, before);
}

#[test]
fn record_batch_records_into_every_stream_it_names() {
    let mut room = room();
    room.record_batch(batch([
        ("motion", vec![point(25, "end"), point(10, "start")]),
        ("door", vec![interval(60, Some(70)), interval(80, None)]),
    ]))
    .unwrap();

    let motion = room.points::<String>("motion").unwrap();
    let times: Vec<i64> = motion.iter().map(TimePointEvent::timestamp).collect();
    assert_eq!(times, [10, 25]);
    let door = room.intervals("door").unwrap();
    assert_eq!(bounds(door), [(40, 50), (60, 70), (80, 81)]);
    assert_eq!(door.open_start(), Some(80));
}

#[test]
fn record_batch_records_as_each_sequence_records_its_own_batch() {
    let mut room = room();
    let motion = room.points::<String>("motion").unwrap().clone();
    let door = room.intervals("door").unwrap().clone();
    let motion_events = vec![point(30, "b"), point(5, "a"), point(30, "c")];
    let door_events = vec![
        interval(70, None),
        interval(55, Some(60)),
        interval(70, Some(90)),
    ];

    room.record_batch(batch([
        ("motion", motion_events.clone()),
        ("door", door_events.clone()),
    ]))
    .unwrap();
    let mut motion = Sequence::from(motion);
    let mut door = Sequence::from(door);
    motion.record_batch(motion_events).unwrap();
    door.record_batch(door_events).unwrap();

    // Each as it records alone, then given the observation time they share:
    // the hull of theirs.
    let shared = ObservationTime::new(5, 90).unwrap();
    assert_eq!(room.observation_time(), Some(shared));
    let motion = motion
        .into_time_point::<String>()
        .unwrap()
        .with_observation_time(shared);
    let door = door
        .as_time_interval()
        .unwrap()
        .clone()
        .with_observation_time(shared);
    assert_eq!(room.points::<String>("motion"), Some(&motion));
    assert_eq!(room.intervals("door"), Some(&door));
}

#[test]
fn record_batch_is_all_or_nothing_across_streams() {
    let mut room = room();
    let before = room.clone();

    // `door` is fine, `motion` holds text, not integers: neither changes.
    assert_eq!(
        room.record_batch(batch([
            ("door", vec![interval(60, Some(70))]),
            ("motion", vec![point(10, "start"), point(20, 7_i64)]),
        ])),
        Err(RecordError::Refused {
            stream: "motion".to_owned(),
            error: SequenceError::DTypeMismatch {
                expected: DType::Text,
                found: DType::Integer,
            },
        })
    );
    assert_eq!(room, before);

    // An unknown label: nothing changes, even in the streams it knows.
    assert_eq!(
        room.record_batch(batch([
            ("door", vec![interval(60, Some(70))]),
            ("motion", vec![point(10, "start")]),
            ("window", vec![interval(0, Some(5))]),
        ])),
        Err(RecordError::Unknown {
            stream: "window".to_owned()
        })
    );
    assert_eq!(room, before);
}

#[test]
fn record_batch_reports_the_first_unknown_then_the_first_refusal_in_label_order() {
    let mut room = room();
    // Unknown labels come first, whatever refuses: `apple` before `zebra`.
    assert_eq!(
        room.record_batch(batch([
            ("zebra", vec![]),
            ("door", vec![point(1, true)]),
            ("apple", vec![]),
        ])),
        Err(RecordError::Unknown {
            stream: "apple".to_owned()
        })
    );
    // Of two refusals, `door` comes before `motion`.
    assert_eq!(
        room.record_batch(batch([
            ("motion", vec![interval(0, Some(5))]),
            ("door", vec![point(1, true)]),
        ])),
        Err(RecordError::Refused {
            stream: "door".to_owned(),
            error: SequenceError::ShapeMismatch,
        })
    );
}

#[test]
fn an_empty_batch_or_empty_lists_record_nothing() {
    let mut room = room();
    let before = room.clone();
    room.record_batch(BTreeMap::new()).unwrap();
    room.record_batch(batch([("motion", vec![]), ("door", vec![])]))
        .unwrap();
    assert_eq!(room, before);
}

#[test]
fn record_errors_describe_themselves_and_their_source() {
    let unknown = RecordError::Unknown {
        stream: "window".to_owned(),
    };
    assert!(unknown.to_string().contains("`window`"));
    assert!(unknown.source().is_none());

    let duplicate = RecordError::Duplicate {
        stream: "door".to_owned(),
    };
    assert!(duplicate.to_string().contains("`door`"));
    assert!(duplicate.source().is_none());

    let refused = RecordError::Refused {
        stream: "motion".to_owned(),
        error: SequenceError::ShapeMismatch,
    };
    assert!(refused.to_string().contains("`motion`"));
    assert!(refused
        .to_string()
        .contains(&SequenceError::ShapeMismatch.to_string()));
    assert_eq!(
        refused.source().map(ToString::to_string),
        Some(SequenceError::ShapeMismatch.to_string())
    );

    let not_covering = RecordError::NotCovering {
        current: ObservationTime::new(0, 30).unwrap(),
        requested: ObservationTime::new(5, 30).unwrap(),
    };
    let message = not_covering.to_string();
    assert!(
        message.contains("[5, 30)") && message.contains("[0, 30)"),
        "{message}"
    );
    assert!(not_covering.source().is_none());
}

#[test]
fn sequence_and_record_errors_are_hash_keys() {
    let sequence_errors = [
        SequenceError::ShapeMismatch,
        SequenceError::DTypeMismatch {
            expected: DType::Text,
            found: DType::Integer,
        },
        SequenceError::Interval(IntervalError::AfterOpenSpan {
            open: 10,
            start: 20,
        }),
    ];
    let distinct: HashSet<SequenceError> = sequence_errors
        .iter()
        .cloned()
        .chain(sequence_errors.iter().cloned())
        .collect();
    assert_eq!(distinct.len(), sequence_errors.len());
    for error in &sequence_errors {
        assert!(distinct.contains(error));
    }

    let record_errors = [
        RecordError::Unknown {
            stream: "window".to_owned(),
        },
        RecordError::Duplicate {
            stream: "window".to_owned(),
        },
        RecordError::Refused {
            stream: "window".to_owned(),
            error: SequenceError::ShapeMismatch,
        },
        RecordError::Refused {
            stream: "window".to_owned(),
            error: SequenceError::Interval(IntervalError::AfterOpenSpan {
                open: 10,
                start: 20,
            }),
        },
        RecordError::NotCovering {
            current: ObservationTime::new(0, 30).unwrap(),
            requested: ObservationTime::new(5, 30).unwrap(),
        },
    ];
    let distinct: HashSet<RecordError> = record_errors
        .iter()
        .cloned()
        .chain(record_errors.iter().cloned())
        .collect();
    assert_eq!(distinct.len(), record_errors.len());
    for error in &record_errors {
        assert!(distinct.contains(error));
    }
}

/// What the `up` timeline of [`up_system`] is observed over: one span holding
/// every input, so that a start is known up to its end.
fn up_observation_time() -> ObservationTime {
    ObservationTime::new(i64::MIN, 100).unwrap()
}

/// A system holding one empty timeline, `up`.
fn up_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("up").with_observation_time(up_observation_time()))
        .unwrap();
    system
}

/// Whether `events[index]` closes the span `events[index - 1]` opened from
/// the same start.
fn closes_the_one_before(events: &[Event], index: usize) -> bool {
    matches!(
        (&events[index - 1], &events[index]),
        (Event::Interval { start: opened, end: None }, Event::Interval { start, end: Some(_) })
            if opened == start
    )
}

#[test]
fn a_timeline_recorded_through_the_system_is_the_same_however_the_batches_are_cut_between_a_start_and_its_end(
) {
    for_each_seed(property_cases(), |random, _| {
        // In time order, some starting where the span before ends: that start
        // re-opens it.
        let pieces = spans_in_time_order(random, 8);
        let leave_open = !pieces.is_empty() && random.chance(1, 2);
        let open = leave_open.then(|| pieces[pieces.len() - 1].0);

        // Each span either whole, or opened and closed by a later interval
        // from the same start; the last one left open.
        let mut events = Vec::new();
        for (index, &(start, end)) in pieces.iter().enumerate() {
            if leave_open && index + 1 == pieces.len() {
                events.push(interval(start, None));
            } else if random.chance(1, 2) {
                events.push(interval(start, None));
                events.push(interval(start, Some(end)));
            } else {
                events.push(interval(start, Some(end)));
            }
        }
        let closed = if leave_open {
            &pieces[..pieces.len() - 1]
        } else {
            &pieces[..]
        };
        let mut expected = TimeIntervalSequence::from_spans(
            "up",
            closed
                .iter()
                .map(|&(start, end)| span(start, end))
                .collect(),
        )
        .with_observation_time(up_observation_time());
        if let Some(start) = open {
            expected.start_at(start).unwrap();
        }

        // Cut at random, and always between a start and the end closing it,
        // which one batch would read as a span recorded across the start;
        // each piece recorded by the system and by the sequence alone.
        let mut system = up_system();
        let mut alone = Sequence::from(
            TimeIntervalSequence::new("up").with_observation_time(up_observation_time()),
        );
        let mut rest = events.as_slice();
        while !rest.is_empty() {
            let cut = 1 + random.below(rest.len() as u64) as usize;
            let cut = (1..cut)
                .find(|&index| closes_the_one_before(rest, index))
                .unwrap_or(cut);
            let (piece, after) = rest.split_at(cut);
            rest = after;
            if let [event] = piece {
                system.record_stream_event("up", event.clone()).unwrap();
            } else {
                system
                    .record_batch(batch([("up", piece.to_vec())]))
                    .unwrap();
            }
            alone.record_batch(piece.to_vec()).unwrap();
            assert_eq!(system.get("up"), Some(&alone));
        }

        // Cut only between a start and the end closing it.
        let mut whole = up_system();
        let mut rest = events.as_slice();
        while !rest.is_empty() {
            let cut = (1..rest.len())
                .find(|&index| closes_the_one_before(rest, index))
                .unwrap_or(rest.len());
            let (piece, after) = rest.split_at(cut);
            rest = after;
            whole.record_batch(batch([("up", piece.to_vec())])).unwrap();
        }

        assert_eq!(system.intervals("up"), Some(&expected));
        assert_eq!(whole.intervals("up"), Some(&expected));
    });
}

#[test]
fn a_start_past_a_bounded_observation_time_is_accepted_and_grows_it_by_its_instant() {
    let bounded = ObservationTime::new(0, 20).unwrap();
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("up").with_observation_time(bounded))
        .unwrap();
    let mut direct = TimeIntervalSequence::new("up").with_observation_time(bounded);

    system
        .record_batch(batch([(
            "up",
            vec![interval(100, None), interval(5, Some(8))],
        )]))
        .unwrap();
    direct.insert(span(5, 8)).unwrap();
    direct.start_at(100).unwrap();

    let up = system.intervals("up").unwrap();
    assert_eq!(up, &direct);
    assert_eq!(bounds(up), [(5, 8), (100, 101)]);
    assert_eq!(
        up.observation_time(),
        Some(ObservationTime::new(0, 101).unwrap())
    );
    assert!(up.is_open() && !up.is_observed(101));
}

// Observation time

fn observed(start: i64, end: i64) -> ObservationTime {
    ObservationTime::new(start, end).unwrap()
}

/// A system of two timelines, `a` recording `[0, 10)` and `b` `[20, 30)`.
fn two_rooms() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::new("b"))
        .unwrap();
    system
        .record_batch(batch([
            ("a", vec![interval(0, Some(10))]),
            ("b", vec![interval(20, Some(30))]),
        ]))
        .unwrap();
    system
}

/// Check that the system and every stream are observed over `expected`.
fn assert_observed_over(system: &StreamSystem, expected: Option<ObservationTime>) {
    assert_eq!(system.observation_time(), expected);
    for label in system.labels() {
        assert_eq!(
            system.get(label).unwrap().observation_time(),
            expected,
            "{label}"
        );
    }
}

#[test]
fn a_new_system_is_observed_over_no_instant() {
    let mut system = StreamSystem::new();
    assert_eq!(system.observation_time(), None);
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimePointSequence::<i64>::new("p"))
        .unwrap();
    assert_observed_over(&system, None);
}

#[test]
fn recording_grows_the_observation_time_every_stream_shares() {
    let system = two_rooms();
    assert_observed_over(&system, Some(observed(0, 30)));

    // `a` is known inactive while `b` reported, and the reverse.
    let a = system.intervals("a").unwrap();
    let b = system.intervals("b").unwrap();
    assert!(!a.contains(25) && a.is_observed(25));
    assert!(!b.contains(5) && b.is_observed(5));
    assert_eq!(bounds(&a.union(b)), [(0, 10), (20, 30)]);
}

#[test]
fn recording_one_event_shares_the_observation_time_too() {
    let mut system = two_rooms();
    system
        .record_stream_event("a", interval(40, Some(45)))
        .unwrap();
    assert_observed_over(&system, Some(observed(0, 45)));
}

#[test]
fn recording_inside_the_observation_time_leaves_the_other_streams_untouched() {
    let mut system = two_rooms();
    system.record_stream_event("b", interval(32, None)).unwrap();
    let b_before = system.intervals("b").unwrap().clone();
    let observation_time = system.observation_time();

    system
        .record_stream_event("a", interval(12, Some(15)))
        .unwrap();
    assert_observed_over(&system, observation_time);
    assert_eq!(bounds(system.intervals("a").unwrap()), [(0, 10), (12, 15)]);
    assert_eq!(system.intervals("b").unwrap(), &b_before);
    assert_eq!(system.intervals("b").unwrap().open_start(), Some(32));
}

#[test]
fn an_open_span_is_stored_up_to_the_shared_end() {
    let mut system = two_rooms();
    system.record_stream_event("a", interval(12, None)).unwrap();
    assert_observed_over(&system, Some(observed(0, 30)));
    assert_eq!(bounds(system.intervals("a").unwrap()), [(0, 10), (12, 30)]);

    system
        .record_stream_event("b", interval(40, Some(50)))
        .unwrap();
    assert_eq!(bounds(system.intervals("a").unwrap()), [(0, 10), (12, 50)]);
    assert_eq!(system.intervals("a").unwrap().open_start(), Some(12));
}

#[test]
fn set_observation_time_widens_and_refuses_to_narrow() {
    let mut system = two_rooms();
    system.set_observation_time(observed(-10, 40)).unwrap();
    assert_observed_over(&system, Some(observed(-10, 40)));
    assert_eq!(bounds(system.intervals("a").unwrap()), [(0, 10)]);

    // Equal is accepted, and changes nothing.
    let before = system.clone();
    system.set_observation_time(observed(-10, 40)).unwrap();
    assert_eq!(system, before);

    for narrower in [observed(5, 30), observed(-10, 39), observed(50, 60)] {
        assert_eq!(
            system.set_observation_time(narrower),
            Err(RecordError::NotCovering {
                current: observed(-10, 40),
                requested: narrower,
            })
        );
        assert_eq!(system, before);
    }

    // A new system takes any observation time, even without streams.
    let mut empty = StreamSystem::batch();
    empty.set_observation_time(observed(3, 4)).unwrap();
    assert_eq!(empty.observation_time(), Some(observed(3, 4)));
    empty.insert_stream(TimeIntervalSequence::new("a")).unwrap();
    assert_observed_over(&empty, Some(observed(3, 4)));
}

#[test]
fn set_observation_time_keeps_a_point_at_the_end_of_time() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "p",
            vec![TimePointEvent::new(i64::MAX, 1_i64)],
        ))
        .unwrap();
    system.set_observation_time(observed(0, 10)).unwrap();
    assert_observed_over(&system, Some(observed(0, 10)));
    assert_eq!(system.points::<i64>("p").unwrap().len(), 1);
}

#[test]
fn observe_and_slice_narrow_the_system_and_every_stream() {
    let system = two_rooms();

    let mut narrowed = system.clone();
    narrowed.observe(&observed(5, 25)).unwrap();
    assert_observed_over(&narrowed, Some(observed(5, 25)));
    assert_eq!(bounds(narrowed.intervals("a").unwrap()), [(5, 10)]);
    assert_eq!(bounds(narrowed.intervals("b").unwrap()), [(20, 25)]);

    let sliced = system.slice(5..25);
    assert_eq!(sliced, narrowed);

    // Apart from the observation time: observed over no instant.
    let mut apart = system.clone();
    apart.observe(&observed(40, 50)).unwrap();
    assert_observed_over(&apart, None);
    assert!(apart.intervals("a").unwrap().is_empty());
    assert_observed_over(&system.slice(40..50), None);
    assert_observed_over(&system.slice(..), Some(observed(0, 30)));

    // A narrowed system grows again from what it records.
    apart
        .record_stream_event("b", interval(60, Some(70)))
        .unwrap();
    assert_observed_over(&apart, Some(observed(60, 70)));
}

#[test]
fn a_refused_change_leaves_the_observation_time_as_it_was() {
    let mut system = two_rooms();
    let before = system.clone();

    // `a` accepts its span, `b` refuses a point: nothing changes.
    assert!(system
        .record_batch(batch([
            ("a", vec![interval(50, Some(60))]),
            ("b", vec![point(55, true)]),
        ]))
        .is_err());
    assert_eq!(system, before);
    assert!(system.record_stream_event("b", point(70, true)).is_err());
    assert!(system
        .insert_stream(TimeIntervalSequence::from_spans("a", vec![span(-50, 100)]))
        .is_err());
    assert_eq!(system, before);
    assert_observed_over(&system, Some(observed(0, 30)));
}

#[test]
fn inserting_a_stream_observed_beyond_the_system_widens_it() {
    let mut system = two_rooms();
    system
        .insert_stream(TimeIntervalSequence::from_spans("c", vec![span(-5, 2)]))
        .unwrap();
    assert_observed_over(&system, Some(observed(-5, 30)));

    // Observed over more than its data says, and over everything.
    system
        .insert_stream(TimePointSequence::<i64>::new("p").with_observation_time(observed(0, 80)))
        .unwrap();
    assert_observed_over(&system, Some(observed(-5, 80)));
    system
        .insert_stream(
            TimeIntervalSequence::new("everything")
                .with_observation_time(ObservationTime::everything()),
        )
        .unwrap();
    assert_observed_over(&system, Some(ObservationTime::everything()));

    // A stream observed inside the system's gets the system's.
    system
        .insert_stream(TimeIntervalSequence::from_spans("d", vec![span(0, 1)]))
        .unwrap();
    assert_observed_over(&system, Some(ObservationTime::everything()));
}

#[test]
fn relabelling_removing_and_switching_mode_keep_the_observation_time() {
    let mut system = two_rooms();
    system.relabel("a", "kitchen").unwrap();
    assert_observed_over(&system, Some(observed(0, 30)));
    system.remove_stream("b");
    system.remove_stream("kitchen");
    assert_eq!(system.observation_time(), Some(observed(0, 30)));
    system.set_mode(DatasetMode::Live);
    assert_eq!(system.observation_time(), Some(observed(0, 30)));
}

// Modes

#[test]
fn a_system_starts_in_the_mode_it_is_made_in() {
    assert_eq!(StreamSystem::batch().mode(), DatasetMode::Batch);
    assert_eq!(StreamSystem::live().mode(), DatasetMode::Live);
    assert_eq!(StreamSystem::new(), StreamSystem::batch());
    assert_eq!(StreamSystem::default(), StreamSystem::batch());
    assert_eq!(DatasetMode::default(), DatasetMode::Batch);
    assert_ne!(StreamSystem::live(), StreamSystem::batch());
}

#[test]
fn set_mode_changes_the_mode_and_nothing_else() {
    let mut room = room();
    room.record_batch(batch([(
        "motion",
        vec![point(10, "start"), point(25, "end")],
    )]))
    .unwrap();
    let before = room.clone();

    room.set_mode(DatasetMode::Live);
    assert_eq!(room.mode(), DatasetMode::Live);
    assert_ne!(room, before);
    assert!(room.labels().eq(before.labels()));
    for label in before.labels() {
        assert_eq!(room.get(label), before.get(label), "{label}");
    }

    room.set_mode(DatasetMode::Batch);
    assert_eq!(room, before);

    // The mode is kept by a slice.
    room.set_mode(DatasetMode::Live);
    assert_eq!(room.slice(0..20).mode(), DatasetMode::Live);
}

#[test]
fn a_live_system_answers_every_change_to_its_streams_as_a_batch_one() {
    for_each_seed(property_cases(), |random, _| {
        let stream = stream(random);
        let (mut live, mut batch_system) = (StreamSystem::live(), StreamSystem::batch());

        let inputs = empty_streams();
        let labels: Vec<&str> = inputs.labels().collect();
        for label in &labels {
            let sequence = inputs.get(label).unwrap();
            alike(&mut live, &mut batch_system, |system| {
                system.insert_stream(sequence.clone())
            });
        }
        // A refused insert, under a label the systems hold.
        alike(&mut live, &mut batch_system, |system| {
            system.insert_stream(inputs.get(labels[0]).unwrap().clone())
        });
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(
                live.record_batch(for_live),
                batch_system.record_batch(for_batch)
            );
            agree(&live, &batch_system);
        }
        // A refused batch, into a stream the systems do not hold.
        let into_unknown = || batch([("unknown", vec![interval(0, Some(5))])]);
        assert_eq!(
            live.record_batch(into_unknown()),
            batch_system.record_batch(into_unknown())
        );
        agree(&live, &batch_system);
        alike(&mut live, &mut batch_system, |system| {
            system.record_stream_event(labels[0], interval(0, Some(5)))
        });

        alike(&mut live, &mut batch_system, |system| {
            system.relabel(labels[0], "renamed")
        });
        alike(&mut live, &mut batch_system, |system| {
            system.relabel("unknown", "renamed")
        });
        if stream.from < stream.horizon {
            let window = ObservationTime::new(stream.from, stream.horizon).unwrap();
            alike(&mut live, &mut batch_system, |system| {
                system.observe(&window)
            });
        }
        let held: Vec<String> = live.labels().map(str::to_owned).collect();
        for label in &held {
            alike(&mut live, &mut batch_system, |system| {
                system.remove_stream(label)
            });
        }
        alike(&mut live, &mut batch_system, |system| {
            system.remove_stream("unknown")
        });
        assert!(live.is_empty() && batch_system.is_empty());
    });
}

/// Apply `operation` to a live and a batch system: both must answer alike
/// and be left equal but for their mode.
fn alike<T: PartialEq + std::fmt::Debug>(
    live: &mut StreamSystem,
    batch: &mut StreamSystem,
    operation: impl Fn(&mut StreamSystem) -> T,
) {
    assert_eq!(operation(live), operation(batch));
    agree(live, batch);
}

/// `live` and `batch` are equal but for their mode.
fn agree(live: &StreamSystem, batch: &StreamSystem) {
    assert_eq!(live.mode(), DatasetMode::Live);
    assert_eq!(batch.mode(), DatasetMode::Batch);
    let mut as_batch = live.clone();
    as_batch.set_mode(DatasetMode::Batch);
    assert_eq!(&as_batch, batch);
}

#[test]
fn a_span_inside_a_span_closed_in_the_same_batch_is_accepted_as_in_a_later_one() {
    // Opened at 0, then closed at 10 and `[5, 15)`: in time order the span
    // comes after the close, whether in one batch or cut.
    let mut whole = up_system();
    whole.record_stream_event("up", interval(0, None)).unwrap();
    whole
        .record_batch(batch([(
            "up",
            vec![interval(5, Some(15)), interval(0, Some(10))],
        )]))
        .unwrap();

    let mut cut = up_system();
    cut.record_stream_event("up", interval(0, None)).unwrap();
    cut.record_stream_event("up", interval(0, Some(10)))
        .unwrap();
    cut.record_stream_event("up", interval(5, Some(15)))
        .unwrap();

    assert_eq!(bounds(whole.intervals("up").unwrap()), [(0, 15)]);
    assert_eq!(whole, cut);
}

#[test]
fn evaluating_an_expression_reads_the_streams_as_the_sequences_engine_does() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::from_spans("a", vec![span(0, 10)]))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::from_spans("b", vec![span(3, 9)]))
        .unwrap();
    system
        .insert_stream(TimePointSequence::from_events(
            "p",
            vec![TimePointEvent::new(5, 1.5_f64)],
        ))
        .unwrap();
    let before = system.clone();
    let streams: Vec<Sequence> = system
        .labels()
        .map(|label| system.get(label).unwrap().clone())
        .collect();

    let difference = Expression::leaf("a")
        .and(!Expression::leaf("b"))
        .transform(2, 5);
    let streams = SequenceBindings::new(&streams).unwrap();
    let result = system.evaluate(&difference).unwrap();
    assert_eq!(Ok(&result), difference.evaluate(&streams).as_ref());
    assert_eq!(result.label(), "transform(a ∧ ¬b, 2, 5)");

    let earlier = Expression::leaf("p").shift(-3);
    assert_eq!(system.evaluate(&earlier), earlier.evaluate(&streams));
    assert_eq!(
        system.evaluate(&Expression::leaf("z")),
        Err(EvaluationError::Shape(vec![ShapeError::UnknownStream {
            name: "z".to_owned()
        }]))
    );
    assert_eq!(system, before);
}

#[test]
fn inserting_a_result_widens_the_system_unless_it_is_narrowed_first() {
    let window = observed(0, 100);
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::new("b"))
        .unwrap();
    system
        .record_batch(batch([
            ("a", vec![interval(0, Some(10))]),
            ("b", vec![interval(5, Some(30))]),
        ]))
        .unwrap();
    system.set_observation_time(window).unwrap();
    let result = system
        .evaluate(&Expression::leaf("a").and(Expression::leaf("b")))
        .unwrap();
    assert_eq!(
        result.observation_time(),
        Some(ObservationTime::everything())
    );

    // As it is: every stream is observed over the whole range, and reads
    // known inactive where nothing was recording.
    let mut widened = system.clone();
    widened.insert_stream(result.clone()).unwrap();
    assert_observed_over(&widened, Some(ObservationTime::everything()));
    let a = widened.intervals("a").unwrap();
    assert!(a.is_observed(500) && !a.contains(500));

    // Narrowed to the system's window first: the system keeps its own.
    system
        .insert_stream(result.with_observation_time(window))
        .unwrap();
    assert_observed_over(&system, Some(window));
    assert_eq!(system.intervals("a ∧ b").unwrap()[0].bounds(), (5, 10));
    assert!(!system.intervals("a").unwrap().is_observed(500));
}

// Deriving streams

/// A system observed over `[0, 100)`: `a` recording `[0, 10)`, `b`
/// `[5, 30)`, and `p`, float points at 5 and 60.
fn derivable() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::new("b"))
        .unwrap();
    system
        .insert_stream(TimePointSequence::<f64>::new("p"))
        .unwrap();
    system
        .record_batch(batch([
            ("a", vec![interval(0, Some(10))]),
            ("b", vec![interval(5, Some(30))]),
            ("p", vec![point(5, 1.5_f64), point(60, 2.5_f64)]),
        ]))
        .unwrap();
    system.set_observation_time(observed(0, 100)).unwrap();
    system
}

fn output(name: &str, expression: Expression) -> (String, Expression) {
    (name.to_owned(), expression)
}

#[test]
fn derive_inserts_every_output_narrowed_to_the_system_observation_time() {
    let window = observed(0, 100);
    let mut system = derivable();
    let before = system.clone();
    let both = Expression::leaf("a").and(Expression::leaf("b"));
    let not_a = !Expression::leaf("a");
    let later = Expression::leaf("p").shift(50);

    system
        .derive([
            output("both", both.clone()),
            output("not a", not_a.clone()),
            output("later", later.clone()),
        ])
        .unwrap();

    assert_observed_over(&system, Some(window));
    assert_eq!(system.len(), before.len() + 3);
    for (name, expression) in [("both", both), ("not a", not_a), ("later", later)] {
        let mut expected = before
            .evaluate(&expression)
            .unwrap()
            .with_observation_time(window);
        expected.set_label(name);
        assert_eq!(system.get(name), Some(&expected), "{name}");
    }
    assert_eq!(system.intervals("both").unwrap()[0].bounds(), (5, 10));
    // `¬a` is cut to the window rather than reaching the end of time.
    let not_a = system.intervals("not a").unwrap();
    assert_eq!(not_a.len(), 1);
    assert_eq!(not_a[0].bounds(), (10, 100));
    assert!(!not_a.is_observed(100));
    // The point shifted to 110 is outside the window and dropped.
    let later = system.points::<f64>("later").unwrap();
    assert_eq!(later.len(), 1);
    assert_eq!(later[0].timestamp(), 55);
    // The streams read are untouched.
    for label in before.labels() {
        assert_eq!(system.get(label), before.get(label), "{label}");
    }
}

#[test]
fn derive_outputs_read_the_streams_and_not_each_other() {
    let mut system = derivable();
    system
        .derive([output("copy of a", Expression::leaf("a"))])
        .unwrap();
    let mut copy = system.get("a").unwrap().clone();
    copy.set_label("copy of a");
    assert_eq!(system.get("copy of a"), Some(&copy));

    let before = system.clone();
    assert_eq!(
        system.derive([
            output("x", !Expression::leaf("a")),
            output("y", !Expression::leaf("x")),
        ]),
        Err(DeriveError::Evaluation(EvaluationError::Shape(vec![
            ShapeError::UnknownStream {
                name: "x".to_owned()
            }
        ])))
    );
    assert_eq!(system, before);
}

#[test]
fn derive_changes_nothing_on_any_error() {
    let mut system = derivable();
    let before = system.clone();

    assert_eq!(
        system.derive([
            output("fresh", !Expression::leaf("a")),
            output("b", !Expression::leaf("a")),
        ]),
        Err(DeriveError::Duplicate {
            label: "b".to_owned()
        })
    );
    assert_eq!(system, before);

    assert_eq!(
        system.derive([
            output("twice", !Expression::leaf("a")),
            output("twice", !Expression::leaf("b")),
        ]),
        Err(DeriveError::Evaluation(EvaluationError::Shape(vec![
            ShapeError::DuplicateOutput {
                name: "twice".to_owned()
            }
        ])))
    );
    assert_eq!(system, before);

    assert_eq!(
        system.derive([
            output("fine", !Expression::leaf("a")),
            output("unknown", Expression::leaf("z").and(Expression::leaf("a"))),
        ]),
        Err(DeriveError::Evaluation(EvaluationError::Shape(vec![
            ShapeError::UnknownStream {
                name: "z".to_owned()
            }
        ])))
    );
    assert_eq!(system, before);

    // The first taken name in the order given, not in label order.
    assert_eq!(
        system.derive([
            output("p", !Expression::leaf("a")),
            output("a", !Expression::leaf("b")),
        ]),
        Err(DeriveError::Duplicate {
            label: "p".to_owned()
        })
    );
    assert_eq!(system, before);

    // A taken name is reported before a name given twice and an unknown leaf.
    assert_eq!(
        system.derive([
            output("twice", !Expression::leaf("a")),
            output("b", !Expression::leaf("a")),
            output("twice", Expression::leaf("z")),
        ]),
        Err(DeriveError::Duplicate {
            label: "b".to_owned()
        })
    );
    assert_eq!(system, before);

    // An open span in `a`: operators refuse it when evaluating.
    system.record_stream_event("a", interval(50, None)).unwrap();
    let open = system.clone();
    let refused = system.derive([
        output("fine", Expression::leaf("p").shift(1)),
        output("not a", !Expression::leaf("a")),
    ]);
    assert!(
        matches!(
            refused,
            Err(DeriveError::Evaluation(EvaluationError::Operator(_)))
        ),
        "{refused:?}"
    );
    assert_eq!(system, open);
}

#[test]
fn derive_over_a_system_observed_over_no_instant_gives_empty_unobserved_results() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimePointSequence::<i64>::new("p"))
        .unwrap();

    system
        .derive([
            output("not a", !Expression::leaf("a")),
            output("later", Expression::leaf("p").shift(3)),
        ])
        .unwrap();

    assert_observed_over(&system, None);
    let not_a = system.intervals("not a").unwrap();
    assert!(not_a.is_empty());
    assert_eq!(not_a.label(), "not a");
    assert!(system.points::<i64>("later").unwrap().is_empty());
}

#[test]
fn derive_in_live_mode_inserts_every_output_narrowed_as_in_batch_mode() {
    let mut system = StreamSystem::live();
    system
        .insert_stream(TimeIntervalSequence::new("a"))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::new("b"))
        .unwrap();
    system
        .record_batch(batch([
            ("a", vec![interval(0, Some(10)), interval(20, None)]),
            ("b", vec![interval(5, Some(15))]),
        ]))
        .unwrap();
    let window = observed(0, 40);
    system.set_observation_time(window).unwrap();
    assert!(system.intervals("a").unwrap().is_open());

    system
        .derive([
            output("not b", !Expression::leaf("b")),
            output("copy of a", Expression::leaf("a")),
        ])
        .unwrap();

    assert_eq!(system.mode(), DatasetMode::Live);
    assert_observed_over(&system, Some(window));
    let not_b: Vec<(i64, i64)> = system
        .intervals("not b")
        .unwrap()
        .iter()
        .map(|span| span.bounds())
        .collect();
    assert_eq!(not_b, [(0, 5), (15, 40)]);
    let mut copy = system.get("a").unwrap().clone();
    copy.set_label("copy of a");
    assert_eq!(system.get("copy of a"), Some(&copy));
    assert!(system.intervals("copy of a").unwrap().is_open());
}

#[test]
fn derive_with_no_outputs_changes_nothing() {
    let mut system = derivable();
    let before = system.clone();
    system.derive([]).unwrap();
    assert_eq!(system, before);

    let mut empty = StreamSystem::live();
    empty.derive([]).unwrap();
    assert_eq!(empty, StreamSystem::live());
}

#[test]
fn derive_errors_describe_themselves_and_their_source() {
    let duplicate = DeriveError::Duplicate {
        label: "b".to_owned(),
    };
    assert_eq!(
        duplicate.to_string(),
        "the system already holds a stream labelled `b`, the name of an output"
    );
    assert!(duplicate.source().is_none());

    let cause = EvaluationError::UnknownStream {
        name: "z".to_owned(),
    };
    let evaluation = DeriveError::Evaluation(cause.clone());
    assert_eq!(
        evaluation.to_string(),
        format!("the outputs do not evaluate: {cause}")
    );
    assert_eq!(
        evaluation.source().map(ToString::to_string),
        Some(cause.to_string())
    );
    let keys: HashSet<DeriveError> = [duplicate.clone(), evaluation, duplicate].into();
    assert_eq!(keys.len(), 2);
}
