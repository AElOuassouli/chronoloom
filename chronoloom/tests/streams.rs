//! The streams of a stream system: ids, labels, recording and slicing.

use std::ops::Bound;

use chronoloom::primitives::{IntervalError, TimeIntervalEvent, TimePointEvent};
use chronoloom::sequences::{DType, Extent, TimeIntervalSequence, TimePointSequence, Unit};
use chronoloom::stream_system::{DatasetMode, StreamSystem, Update, UpdateError};
use chronoloom::stream_system::{PointValue, RecordError, Sequence, StreamId};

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

/// Add `sequence` to `system` as the stream under `id`.
fn insert(system: &mut StreamSystem, id: &str, sequence: impl Into<Sequence>) {
    system
        .insert_stream(id, sequence)
        .expect("a system with no processor takes any stream");
}

/// An update of one push of points.
fn points_update<T: chronoloom::stream_system::PointValue>(
    id: &str,
    events: impl IntoIterator<Item = TimePointEvent<T>>,
) -> Update {
    let mut update = Update::new();
    update.points(id, events);
    update
}

/// A system with an `f64` temperature, a `String` log, and an `up` timeline,
/// all empty.
fn machine() -> StreamSystem {
    let mut machine = StreamSystem::batch();
    insert(
        &mut machine,
        "temperature",
        TimePointSequence::<f64>::new("temperature"),
    );
    insert(&mut machine, "log", TimePointSequence::<String>::new("log"));
    insert(&mut machine, "up", TimeIntervalSequence::new("up"));

    machine
}

/// The timestamps the point sequence for `id` holds, in order.
fn timestamps<T: PointValue>(system: &StreamSystem, id: &str) -> Vec<i64> {
    system
        .points::<T>(id)
        .expect("the sequence exists with this value type")
        .iter()
        .map(TimePointEvent::timestamp)
        .collect()
}

/// The bounds the timeline for `id` holds, in order.
fn bounds(system: &StreamSystem, id: &str) -> Vec<(i64, i64)> {
    system
        .intervals(id)
        .expect("the timeline exists")
        .iter()
        .map(TimeIntervalEvent::bounds)
        .collect()
}

fn unknown(id: &str) -> UpdateError {
    UpdateError::Record(RecordError::Unknown {
        stream: id.to_owned(),
    })
}

fn shape_mismatch(id: &str) -> UpdateError {
    UpdateError::Record(RecordError::ShapeMismatch {
        stream: id.to_owned(),
    })
}

#[test]
fn a_new_system_holds_nothing() {
    let system = StreamSystem::batch();

    assert!(system.is_empty());
    assert_eq!(system.len(), 0);
    assert_eq!(system.stream_ids().count(), 0);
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
fn iteration_is_in_id_order_however_the_system_was_built() {
    let system = machine();
    let ids: Vec<&str> = system.stream_ids().map(StreamId::as_str).collect();

    assert_eq!(ids, ["log", "temperature", "up"]);
}

#[test]
fn typed_reads_refuse_the_wrong_type_shape_or_id() {
    let system = machine();

    assert!(system.points::<i64>("temperature").is_none());
    assert!(system.points::<f64>("up").is_none());
    assert!(system.intervals("temperature").is_none());
    assert!(system.points::<f64>("humidity").is_none());
    assert!(system.get("humidity").is_none());
}

#[test]
fn a_stream_is_found_under_the_id_it_was_inserted_with() {
    let a = TimeIntervalSequence::from_spans("A", vec![span(0, 10)]);
    let b = TimeIntervalSequence::from_spans("B", vec![span(20, 30)]);

    let mut system = StreamSystem::batch();
    insert(&mut system, "union", a.union(&b));
    insert(
        &mut system,
        "shifted",
        a.transform(1, 2).expect("no overflow"),
    );

    assert_eq!(
        system.intervals("union").map(TimeIntervalSequence::label),
        Some("A ∪ B")
    );
    assert_eq!(
        system.intervals("shifted").map(TimeIntervalSequence::label),
        Some("A[1, 2]")
    );
    assert!(system.intervals("A ∪ B").is_none());
}

#[test]
fn streams_with_one_label_and_different_ids_coexist() {
    let mut system = StreamSystem::batch();
    insert(
        &mut system,
        "sensor-1",
        points("temperature", [(10, 1.0_f64)]),
    );
    insert(
        &mut system,
        "sensor-2",
        points("temperature", [(20, 2.0_f64)]),
    );

    assert_eq!(system.len(), 2);
    assert_eq!(timestamps::<f64>(&system, "sensor-1"), [10]);
    assert_eq!(timestamps::<f64>(&system, "sensor-2"), [20]);
    assert_eq!(
        system.get("sensor-1").map(Sequence::label),
        system.get("sensor-2").map(Sequence::label)
    );
}

#[test]
fn iteration_follows_the_ids_whatever_the_labels() {
    let mut system = StreamSystem::batch();
    insert(&mut system, "b", TimeIntervalSequence::new("a"));
    insert(&mut system, "a", TimeIntervalSequence::new("z"));

    let labels: Vec<(&str, &str)> = system
        .stream_ids()
        .map(|id| {
            let sequence = system.get(id.as_str()).expect("the id is listed");
            (id.as_str(), sequence.label())
        })
        .collect();
    assert_eq!(labels, [("a", "z"), ("b", "a")]);
}

#[test]
fn relabel_changes_the_label_and_keeps_the_id_and_the_data() -> Result<(), UpdateError> {
    let mut system = machine();
    system.update(points_update(
        "temperature",
        [TimePointEvent::new(10, 21.5_f64)],
    ))?;
    let mut spans = Update::new();
    spans.spans("up", [span(0, 10)]);
    system.update(spans)?;

    system.relabel("temperature", "air temperature")?;
    system.relabel("up", String::from("uptime"))?;

    assert_eq!(
        system.get("temperature").map(Sequence::label),
        Some("air temperature")
    );
    assert_eq!(system.get("up").map(Sequence::label), Some("uptime"));
    assert_eq!(timestamps::<f64>(&system, "temperature"), [10]);
    assert_eq!(bounds(&system, "up"), [(0, 10)]);
    assert!(system.get("air temperature").is_none());
    assert_eq!(system.len(), 3);
    Ok(())
}

#[test]
fn relabelling_an_unknown_id_changes_nothing() {
    let mut system = machine();
    let before = system.clone();

    assert_eq!(
        system.relabel("humidity", "wetness"),
        Err(unknown("humidity"))
    );
    assert_eq!(system, before);
}

#[test]
fn equality_compares_ids_and_labels() {
    let mut one = StreamSystem::batch();
    insert(&mut one, "x", points("a", [(10, 1)]));
    let mut other_key = StreamSystem::batch();
    insert(&mut other_key, "y", points("a", [(10, 1)]));
    let mut other_label = StreamSystem::batch();
    insert(&mut other_label, "x", points("b", [(10, 1)]));

    assert_ne!(one, other_key);
    assert_ne!(one, other_label);
    assert_eq!(one, one.clone());
}

#[test]
fn inserting_under_a_recorded_id_replaces_the_stream() {
    let mut system = StreamSystem::batch();
    insert(
        &mut system,
        "temperature",
        points("temperature", [(10, 1.0_f64)]),
    );
    insert(
        &mut system,
        "temperature",
        points("temperature", [(20, 2.0_f64)]),
    );

    assert_eq!(system.len(), 1);
    assert_eq!(timestamps::<f64>(&system, "temperature"), [20]);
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
            .update(points_update(
                "temperature",
                [TimePointEvent::new(timestamp, 0.0_f64)],
            ))
            .expect("the stream holds f64 points");
    }

    assert_eq!(timestamps::<f64>(&system, "temperature"), [10, 20, 30]);
}

#[test]
fn recorded_spans_merge() -> Result<(), UpdateError> {
    let mut system = machine();

    for (start, end) in [(0, 5), (5, 9), (20, 30)] {
        let mut update = Update::new();
        update.spans("up", [span(start, end)]);
        system.update(update)?;
    }

    assert_eq!(bounds(&system, "up"), [(0, 9), (20, 30)]);
    Ok(())
}

#[test]
fn recording_for_an_unknown_id_creates_nothing() {
    let mut system = machine();
    let before = system.clone();

    let refused = system.update(points_update(
        "humidity",
        [TimePointEvent::new(10, 0.4_f64)],
    ));

    assert_eq!(refused, Err(unknown("humidity")));
    assert_eq!(system, before);
}

#[test]
fn recording_the_wrong_shape_is_refused() {
    let mut system = machine();
    let before = system.clone();

    assert_eq!(
        system.update(points_update("up", [TimePointEvent::new(10, true)])),
        Err(shape_mismatch("up"))
    );
    let mut spans = Update::new();
    spans.spans("temperature", [span(0, 10)]);
    assert_eq!(system.update(spans), Err(shape_mismatch("temperature")));
    assert_eq!(system, before);
}

#[test]
fn recording_the_wrong_value_type_is_refused() {
    let mut system = machine();
    let before = system.clone();

    let refused = system.update(points_update(
        "temperature",
        [TimePointEvent::new(10, 21_i64)],
    ));

    assert_eq!(
        refused,
        Err(UpdateError::Record(RecordError::ValueTypeMismatch {
            stream: String::from("temperature"),
            expected: DType::Float,
            found: DType::Integer,
        }))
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

/// An update of one point of `dtype` for the stream `reading`.
fn one_point_of(dtype: DType) -> Update {
    match dtype {
        DType::Bool => points_update("reading", [TimePointEvent::new(10, true)]),
        DType::Integer => points_update("reading", [TimePointEvent::new(10, 1_i64)]),
        DType::Float => points_update("reading", [TimePointEvent::new(10, 1.0_f64)]),
        DType::Text => points_update("reading", [TimePointEvent::new(10, String::from("one"))]),
        _ => unreachable!("the tests cover the four dtypes"),
    }
}

#[test]
fn an_update_of_another_dtype_is_refused_for_every_pair_of_dtypes() {
    for (expected, stream) in one_stream_of_each_dtype() {
        for (found, _) in one_stream_of_each_dtype() {
            let mut system = StreamSystem::batch();
            insert(&mut system, "reading", stream.clone());
            let before = system.clone();

            let recorded = system.update(one_point_of(found));

            if expected == found {
                assert_eq!(recorded, Ok(()));
                assert_eq!(system.get("reading").map(Sequence::len), Some(1));
            } else {
                assert_eq!(
                    recorded,
                    Err(UpdateError::Record(RecordError::ValueTypeMismatch {
                        stream: String::from("reading"),
                        expected,
                        found,
                    }))
                );
                assert_eq!(system, before);
            }
        }
    }
}

#[test]
fn a_value_type_mismatch_names_the_dtypes() {
    let mismatch = RecordError::ValueTypeMismatch {
        stream: String::from("temperature"),
        expected: DType::Float,
        found: DType::Text,
    };

    assert_eq!(
        mismatch.to_string(),
        "the sequence for `temperature` holds float values, not text"
    );
}

#[test]
fn record_errors_describe_themselves() {
    let unknown = RecordError::Unknown {
        stream: String::from("humidity"),
    };

    assert_eq!(
        unknown.to_string(),
        "no sequence for `humidity` in the system"
    );
}

#[test]
fn an_update_lands_in_the_stream_for_each_attribute() -> Result<(), UpdateError> {
    let mut system = machine();

    let mut update = Update::new();
    update
        .points(
            "temperature",
            [
                TimePointEvent::new(11, 2.0_f64),
                TimePointEvent::new(10, 1.0),
            ],
        )
        .points("log", [TimePointEvent::new(10, String::from("boot"))])
        .spans("up", [span(0, 5), span(5, 10)]);
    assert_eq!(update.len(), 5);

    system.update(update)?;

    assert_eq!(timestamps::<f64>(&system, "temperature"), [10, 11]);
    assert_eq!(timestamps::<String>(&system, "log"), [10]);
    assert_eq!(bounds(&system, "up"), [(0, 10)]);
    Ok(())
}

#[test]
fn an_update_may_push_to_one_attribute_twice() -> Result<(), UpdateError> {
    let mut system = machine();

    let mut update = Update::new();
    update
        .points("temperature", [TimePointEvent::new(20, 2.0_f64)])
        .points("temperature", [TimePointEvent::new(10, 1.0_f64)]);
    system.update(update)?;

    assert_eq!(timestamps::<f64>(&system, "temperature"), [10, 20]);
    Ok(())
}

#[test]
fn an_empty_update_records_nothing() -> Result<(), UpdateError> {
    let mut system = machine();
    let before = system.clone();

    let update = Update::new();
    assert!(update.is_empty());
    system.update(update)?;

    assert_eq!(system, before);
    Ok(())
}

/// A push that spoils an update, and the refusal it causes.
type BadPush = (fn(&mut Update), UpdateError);

#[test]
fn one_bad_push_rejects_the_whole_batch() {
    let bad_pushes: [BadPush; 3] = [
        (
            |update| {
                update.points("humidity", [TimePointEvent::new(10, 0.4_f64)]);
            },
            unknown("humidity"),
        ),
        (
            |update| {
                update.spans("temperature", [span(0, 10)]);
            },
            shape_mismatch("temperature"),
        ),
        (
            |update| {
                update.points("log", [TimePointEvent::new(10, 1_i64)]);
            },
            UpdateError::Record(RecordError::ValueTypeMismatch {
                stream: String::from("log"),
                expected: DType::Text,
                found: DType::Integer,
            }),
        ),
    ];

    for (bad_push, refusal) in bad_pushes {
        let mut system = machine();
        let before = system.clone();

        let mut update = Update::new();
        update
            .points("temperature", [TimePointEvent::new(10, 21.5_f64)])
            .spans("up", [span(0, 10)]);
        bad_push(&mut update);

        assert_eq!(system.update(update), Err(refusal));
        assert_eq!(system, before);
    }
}

#[test]
fn a_batch_reports_the_first_bad_push() {
    let mut system = machine();

    let mut update = Update::new();
    update
        .spans("temperature", [span(0, 10)])
        .points("humidity", [TimePointEvent::new(10, 0.4_f64)]);

    assert_eq!(system.update(update), Err(shape_mismatch("temperature")));
}

#[test]
fn equality_ignores_insertion_order() {
    let timeline = || TimeIntervalSequence::from_spans("b", vec![span(0, 10)]);

    let mut forward = StreamSystem::batch();
    insert(&mut forward, "a", points("a", [(10, 1.0_f64)]));
    insert(&mut forward, "b", timeline());
    let mut backward = StreamSystem::batch();
    insert(&mut backward, "b", timeline());
    insert(&mut backward, "a", points("a", [(10, 1.0_f64)]));

    assert_eq!(forward, backward);
}

#[test]
fn same_id_with_another_value_type_is_not_equal() {
    let mut floats = StreamSystem::batch();
    insert(
        &mut floats,
        "reading",
        TimePointSequence::<f64>::new("reading"),
    );
    let mut integers = StreamSystem::batch();
    insert(
        &mut integers,
        "reading",
        TimePointSequence::<i64>::new("reading"),
    );

    assert_ne!(floats, integers);
}

#[test]
fn a_clone_is_equal_and_independent() -> Result<(), UpdateError> {
    let original = machine();
    let mut copy = original.clone();
    assert_eq!(copy, original);

    copy.update(points_update(
        "temperature",
        [TimePointEvent::new(10, 1.0_f64)],
    ))?;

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
fn a_system_can_move_between_threads() {
    fn assert_send_and_sync<T: Send + Sync>() {}

    assert_send_and_sync::<StreamSystem>();
    assert_send_and_sync::<Update>();
}

fn described_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    insert(
        &mut system,
        "up",
        TimeIntervalSequence::from_spans("up", vec![span(0, 10)]),
    );
    insert(
        &mut system,
        "temperature",
        points("temperature", [(2, 1.5_f64), (8, 2.5)]),
    );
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
    let extent = Extent::from_spans(vec![span(0, 5)]);
    for live in [false, true] {
        let mut system = described_system();
        if live {
            system.set_mode(DatasetMode::Live);
        }
        assert_eq!(system.observe(&extent), Ok(()));
        assert_eq!(system.intervals("up").unwrap().active_duration(), 5);
        assert_eq!(system.points::<f64>("temperature").unwrap().len(), 1);

        // The same as a system of the narrowed sequences, inserted one by one.
        let mut up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
        up.observe(&extent);
        let mut temperature = points("temperature", [(2, 1.5_f64), (8, 2.5)]);
        temperature.observe(&extent);
        let mut expected = if live {
            StreamSystem::live()
        } else {
            StreamSystem::batch()
        };
        insert(&mut expected, "up", up);
        insert(&mut expected, "temperature", temperature);
        assert_eq!(system, expected);
    }
}
