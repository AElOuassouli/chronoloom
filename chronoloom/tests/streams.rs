//! The streams of a stream system: labels, recording and slicing.

#[path = "common/random.rs"]
mod common;
#[path = "common/observed_over.rs"]
mod observed_over;
#[path = "common/open_spans.rs"]
mod open_spans;

use std::collections::BTreeMap;
use std::ops::Bound;

use chronoloom::primitives::{Event, IntervalError, TimeIntervalEvent, TimePointEvent, Value};
use chronoloom::sequences::{
    DType, ObservationTime, SequenceDescription, SequenceError, TimeIntervalSequence,
    TimePointSequence, Unit,
};
use chronoloom::stream_system::{DatasetMode, StreamSystem};
use chronoloom::stream_system::{PointValue, RecordError, Sequence};

use observed_over::ObservedOver;
use open_spans::{assert_open_span_observed, maybe_open_timeline};

/// A span that is known to be valid.
fn span(start: i64, end: i64) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).expect("test spans are valid")
}

/// A point sequence for `label` holding `(timestamp, value)` pairs.
fn points<T>(label: &str, events: impl IntoIterator<Item = (i64, T)>) -> TimePointSequence<T> {
    TimePointSequence::from_events(
        label,
        events
            .into_iter()
            .map(|(timestamp, value)| TimePointEvent::new(timestamp, value))
            .collect(),
    )
}

/// Add `sequence` to `system` under its label.
fn insert(system: &mut StreamSystem, sequence: impl Into<Sequence>) {
    system
        .insert_stream(sequence)
        .expect("the label is not held yet");
}

/// Events by the label of the stream they go to.
fn batch<const N: usize>(entries: [(&str, Vec<Event>); N]) -> BTreeMap<String, Vec<Event>> {
    entries
        .into_iter()
        .map(|(label, events)| (label.to_owned(), events))
        .collect()
}

/// A span as an interval event.
const fn spanned(start: i64, end: i64) -> Event {
    Event::Interval {
        start,
        end: Some(end),
    }
}

/// A system with an `f64` temperature, a `String` log, and an `up` timeline,
/// all empty.
fn machine() -> StreamSystem {
    let mut machine = StreamSystem::batch();
    insert(&mut machine, TimePointSequence::<f64>::new("temperature"));
    insert(&mut machine, TimePointSequence::<String>::new("log"));
    insert(&mut machine, TimeIntervalSequence::new("up"));

    machine
}

/// The timestamps the point sequence labelled `label` holds, in order.
fn timestamps<T: PointValue>(system: &StreamSystem, label: &str) -> Vec<i64> {
    system
        .points::<T>(label)
        .expect("the sequence exists with this value type")
        .iter()
        .map(TimePointEvent::timestamp)
        .collect()
}

/// The bounds the timeline labelled `label` holds, in order.
fn bounds(system: &StreamSystem, label: &str) -> Vec<(i64, i64)> {
    system
        .intervals(label)
        .expect("the timeline exists")
        .iter()
        .map(TimeIntervalEvent::bounds)
        .collect()
}

fn unknown(label: &str) -> RecordError {
    RecordError::Unknown {
        stream: label.to_owned(),
    }
}

fn refused(label: &str, error: SequenceError) -> RecordError {
    RecordError::Refused {
        stream: label.to_owned(),
        error,
    }
}

#[test]
fn a_new_system_holds_nothing() {
    let system = StreamSystem::batch();

    assert!(system.is_empty());
    assert_eq!(system.len(), 0);
    assert_eq!(system.labels().count(), 0);
    assert_eq!(system, StreamSystem::default());
}

#[test]
fn streams_of_both_shapes_and_several_value_types_sit_together() {
    let system = machine();

    assert_eq!(system.len(), 3);
    assert!(system.contains("temperature"));
    assert!(system.points::<f64>("temperature").is_some());
    assert!(system.points::<String>("log").is_some());
    assert!(system.intervals("up").is_some());
}

#[test]
fn iteration_is_in_label_order_however_the_system_was_built() {
    let system = machine();
    let labels: Vec<&str> = system.labels().collect();

    assert_eq!(labels, ["log", "temperature", "up"]);
}

#[test]
fn typed_reads_refuse_the_wrong_type_shape_or_label() {
    let system = machine();

    assert!(system.points::<i64>("temperature").is_none());
    assert!(system.points::<f64>("up").is_none());
    assert!(system.intervals("temperature").is_none());
    assert!(system.points::<f64>("humidity").is_none());
    assert!(system.get("humidity").is_none());
}

#[test]
fn a_derived_timeline_is_found_under_its_default_label() {
    let a = TimeIntervalSequence::from_spans("A", vec![span(0, 10)])
        .with_observation_time(ObservationTime::everything());
    let b = TimeIntervalSequence::from_spans("B", vec![span(20, 30)])
        .with_observation_time(ObservationTime::everything());

    let mut system = StreamSystem::batch();
    insert(&mut system, a.union(&b));
    insert(&mut system, a.transform(1, 2).expect("no overflow"));

    assert!(system.labels().eq(["A ∪ B", "A[1, 2]"]));
    assert_eq!(bounds(&system, "A ∪ B"), [(0, 10), (20, 30)]);
    assert_eq!(
        system.intervals("A[1, 2]").map(TimeIntervalSequence::label),
        Some("A[1, 2]")
    );
}

#[test]
fn every_key_is_the_label_of_its_sequence() {
    let mut system = machine();
    system.relabel("up", "uptime").unwrap();
    insert(&mut system, points("count", [(1, 1_i64)]));
    for label in system.labels() {
        assert_eq!(system.get(label).map(Sequence::label), Some(label));
    }
}

#[test]
fn relabel_changes_the_label_and_keeps_the_data() -> Result<(), RecordError> {
    let mut system = machine();
    system.record_stream_event(
        "temperature",
        Event::Point(TimePointEvent::new(10, Value::from(21.5))),
    )?;
    system.record_stream_event("up", spanned(0, 10))?;

    system.relabel("temperature", "air temperature")?;
    system.relabel("up", String::from("uptime"))?;

    assert_eq!(
        system.get("air temperature").map(Sequence::label),
        Some("air temperature")
    );
    assert_eq!(system.get("uptime").map(Sequence::label), Some("uptime"));
    assert_eq!(timestamps::<f64>(&system, "air temperature"), [10]);
    assert_eq!(bounds(&system, "uptime"), [(0, 10)]);
    assert!(system.get("temperature").is_none() && system.get("up").is_none());
    assert_eq!(system.len(), 3);
    Ok(())
}

#[test]
fn relabelling_an_unknown_label_changes_nothing() {
    let mut system = machine();
    let before = system.clone();

    assert_eq!(
        system.relabel("humidity", "wetness"),
        Err(unknown("humidity"))
    );
    assert_eq!(system, before);
}

#[test]
fn equality_compares_labels_and_data() {
    let mut one = StreamSystem::batch();
    insert(&mut one, points("a", [(10, 1)]));
    let mut other_label = StreamSystem::batch();
    insert(&mut other_label, points("b", [(10, 1)]));
    let mut other_data = StreamSystem::batch();
    insert(&mut other_data, points("a", [(11, 1)]));

    assert_ne!(one, other_label);
    assert_ne!(one, other_data);
    assert_eq!(one, one.clone());
}

#[test]
fn inserting_under_a_held_label_is_refused_and_keeps_the_stream() {
    let mut system = StreamSystem::batch();
    insert(&mut system, points("temperature", [(10, 1.0_f64)]));
    let before = system.clone();

    assert_eq!(
        system.insert_stream(points("temperature", [(20, 2.0_f64)])),
        Err(RecordError::Duplicate {
            stream: "temperature".to_owned()
        })
    );
    assert_eq!(system, before);
    assert_eq!(timestamps::<f64>(&system, "temperature"), [10]);
}

#[test]
fn remove_takes_the_stream_out() {
    let mut system = machine();

    let removed = system.remove_stream("up").expect("the timeline exists");

    assert!(removed.as_time_interval().is_some());
    assert!(!system.contains("up"));
    assert_eq!(system.remove_stream("up"), None);
    assert_eq!(system.len(), 2);
}

#[test]
fn recorded_points_stay_in_time_order() {
    let mut system = machine();

    for timestamp in [10, 30, 20] {
        system
            .record_stream_event(
                "temperature",
                Event::Point(TimePointEvent::new(timestamp, Value::from(0.0))),
            )
            .expect("the stream holds f64 points");
    }

    assert_eq!(timestamps::<f64>(&system, "temperature"), [10, 20, 30]);
}

#[test]
fn recorded_spans_merge() -> Result<(), RecordError> {
    let mut system = machine();

    for (start, end) in [(0, 5), (5, 9), (20, 30)] {
        system.record_stream_event("up", spanned(start, end))?;
    }

    assert_eq!(bounds(&system, "up"), [(0, 9), (20, 30)]);
    Ok(())
}

#[test]
fn recording_for_an_unknown_label_creates_nothing() {
    let mut system = machine();
    let before = system.clone();

    let refusal = system.record_stream_event(
        "humidity",
        Event::Point(TimePointEvent::new(10, Value::from(0.4))),
    );

    assert_eq!(refusal, Err(unknown("humidity")));
    assert_eq!(system, before);
}

#[test]
fn recording_the_wrong_shape_is_refused() {
    let mut system = machine();
    let before = system.clone();

    assert_eq!(
        system.record_stream_event(
            "up",
            Event::Point(TimePointEvent::new(10, Value::from(true)))
        ),
        Err(refused("up", SequenceError::ShapeMismatch))
    );
    assert_eq!(
        system.record_stream_event("temperature", spanned(0, 10)),
        Err(refused("temperature", SequenceError::ShapeMismatch))
    );
    assert_eq!(system, before);
}

#[test]
fn recording_the_wrong_value_type_is_refused() {
    let mut system = machine();
    let before = system.clone();

    let refusal = system.record_stream_event(
        "temperature",
        Event::Point(TimePointEvent::new(10, Value::from(21_i64))),
    );

    assert_eq!(
        refusal,
        Err(refused(
            "temperature",
            SequenceError::DTypeMismatch {
                expected: DType::Float,
                found: DType::Integer,
            }
        ))
    );
    assert_eq!(system, before);
}

/// An empty stream of each dtype, with the dtype, by name.
fn one_stream_of_each_dtype() -> [(DType, Sequence); 4] {
    [
        (
            DType::Bool,
            TimePointSequence::<bool>::new("reading").into(),
        ),
        (
            DType::Integer,
            TimePointSequence::<i64>::new("reading").into(),
        ),
        (
            DType::Float,
            TimePointSequence::<f64>::new("reading").into(),
        ),
        (
            DType::Text,
            TimePointSequence::<String>::new("reading").into(),
        ),
    ]
}

/// A point of `dtype`.
fn one_point_of(dtype: DType) -> Event {
    let value = match dtype {
        DType::Bool => Value::from(true),
        DType::Integer => Value::from(1_i64),
        DType::Float => Value::from(1.0),
        DType::Text => Value::from("one"),
        _ => unreachable!("the tests cover the four dtypes"),
    };
    Event::Point(TimePointEvent::new(10, value))
}

#[test]
fn a_point_of_another_dtype_is_refused_for_every_pair_of_dtypes() {
    for (expected, stream) in one_stream_of_each_dtype() {
        for (found, _) in one_stream_of_each_dtype() {
            let mut system = StreamSystem::batch();
            insert(&mut system, stream.clone());
            let before = system.clone();

            let recorded = system.record_batch(batch([("reading", vec![one_point_of(found)])]));

            if expected == found {
                assert_eq!(recorded, Ok(()));
                assert_eq!(system.get("reading").map(Sequence::len), Some(1));
            } else {
                assert_eq!(
                    recorded,
                    Err(refused(
                        "reading",
                        SequenceError::DTypeMismatch { expected, found }
                    ))
                );
                assert_eq!(system, before);
            }
        }
    }
}

#[test]
fn record_errors_describe_themselves() {
    assert_eq!(
        unknown("humidity").to_string(),
        "no stream labelled `humidity` in the system"
    );
    assert_eq!(
        RecordError::Duplicate {
            stream: String::from("door")
        }
        .to_string(),
        "the system already holds a stream labelled `door`"
    );
    assert_eq!(
        refused(
            "temperature",
            SequenceError::DTypeMismatch {
                expected: DType::Float,
                found: DType::Text,
            }
        )
        .to_string(),
        "the stream `temperature` refused the events: the sequence holds float values, not text"
    );
}

#[test]
fn a_batch_lands_in_the_stream_for_each_label() -> Result<(), RecordError> {
    let mut system = machine();

    system.record_batch(batch([
        (
            "temperature",
            vec![
                Event::Point(TimePointEvent::new(11, Value::from(2.0))),
                Event::Point(TimePointEvent::new(10, Value::from(1.0))),
            ],
        ),
        (
            "log",
            vec![Event::Point(TimePointEvent::new(10, Value::from("boot")))],
        ),
        ("up", vec![spanned(5, 10), spanned(0, 5)]),
    ]))?;

    assert_eq!(timestamps::<f64>(&system, "temperature"), [10, 11]);
    assert_eq!(timestamps::<String>(&system, "log"), [10]);
    assert_eq!(bounds(&system, "up"), [(0, 10)]);
    Ok(())
}

#[test]
fn an_empty_batch_records_nothing_in_the_system() -> Result<(), RecordError> {
    let mut system = machine();
    let before = system.clone();

    system.record_batch(BTreeMap::new())?;
    system.record_batch(batch([("up", vec![])]))?;

    assert_eq!(system, before);
    Ok(())
}

#[test]
fn one_bad_list_rejects_the_whole_batch() {
    let bad_lists: [(&str, Event, RecordError); 3] = [
        (
            "humidity",
            Event::Point(TimePointEvent::new(10, Value::from(0.4))),
            unknown("humidity"),
        ),
        (
            "temperature",
            spanned(0, 10),
            refused("temperature", SequenceError::ShapeMismatch),
        ),
        (
            "log",
            Event::Point(TimePointEvent::new(10, Value::from(1_i64))),
            refused(
                "log",
                SequenceError::DTypeMismatch {
                    expected: DType::Text,
                    found: DType::Integer,
                },
            ),
        ),
    ];

    for (label, event, refusal) in bad_lists {
        let mut system = machine();
        let before = system.clone();

        let mut events = batch([
            (
                "temperature",
                vec![Event::Point(TimePointEvent::new(10, Value::from(21.5)))],
            ),
            ("up", vec![spanned(0, 10)]),
        ]);
        events.entry(label.to_owned()).or_default().push(event);

        assert_eq!(system.record_batch(events), Err(refusal));
        assert_eq!(system, before);
    }
}

#[test]
fn a_batch_reports_an_unknown_label_before_any_refusal() {
    let mut system = machine();

    let events = batch([
        ("temperature", vec![spanned(0, 10)]),
        (
            "humidity",
            vec![Event::Point(TimePointEvent::new(10, Value::from(0.4)))],
        ),
    ]);

    assert_eq!(system.record_batch(events), Err(unknown("humidity")));
}

#[test]
fn equality_ignores_insertion_order() {
    let timeline = || TimeIntervalSequence::from_spans("b", vec![span(0, 10)]);

    let mut forward = StreamSystem::batch();
    insert(&mut forward, points("a", [(10, 1.0_f64)]));
    insert(&mut forward, timeline());
    let mut backward = StreamSystem::batch();
    insert(&mut backward, timeline());
    insert(&mut backward, points("a", [(10, 1.0_f64)]));

    assert_eq!(forward, backward);
}

#[test]
fn same_label_with_another_value_type_is_not_equal() {
    let mut floats = StreamSystem::batch();
    insert(&mut floats, TimePointSequence::<f64>::new("reading"));
    let mut integers = StreamSystem::batch();
    insert(&mut integers, TimePointSequence::<i64>::new("reading"));

    assert_ne!(floats, integers);
}

#[test]
fn a_clone_is_equal_and_independent() -> Result<(), RecordError> {
    let original = machine();
    let mut copy = original.clone();
    assert_eq!(copy, original);

    copy.record_stream_event(
        "temperature",
        Event::Point(TimePointEvent::new(10, Value::from(1.0))),
    )?;

    assert_ne!(copy, original);
    assert_eq!(
        timestamps::<f64>(&original, "temperature"),
        Vec::<i64>::new()
    );
    Ok(())
}

#[test]
fn each_dtype_gets_the_variant_named_after_it() {
    for (dtype, stream) in one_stream_of_each_dtype() {
        let variant = match &stream {
            Sequence::Bool(_) => DType::Bool,
            Sequence::Integer(_) => DType::Integer,
            Sequence::Float(_) => DType::Float,
            Sequence::Text(_) => DType::Text,
            other => unreachable!("{other:?} is no point sequence"),
        };
        assert_eq!(variant, dtype);
    }
    assert!(matches!(
        Sequence::from(TimeIntervalSequence::new("up")),
        Sequence::Interval(_)
    ));
}

#[test]
fn a_point_value_type_names_its_dtype() {
    assert_eq!(<bool as PointValue>::DTYPE, DType::Bool);
    assert_eq!(<i64 as PointValue>::DTYPE, DType::Integer);
    assert_eq!(<f64 as PointValue>::DTYPE, DType::Float);
    assert_eq!(<String as PointValue>::DTYPE, DType::Text);
}

#[test]
fn a_sequence_knows_the_dtype_of_its_points_and_a_timeline_has_none() {
    for (dtype, stream) in one_stream_of_each_dtype() {
        assert_eq!(stream.dtype(), Some(dtype));
    }
    assert_eq!(
        Sequence::from(TimeIntervalSequence::new("up")).dtype(),
        None
    );
    assert_eq!(
        Sequence::from(TimeIntervalSequence::from_spans("up", vec![span(0, 10)])).dtype(),
        None
    );
}

#[test]
fn sequences_of_different_variants_are_never_equal_even_empty() {
    let timeline = || Sequence::from(TimeIntervalSequence::new("reading"));
    for (left_dtype, left) in one_stream_of_each_dtype() {
        for (right_dtype, right) in one_stream_of_each_dtype() {
            assert_eq!(left == right, left_dtype == right_dtype);
        }
        assert!(left.is_empty());
        assert_ne!(left, timeline());
        assert_ne!(timeline(), left);
    }
    assert_eq!(timeline(), timeline());
}

#[test]
fn reading_points_of_the_wrong_type_gives_nothing() {
    let readings = Sequence::from(points("reading", [(10, 1.0_f64)]));
    assert!(readings.as_time_point::<bool>().is_none());
    assert!(readings.as_time_point::<i64>().is_none());
    assert!(readings.as_time_point::<String>().is_none());
    assert_eq!(
        readings.as_time_point::<f64>(),
        Some(&points("reading", [(10, 1.0_f64)]))
    );

    let timeline = Sequence::from(TimeIntervalSequence::new("up"));
    assert!(timeline.as_time_point::<bool>().is_none());
    assert!(timeline.as_time_point::<i64>().is_none());
    assert!(timeline.as_time_point::<f64>().is_none());
    assert!(timeline.as_time_point::<String>().is_none());
}

#[test]
fn a_sequence_moves_back_into_its_points_or_returns_itself() {
    let sequence = Sequence::from(points("reading", [(10, 1.0_f64)]));
    assert_eq!(sequence.label(), "reading");
    assert_eq!(sequence.len(), 1);
    assert!(!sequence.is_empty());

    let sequence = sequence
        .into_time_point::<i64>()
        .expect_err("the values are f64, not i64");
    let sequence = sequence
        .into_time_point::<String>()
        .expect_err("the values are f64, not String");
    assert_eq!(sequence, Sequence::from(points("reading", [(10, 1.0_f64)])));
    let typed = sequence
        .into_time_point::<f64>()
        .expect("the values are f64");
    assert_eq!(typed, points("reading", [(10, 1.0_f64)]));

    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
    let timeline = Sequence::from(up.clone())
        .into_time_point::<bool>()
        .expect_err("a timeline holds no points");
    assert_eq!(timeline, Sequence::from(up));
}

#[test]
fn set_label_on_a_sequence_keeps_its_data() -> Result<(), IntervalError> {
    let spans = vec![
        TimeIntervalEvent::span(0, 5)?,
        TimeIntervalEvent::span(10, 15)?,
    ];
    let mut timeline = Sequence::from(TimeIntervalSequence::from_spans("up", spans.clone()));
    let mut readings = Sequence::from(points("reading", [(10, 1_i64), (20, 3)]));

    timeline.set_label("uptime");
    readings.set_label(String::from("count ∪ more"));

    assert_eq!(timeline.label(), "uptime");
    assert_eq!(timeline.len(), 2);
    assert_eq!(
        timeline
            .as_time_interval()
            .map(TimeIntervalSequence::as_slice),
        Some(spans.as_slice())
    );
    assert_eq!(readings.label(), "count ∪ more");
    assert_eq!(readings.len(), 2);
    let events: Vec<(i64, i64)> = readings
        .as_time_point::<i64>()
        .expect("the readings are integers")
        .iter()
        .map(|event| (event.timestamp(), *event.value()))
        .collect();
    assert_eq!(events, [(10, 1), (20, 3)]);
    Ok(())
}

#[test]
fn set_unit_on_a_sequence_reaches_the_sequence_inside() -> Result<(), IntervalError> {
    let mut timeline = Sequence::from(TimeIntervalSequence::from_spans(
        "up",
        vec![TimeIntervalEvent::span(0, 5)?],
    ));
    let mut readings = Sequence::from(points("reading", [(10, 1_i64)]));
    assert_eq!(timeline.unit(), None);
    assert_eq!(readings.unit(), None);

    timeline.set_unit(Some(Unit::Seconds));
    readings.set_unit(Some(Unit::Milliseconds));

    assert_eq!(timeline.unit(), Some(Unit::Seconds));
    assert_eq!(
        timeline.as_time_interval().map(TimeIntervalSequence::unit),
        Some(Some(Unit::Seconds))
    );
    assert_eq!(readings.unit(), Some(Unit::Milliseconds));
    assert_eq!(
        readings.as_time_point::<i64>().map(TimePointSequence::unit),
        Some(Some(Unit::Milliseconds))
    );
    assert_ne!(readings, Sequence::from(points("reading", [(10, 1_i64)])));

    readings.set_unit(None);
    assert_eq!(readings, Sequence::from(points("reading", [(10, 1_i64)])));
    Ok(())
}

#[test]
fn a_sequence_reports_its_shape_and_size() -> Result<(), IntervalError> {
    let timeline = Sequence::from(TimeIntervalSequence::from_spans(
        "up",
        vec![
            TimeIntervalEvent::span(0, 5)?,
            TimeIntervalEvent::span(10, 15)?,
        ],
    ));
    let readings = Sequence::from(points("reading", [(10, 1_i64), (10, 2), (20, 3)]));

    assert_eq!(timeline.len(), 2);
    assert_eq!(readings.len(), 3);
    assert_eq!(readings.label(), "reading");
    assert!(readings.as_time_interval().is_none());
    assert!(timeline.as_time_point::<i64>().is_none());
    Ok(())
}

#[test]
fn with_observation_time_narrows_a_point_sequence_of_every_dtype() {
    let window = ObservationTime::new(0, 20).unwrap();
    for (dtype, mut sequence) in one_stream_of_each_dtype() {
        let Event::Point(recorded) = one_point_of(dtype) else {
            unreachable!("one_point_of gives a point");
        };
        let events = [-5, 0, 10, 19, 20, 50].map(|timestamp| {
            Event::Point(TimePointEvent::new(timestamp, recorded.value().clone()))
        });
        sequence.record_batch(events).unwrap();

        let narrowed = sequence.clone().with_observation_time(window);

        assert_eq!(narrowed.dtype(), Some(dtype));
        assert_eq!(narrowed.label(), "reading");
        assert_eq!(narrowed.observation_time(), Some(window));
        assert_eq!(narrowed.len(), 3, "{dtype:?}: 0, 10 and 19 stay");
        let expected = match sequence {
            Sequence::Bool(points) => Sequence::from(points.with_observation_time(window)),
            Sequence::Integer(points) => Sequence::from(points.with_observation_time(window)),
            Sequence::Float(points) => Sequence::from(points.with_observation_time(window)),
            Sequence::Text(points) => Sequence::from(points.with_observation_time(window)),
            other => unreachable!("{} is a point sequence", other.label()),
        };
        assert_eq!(narrowed, expected);
    }
}

#[test]
fn with_observation_time_narrows_a_timeline_and_settles_its_open_span() {
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_batch([
        interval(-10, Some(5)),
        interval(8, Some(12)),
        interval(15, None),
    ])
    .unwrap();

    // The window ends after the open span starts: it stays open.
    let narrowed = up
        .clone()
        .with_observation_time(ObservationTime::new(0, 20).unwrap());
    assert_eq!(
        narrowed.observation_time(),
        ObservationTime::new(0, 20).ok()
    );
    assert_eq!(
        Some(&narrowed),
        up.as_time_interval()
            .cloned()
            .map(|timeline| Sequence::Interval(
                timeline.with_observation_time(ObservationTime::new(0, 20).unwrap())
            ))
            .as_ref()
    );
    assert_eq!(narrowed.as_time_interval().unwrap().open_start(), Some(15));

    // The window ends before the open span starts: it is closed and cut.
    let closed = up.with_observation_time(ObservationTime::new(0, 10).unwrap());
    assert_eq!(sequence_bounds(&closed), [(0, 5), (8, 10)]);
    assert!(!closed.as_time_interval().unwrap().is_open());
}

#[test]
fn a_system_can_move_between_threads() {
    fn assert_send_and_sync<T: Send + Sync>() {}

    assert_send_and_sync::<StreamSystem>();
}

fn described_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    insert(
        &mut system,
        TimeIntervalSequence::from_spans("up", vec![span(0, 10)]),
    );
    insert(&mut system, points("temperature", [(2, 1.5_f64), (8, 2.5)]));
    system
}

#[test]
fn slicing_a_system_cuts_every_stream_and_keeps_labels() {
    let system = described_system();
    let sliced = system.slice(5..);

    let up = sliced.intervals("up").unwrap();
    assert_eq!(up.iter().map(|s| s.bounds()).collect::<Vec<_>>(), [(5, 10)]);
    assert_eq!(up.label(), "up");
    assert!(!up.is_observed(4) && up.is_observed(5));

    let temperature = sliced.points::<f64>("temperature").unwrap();
    assert_eq!(temperature.len(), 1);
    assert_eq!(temperature.label(), "temperature");
}

#[test]
fn slicing_with_unbounded_or_reversed_ranges() {
    let system = described_system();
    assert_eq!(system.slice(..), system);
    assert_eq!(system.slice(..=i64::MAX), system);

    let nothing = system.slice((Bound::Included(7), Bound::Excluded(3)));
    assert!(nothing.intervals("up").unwrap().is_empty());
    assert!(!nothing.intervals("up").unwrap().is_observed(5));
    assert!(nothing.points::<f64>("temperature").unwrap().is_empty());
}

#[test]
fn observing_narrows_every_stream() {
    let observation_time = ObservationTime::new(0, 5).unwrap();
    for live in [false, true] {
        let mut system = described_system();
        if live {
            system.set_mode(DatasetMode::Live);
        }
        assert_eq!(system.observe(&observation_time), Ok(()));
        assert_eq!(system.intervals("up").unwrap().active_duration(), 5);
        assert_eq!(system.points::<f64>("temperature").unwrap().len(), 1);

        // The same as a system of the narrowed sequences, inserted one by one.
        let mut up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
        up.observe(&observation_time);
        let mut temperature = points("temperature", [(2, 1.5_f64), (8, 2.5)]);
        temperature.observe(&observation_time);
        let mut expected = if live {
            StreamSystem::live()
        } else {
            StreamSystem::batch()
        };
        insert(&mut expected, up);
        insert(&mut expected, temperature);
        assert_eq!(system, expected);
    }
}

// Recording events into a sequence

/// A point event carrying `value`.
fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

/// An interval event from `start`, ending at `end` when it is closed.
fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

/// Record `values`, out of time order, into an empty point sequence of their
/// type, and check they are read back in time order.
fn records_out_of_order<T: PointValue + Into<Value>>(values: [T; 3]) {
    let mut sequence = Sequence::from(TimePointSequence::<T>::new("values"));
    let [first, second, third] = values;
    let batch = [
        point(30, third.clone()),
        point(10, first.clone()),
        point(20, second.clone()),
    ];
    sequence.record_batch(batch).unwrap();

    let recorded: Vec<(i64, T)> = sequence
        .as_time_point::<T>()
        .expect("the sequence holds points of `T`")
        .iter()
        .map(|event| (event.timestamp(), event.value().clone()))
        .collect();
    assert_eq!(recorded, [(10, first), (20, second), (30, third)]);
}

#[test]
fn record_batch_puts_points_of_every_dtype_in_time_order() {
    records_out_of_order([true, false, true]);
    records_out_of_order([1_i64, 2, 3]);
    records_out_of_order([1.5_f64, 2.5, 3.5]);
    records_out_of_order([String::from("a"), String::from("b"), String::from("c")]);
}

#[test]
fn record_batch_appends_to_points_already_recorded() {
    let mut sequence = Sequence::from(points("count", [(10, 1_i64), (40, 4)]));
    sequence
        .record_batch([point(20, 2_i64), point(50, 5_i64)])
        .unwrap();
    sequence.record_event(point(30, 3_i64)).unwrap();
    assert_eq!(
        sequence,
        Sequence::from(points(
            "count",
            [(10, 1_i64), (20, 2), (30, 3), (40, 4), (50, 5)]
        ))
    );
}

#[test]
fn a_point_of_another_dtype_refuses_the_whole_batch() {
    let mut sequence = Sequence::from(points("count", [(10, 1_i64)]));
    let before = sequence.clone();
    assert_eq!(
        sequence.record_batch([point(20, 2_i64), point(30, 3.0_f64), point(40, "four")]),
        Err(SequenceError::DTypeMismatch {
            expected: DType::Integer,
            found: DType::Float,
        })
    );
    assert_eq!(sequence, before);
    assert_eq!(
        sequence.record_event(point(20, true)),
        Err(SequenceError::DTypeMismatch {
            expected: DType::Integer,
            found: DType::Bool,
        })
    );
    assert_eq!(sequence, before);
}

#[test]
fn an_event_of_the_other_shape_refuses_the_whole_batch() {
    let mut count = Sequence::from(points("count", [(10, 1_i64)]));
    let before = count.clone();
    assert_eq!(
        count.record_batch([point(20, 2_i64), interval(0, Some(5))]),
        Err(SequenceError::ShapeMismatch)
    );
    assert_eq!(count, before);

    let mut up = Sequence::from(TimeIntervalSequence::from_spans("up", vec![span(0, 5)]));
    let before = up.clone();
    assert_eq!(
        up.record_batch([interval(10, Some(20)), point(30, 1_i64)]),
        Err(SequenceError::ShapeMismatch)
    );
    assert_eq!(up, before);
    assert_eq!(
        up.record_event(point(30, 1_i64)),
        Err(SequenceError::ShapeMismatch)
    );
    assert_eq!(up, before);

    // The shape is checked before the intervals: the refused interval does
    // not hide the point.
    assert_eq!(
        up.record_batch([interval(30, Some(30)), point(40, 1_i64)]),
        Err(SequenceError::ShapeMismatch)
    );
    assert_eq!(up, before);
}

/// The bounds of the timeline inside `sequence`.
fn sequence_bounds(sequence: &Sequence) -> Vec<(i64, i64)> {
    common::bounds(sequence.as_time_interval().expect("a timeline"))
}

#[test]
fn a_span_and_an_interval_opened_at_its_end_re_open_it() {
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_batch([interval(10, None), interval(0, Some(10))])
        .unwrap();
    let timeline = up.as_time_interval().unwrap();
    assert_eq!(timeline.open_start(), Some(0));

    // Closed after the instant it was re-opened at.
    up.record_event(interval(10, Some(25))).unwrap();
    assert_eq!(sequence_bounds(&up), [(0, 25)]);
    assert!(!up.as_time_interval().unwrap().is_open());
}

#[test]
fn an_interval_inside_an_open_span_is_refused() {
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_event(interval(0, None)).unwrap();
    let before = up.clone();
    assert_eq!(
        up.record_batch([interval(5, Some(8))]),
        Err(SequenceError::Interval(IntervalError::AfterOpenSpan {
            open: 0,
            start: 5
        }))
    );
    assert_eq!(up, before);

    // Closed in the same batch, at the open instant: the span closes first,
    // so the interval after it merges into it.
    up.record_batch([interval(5, Some(8)), interval(0, Some(20))])
        .unwrap();
    assert_eq!(sequence_bounds(&up), [(0, 20)]);
}

#[test]
fn a_timeline_batch_refused_part_way_names_the_first_instant_in_time_order() {
    let mut up = Sequence::from(TimeIntervalSequence::from_spans("up", vec![span(0, 5)]));
    let before = up.clone();
    // In time order: `[10, 20)` is accepted, the start at 30 opens a span,
    // `[40, 45)` comes while it is open, then `[50, 50)` is not a span. The
    // batch lists the later refusal first.
    assert_eq!(
        up.record_batch([
            interval(50, Some(50)),
            interval(40, Some(45)),
            interval(30, None),
            interval(10, Some(20)),
        ]),
        Err(SequenceError::Interval(IntervalError::AfterOpenSpan {
            open: 30,
            start: 40
        }))
    );
    assert_eq!(up, before);
}

#[test]
fn an_empty_batch_records_nothing() {
    for sequence in [
        Sequence::from(TimeIntervalSequence::from_spans("up", vec![span(0, 5)])),
        Sequence::from(points("count", [(10, 1_i64)])),
    ] {
        let mut recorded = sequence.clone();
        recorded.record_batch([]).unwrap();
        assert_eq!(recorded, sequence);
    }
}

#[test]
fn sequence_errors_describe_themselves() {
    let refused = SequenceError::Interval(IntervalError::NoOpenSpan { end: 3 });
    assert_eq!(
        refused.to_string(),
        "the timeline refused: no span is open to end at (3)"
    );
    assert!(std::error::Error::source(&refused).is_some());

    let mismatch = SequenceError::DTypeMismatch {
        expected: DType::Integer,
        found: DType::Text,
    };
    assert_eq!(
        mismatch.to_string(),
        "the sequence holds integer values, not text"
    );
    assert!(std::error::Error::source(&mismatch).is_none());
    assert_eq!(
        SequenceError::ShapeMismatch.to_string(),
        "the sequence holds the other shape of event from the one recorded"
    );
}

/// `timeline`, opened at `since` with nothing recorded across it, with
/// `[since, until)` recorded across that instant instead: its observation
/// time widened to hold the span, then its union with the span over that
/// observation time, which keeps it open since `since`.
fn recorded_across(
    timeline: &TimeIntervalSequence,
    since: i64,
    until: i64,
) -> TimeIntervalSequence {
    let own = timeline
        .observation_time()
        .expect("an open timeline is observed");
    let observed = ObservationTime::new(own.start().min(since), own.end().max(until))
        .expect("a hull is not empty");
    let widened = timeline.clone().with_observation_time(observed);
    let span = TimeIntervalSequence::from_spans(timeline.label(), vec![span(since, until)])
        .with_observation_time(observed);
    let mut union = widened.union(&span);
    union.set_label(timeline.label());
    union.set_unit(timeline.unit());
    union
}

#[test]
fn a_shuffled_timeline_batch_records_as_its_steps_in_time_order() {
    common::for_each_seed(common::property_cases(), |random, _| {
        let mut timeline = TimeIntervalSequence::from_spans("up", common::spans(random, 6))
            .with_observed_over(common::observation_time(random));
        let mut opened = None;
        if random.chance(1, 3) {
            let after = timeline.last().map_or(0, |last| last.end());
            let since = after + random.between(0, 4);
            timeline.start_at(since).unwrap();
            opened = Some(since);
        }

        // Starts, whole spans (some with an end not after the start), and
        // ends of the span open at the time.
        let mut batch = Vec::new();
        for _ in 0..random.below(7) {
            let start = random.between(-2, 66);
            let end = match random.below(3) {
                0 => None,
                _ => Some(start + random.between(-1, 10)),
            };
            batch.push((start, end));
        }
        if let Some(since) = opened.filter(|_| random.chance(1, 2)) {
            batch.push((since, Some(since + random.between(-1, 8))));
        }
        // An interval not closed with closed ones at its start.
        if random.chance(1, 3) {
            let start = random.between(-2, 66);
            batch.push((start, None));
            for _ in 0..=random.below(2) {
                batch.push((start, Some(start + random.between(-1, 10))));
            }
        }
        for index in (1..batch.len()).rev() {
            let other = random.below(index as u64 + 1) as usize;
            batch.swap(index, other);
        }

        // In time order, one at a time, except an interval not closed and
        // the closed ones at its start: their ends checked, then opened there
        // and recorded across the start up to the furthest end, as the union
        // with that span over an observation time holding it gives.
        let mut in_time_order = batch.clone();
        in_time_order.sort_by_key(|&(start, end)| (start, end.is_some()));
        let mut oracle = timeline.clone();
        let mut expected = Ok(());
        let mut rest = in_time_order.as_slice();
        while let Some((&(start, end), after)) = rest.split_first() {
            let across = match end {
                None => after
                    .iter()
                    .take_while(|&&(other, end)| other == start && end.is_some())
                    .count(),
                Some(_) => 0,
            };
            let (step, next) = rest.split_at(1 + across);
            rest = next;
            let ends: Vec<i64> = step[1..].iter().filter_map(|&(_, end)| end).collect();
            let recorded = if let Some(&end) = ends.iter().find(|&&end| end <= start) {
                Err(IntervalError::EndNotAfterStart { start, end })
            } else {
                oracle.record_interval(start, end)
            };
            if let Err(error) = recorded {
                expected = Err(error);
                break;
            }
            if let Some(&furthest) = ends.iter().max() {
                oracle = recorded_across(&oracle, start, furthest);
            }
        }
        let mut sequence = Sequence::from(timeline.clone());
        let result = sequence.record_batch(batch.iter().map(|&(start, end)| interval(start, end)));
        match (result, expected) {
            (Ok(()), Ok(())) => assert_eq!(sequence, Sequence::from(oracle), "{batch:?}"),
            (Err(error), Err(first)) => {
                assert_eq!(error, SequenceError::Interval(first), "{batch:?}");
                assert_eq!(sequence, Sequence::from(timeline), "{batch:?}");
            }
            (got, expected) => panic!("{batch:?}: recorded {got:?}, expected {expected:?}"),
        }
    });
}

// The recording rule at an open instant

/// The bounds of the timeline inside `sequence`, as events give them.
fn interval_bounds(sequence: &Sequence) -> Vec<(i64, Option<i64>)> {
    sequence
        .events()
        .into_iter()
        .map(|event| match event {
            Event::Interval { start, end } => (start, end),
            Event::Point(_) => panic!("a timeline gives intervals only"),
        })
        .collect()
}

#[test]
fn an_open_and_a_closed_interval_at_one_start_open_a_span_recorded_across_it_in_either_order() {
    let mut open_first = Sequence::from(TimeIntervalSequence::new("up"));
    open_first
        .record_batch([interval(5, None), interval(5, Some(8))])
        .unwrap();
    let mut closed_first = Sequence::from(TimeIntervalSequence::new("up"));
    closed_first
        .record_batch([interval(5, Some(8)), interval(5, None)])
        .unwrap();
    assert_eq!(open_first, closed_first);

    let timeline = open_first.as_time_interval().unwrap();
    assert_eq!(timeline.open_start(), Some(5));
    assert_eq!(
        timeline.observation_time(),
        Some(ObservationTime::new(5, 8).unwrap())
    );
    assert_eq!(sequence_bounds(&open_first), [(5, 8)]);
    assert_eq!(interval_bounds(&open_first), [(5, Some(8)), (5, None)]);

    // An end before 8 keeps what was recorded across the open instant.
    open_first.record_event(interval(5, Some(6))).unwrap();
    assert!(!open_first.as_time_interval().unwrap().is_open());
    assert_eq!(sequence_bounds(&open_first), [(5, 8)]);
}

#[test]
fn a_lone_closed_interval_at_the_open_instant_of_an_earlier_batch_closes_the_span() {
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_event(interval(5, None)).unwrap();
    up.record_batch([interval(5, Some(8))]).unwrap();
    assert!(!up.as_time_interval().unwrap().is_open());
    assert_eq!(sequence_bounds(&up), [(5, 8)]);

    // Alone, it is the closed span.
    let mut alone = Sequence::from(TimeIntervalSequence::new("up"));
    alone.record_batch([interval(5, Some(8))]).unwrap();
    assert_eq!(alone, up);
}

#[test]
fn several_closed_intervals_at_the_open_instant_take_the_furthest_end() {
    let mut several = Sequence::from(TimeIntervalSequence::new("up"));
    several
        .record_batch([
            interval(5, Some(7)),
            interval(5, None),
            interval(5, Some(9)),
            interval(5, Some(6)),
        ])
        .unwrap();
    let mut furthest = Sequence::from(TimeIntervalSequence::new("up"));
    furthest
        .record_batch([interval(5, None), interval(5, Some(9))])
        .unwrap();
    assert_eq!(several, furthest);

    // Each end is still checked against the start.
    let before = several.clone();
    let mut refused = Sequence::from(TimeIntervalSequence::new("up"));
    assert_eq!(
        refused.record_batch([
            interval(5, None),
            interval(5, Some(9)),
            interval(5, Some(5))
        ]),
        Err(SequenceError::Interval(IntervalError::EndNotAfterStart {
            start: 5,
            end: 5
        }))
    );
    assert_eq!(refused, Sequence::from(TimeIntervalSequence::new("up")));
    assert_eq!(several, before);
}

#[test]
fn the_pair_at_an_instant_already_open_is_refused() {
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_event(interval(5, None)).unwrap();
    let before = up.clone();
    assert_eq!(
        up.record_batch([interval(5, None), interval(5, Some(8))]),
        Err(SequenceError::Interval(IntervalError::AfterOpenSpan {
            open: 5,
            start: 5
        }))
    );
    assert_eq!(up, before);
}

#[test]
fn a_stream_system_records_the_pair_as_a_span_recorded_across_its_open_instant() {
    let mut system = StreamSystem::batch();
    insert(&mut system, TimeIntervalSequence::new("up"));
    system
        .record_batch(batch([(
            "up",
            vec![
                interval(8, Some(12)),
                interval(0, Some(4)),
                interval(8, None),
            ],
        )]))
        .unwrap();
    let up = system.get("up").unwrap();
    assert_eq!(up.as_time_interval().unwrap().open_start(), Some(8));
    assert_eq!(
        interval_bounds(up),
        [(0, Some(4)), (8, Some(12)), (8, None)]
    );

    system
        .record_stream_event("up", interval(8, Some(10)))
        .unwrap();
    assert_eq!(bounds(&system, "up"), [(0, 4), (8, 12)]);
}

// A sequence as the events that rebuild it

/// `sequence` rebuilt from its events: recorded into an empty sequence of
/// the same description, then widened to its observation time through a
/// system, which keeps points stamped `i64::MAX`.
fn rebuilt(sequence: &Sequence) -> Sequence {
    let description = sequence.description();
    let empty = Sequence::from_description(&SequenceDescription::new(
        description.label(),
        description.dtype(),
        description.unit(),
        None,
    ));
    let mut system = StreamSystem::batch();
    insert(&mut system, empty);
    system
        .record_batch(batch([(sequence.label(), sequence.events())]))
        .expect("the events of a sequence are recorded");
    if let Some(observed) = sequence.observation_time() {
        system
            .set_observation_time(observed)
            .expect("the events lie inside the observation time");
    }
    system
        .get(sequence.label())
        .expect("the stream is held")
        .clone()
}

/// Asserts that `sequence` rebuilds from its events, equal to it, its events
/// equal too. Values that are NaN compare through their `Debug` form, which
/// writes them alike, since a NaN is not equal to itself.
fn assert_rebuilds(sequence: &Sequence, context: &str) {
    let rebuilt = rebuilt(sequence);
    assert_eq!(format!("{rebuilt:?}"), format!("{sequence:?}"), "{context}");
    assert_eq!(
        format!("{:?}", rebuilt.events()),
        format!("{:?}", sequence.events()),
        "{context}"
    );
    let has_nan = sequence
        .as_time_point::<f64>()
        .is_some_and(|points| points.iter().any(|event| event.value().is_nan()));
    if !has_nan {
        assert_eq!(&rebuilt, sequence, "{context}");
        assert_eq!(rebuilt.events(), sequence.events(), "{context}");
    }
    if let Some(timeline) = rebuilt.as_time_interval() {
        assert_open_span_observed(timeline, context);
    }
}

/// `sequence` widened to the hull of its observation time and `observed`,
/// through a system, keeping every point.
fn widened(sequence: Sequence, observed: ObservationTime) -> Sequence {
    let label = sequence.label().to_owned();
    let hull = match sequence.observation_time() {
        Some(own) => ObservationTime::new(
            own.start().min(observed.start()),
            own.end().max(observed.end()),
        )
        .expect("a hull is not empty"),
        None => observed,
    };
    let mut system = StreamSystem::batch();
    insert(&mut system, sequence);
    system
        .set_observation_time(hull)
        .expect("the hull covers the sequence");
    system.get(&label).expect("the stream is held").clone()
}

/// A random point of `dtype`: an `f64` is sometimes NaN or an infinity.
fn drawn_value(random: &mut common::Random, dtype: DType) -> Value {
    match dtype {
        DType::Bool => Value::from(random.chance(1, 2)),
        DType::Integer => Value::from(random.between(-3, 3)),
        DType::Float => Value::from(
            [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0, 0.5, 21.5][random.below(6) as usize],
        ),
        _ => Value::from(["idle", "open", "shut"][random.below(3) as usize]),
    }
}

/// A random point sequence of `dtype`: points inside the domain, some stamped
/// `i64::MAX`, ties included, over the observation time they grow, widened
/// or narrowed at random.
fn drawn_points(random: &mut common::Random, dtype: DType) -> Sequence {
    let mut sequence = Sequence::from_description(&SequenceDescription::new(
        "values",
        Some(dtype),
        random.chance(1, 2).then_some(Unit::Seconds),
        None,
    ));
    let events: Vec<Event> = (0..random.below(9))
        .map(|_| {
            let at = if random.chance(1, 6) {
                i64::MAX
            } else {
                random.between(common::DOMAIN_START, common::DOMAIN_END)
            };
            point(at, drawn_value(random, dtype))
        })
        .collect();
    sequence
        .record_batch(events)
        .expect("the points are of the sequence's dtype");
    match (random.below(3), common::observation_time(random)) {
        (0, Some(observed)) => widened(sequence, observed),
        (1, Some(observed)) => sequence.with_observation_time(observed),
        _ => sequence,
    }
}

#[test]
fn every_sequence_rebuilds_from_its_events() {
    let mut recorded_across = 0;
    common::for_each_seed(common::property_cases(), |random, seed| {
        for dtype in [DType::Bool, DType::Integer, DType::Float, DType::Text] {
            let sequence = drawn_points(random, dtype);
            assert_rebuilds(&sequence, &format!("seed {seed}, {dtype:?}: {sequence:?}"));
        }
        let mut timeline = maybe_open_timeline(random, "up");
        if random.chance(1, 2) {
            timeline.set_unit(Some(Unit::Milliseconds));
        }
        let timeline = Sequence::from(timeline);
        let events = timeline.events();
        recorded_across += u64::from(
            events
                .windows(2)
                .any(|pair| matches!(pair, [Event::Interval { start: a, end: Some(_) }, Event::Interval { start: b, end: None }] if a == b)),
        );
        assert_rebuilds(&timeline, &format!("seed {seed}: {timeline:?}"));
    });
    assert!(
        recorded_across * 20 > common::property_cases(),
        "some open spans hold something recorded across their open instant: {recorded_across} did"
    );
}

#[test]
fn an_empty_sequence_rebuilds_with_or_without_an_observation_time() {
    for empty in [
        Sequence::from(TimeIntervalSequence::new("up")),
        Sequence::from(TimePointSequence::<f64>::new("temperature")),
    ] {
        assert!(empty.events().is_empty());
        assert_rebuilds(&empty, "never observed");
        let observed = empty.with_observation_time(ObservationTime::new(0, 10).unwrap());
        assert!(observed.events().is_empty());
        assert_rebuilds(&observed, "observed over [0, 10)");
    }
}

#[test]
fn points_give_their_events_in_time_order_ties_in_stored_order() {
    let sequence = Sequence::from(points(
        "count",
        [(20, 1_i64), (10, 2), (20, 3), (10, 4), (i64::MAX, 5)],
    ));
    assert_eq!(
        sequence.events(),
        [
            point(10, 2_i64),
            point(10, 4_i64),
            point(20, 1_i64),
            point(20, 3_i64),
            point(i64::MAX, 5_i64),
        ]
    );
    assert_rebuilds(&sequence, "ties and a point at the end of time");
}

#[test]
fn points_at_the_end_of_time_alone_rebuild_with_no_observation_time() {
    let sequence = Sequence::from(points("count", [(i64::MAX, 1_i64), (i64::MAX, 2)]));
    assert_eq!(sequence.observation_time(), None);
    assert_rebuilds(&sequence, "only points at the end of time");
}

#[test]
fn nan_and_infinities_rebuild_bit_for_bit() {
    let sequence = Sequence::from(points(
        "temperature",
        [
            (1, f64::NAN),
            (2, f64::INFINITY),
            (3, f64::NEG_INFINITY),
            (4, -0.0),
        ],
    ));
    let rebuilt = rebuilt(&sequence);
    let bits = |sequence: &Sequence| -> Vec<(i64, u64)> {
        sequence
            .as_time_point::<f64>()
            .unwrap()
            .iter()
            .map(|event| (event.timestamp(), event.value().to_bits()))
            .collect()
    };
    assert_eq!(bits(&rebuilt), bits(&sequence));
    assert_rebuilds(&sequence, "NaN and infinities");
}

#[test]
fn a_timeline_re_opened_at_the_end_of_a_closed_span_rebuilds() {
    let mut timeline = TimeIntervalSequence::from_spans("up", vec![span(0, 10)])
        .with_observation_time(ObservationTime::new(0, 30).unwrap());
    timeline.start_at(10).unwrap();
    let sequence = Sequence::from(timeline);
    assert_eq!(interval_bounds(&sequence), [(0, Some(10)), (10, None)]);
    assert_rebuilds(&sequence, "re-opened at 10");
}

#[test]
fn a_span_recorded_across_the_open_instant_of_a_union_rebuilds() {
    let observed = ObservationTime::new(0, 30).unwrap();
    let mut open = TimeIntervalSequence::new("up").with_observation_time(observed);
    open.start_at(10).unwrap();
    let closed =
        TimeIntervalSequence::from_spans("up", vec![span(5, 15)]).with_observation_time(observed);
    let mut union = open.union(&closed);
    union.set_label("up");
    assert_eq!(union.open_start(), Some(5));

    let sequence = Sequence::from(union);
    assert_eq!(
        interval_bounds(&sequence),
        [(5, Some(10)), (10, Some(15)), (10, None)]
    );
    assert_rebuilds(&sequence, "the union of an open and a closed timeline");

    // An end before 15 keeps what was recorded across 10, in the original
    // and in the rebuilt sequence alike.
    let mut original = sequence.clone();
    let mut again = rebuilt(&sequence);
    original.record_event(interval(10, Some(12))).unwrap();
    again.record_event(interval(10, Some(12))).unwrap();
    assert_eq!(again, original);
    assert_eq!(sequence_bounds(&original), [(5, 15)]);
}
