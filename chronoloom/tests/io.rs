//! Data in and out through `io`: a system or a sequence exported to a memory
//! sink and imported back with its own description, however its events are
//! cut into chunks, and what an import refuses. With the `json-schema`
//! feature, the full path too: the description saved as JSON and read back.
//! And processing end to end: chunks imported, streams derived by
//! expressions, and the derived streams exported. With the `parquet` feature,
//! the same systems through a folder of files, which agrees with memory.

#[path = "common/random.rs"]
mod common;
#[path = "common/events.rs"]
mod events;
#[path = "common/expressions.rs"]
mod expressions;
#[path = "common/open_spans.rs"]
mod open_spans;
#[cfg(feature = "parquet")]
#[path = "common/temporary_folder.rs"]
mod temporary_folder;
#[cfg(feature = "json-schema")]
#[path = "common/schema_validator.rs"]
mod validator;

use std::error::Error as _;
use std::fmt;

use chronoloom::expression::{EventList, Expression};
use chronoloom::io::{self, Chunk, ImportError, MemorySink, MemorySource, Sink, Source};
use chronoloom::stream_system::{DatasetMode, RecordError, StreamSystem, SystemDescription};
use chronoloom::{
    DType, Event, IntervalError, ObservationTime, Sequence, SequenceDescription, SequenceError,
    TimeIntervalSequence, TimePointEvent, TimePointSequence, Unit, Value,
};

use common::{for_each_seed, property_cases, span, Random};
use events::same_events;
use open_spans::{assert_open_span_observed, maybe_open_timeline};

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

/// A chunk of `(label, events)` pairs.
fn chunk<const N: usize>(entries: [(&str, Vec<Event>); N]) -> Chunk {
    entries
        .into_iter()
        .map(|(label, events)| (label.to_owned(), events))
        .collect()
}

/// The non-finite floats [`with_edge_values`] draws.
const NON_FINITE: [f64; 3] = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];

/// `events` for a stream of `shape`, with the values import must carry
/// through a stream system: for a point stream, one time in four a point
/// stamped `i64::MAX` (`Timestamp::MAX`), which no observation time covers;
/// for a float stream, each value one time in six `NaN` or an infinity.
fn with_edge_values(
    random: &mut Random,
    shape: Option<DType>,
    mut events: Vec<Event>,
) -> Vec<Event> {
    let Some(dtype) = shape else {
        return events;
    };
    if random.chance(1, 4) {
        events.push(point(i64::MAX, events::value(random, dtype)));
    }
    if dtype == DType::Float {
        for event in &mut events {
            if let Event::Point(drawn) = event
                && random.chance(1, 6)
            {
                let value = NON_FINITE[random.below(3) as usize];
                *drawn = TimePointEvent::new(drawn.timestamp(), Value::from(value));
            }
        }
    }
    events
}

/// Whether `events` holds a point stamped `i64::MAX`, or a float not finite.
fn holds_edge_values(events: &[Event]) -> (bool, bool) {
    let at_end = events
        .iter()
        .any(|event| matches!(event, Event::Point(point) if point.timestamp() == i64::MAX));
    let not_finite = events.iter().any(
        |event| matches!(event, Event::Point(point) if matches!(point.value(), Value::Float(value) if !value.is_finite())),
    );
    (at_end, not_finite)
}

/// Whether `sequence` holds a `NaN`, which equality never finds equal.
fn holds_nan(sequence: &Sequence) -> bool {
    sequence.events().iter().any(
        |event| matches!(event, Event::Point(point) if matches!(point.value(), Value::Float(value) if value.is_nan())),
    )
}

/// Asserts `back` equals `sequence`; when `sequence` holds a `NaN`, which
/// equality never finds equal, that their descriptions are equal and their
/// events the same by [`same_events`], which together rebuild a sequence.
fn assert_same_sequence(back: &Sequence, sequence: &Sequence, context: &str) {
    if !holds_nan(sequence) {
        assert_eq!(back, sequence, "{context}");
    } else {
        assert_eq!(back.description(), sequence.description(), "{context}");
        assert!(
            same_events(&back.events(), &sequence.events()),
            "{context}: {back:?} is not {sequence:?}"
        );
    }
}

/// Asserts `back` equals `system`, its streams compared by
/// [`assert_same_sequence`] when one holds a `NaN`.
fn assert_same_system(back: &StreamSystem, system: &StreamSystem, context: &str) {
    let nan = system
        .labels()
        .any(|label| holds_nan(system.get(label).expect("a listed label is held")));
    if !nan {
        assert_eq!(back, system, "{context}");
    } else {
        assert_eq!(back.description(), system.description(), "{context}");
        for label in system.labels() {
            let sequence = system.get(label).expect("a listed label is held");
            let imported = back
                .get(label)
                .unwrap_or_else(|| panic!("{context}: `{label}` is imported"));
            assert_same_sequence(imported, sequence, &format!("{context}, `{label}`"));
        }
    }
}

/// A random system: a stream of every dtype and a timeline, each with a unit
/// one time in two and its last span sometimes open, and a timeline that may
/// be open with something recorded across its open instant; the point streams
/// sometimes with a point stamped `i64::MAX`, the float one with `NaN` and
/// infinities (see [`with_edge_values`]); its observation time widened at
/// random, or never observed when nothing was recorded.
fn drawn_system(random: &mut Random) -> StreamSystem {
    let mut system = if random.chance(1, 2) {
        StreamSystem::batch()
    } else {
        StreamSystem::live()
    };
    let shapes = events::DTYPES.iter().copied().map(Some).chain([None]);
    for (index, shape) in shapes.enumerate() {
        let mut sequence = events::empty_sequence(random, &format!("stream {index}"), shape);
        let drawn = events::accepted(random, shape, common::DOMAIN_START, common::DOMAIN_END);
        sequence
            .record_batch(with_edge_values(random, shape, drawn))
            .expect("events drawn for the sequence's shape and dtype are accepted");
        system
            .insert_stream(sequence)
            .expect("the labels are distinct");
    }
    let mut timeline = maybe_open_timeline(random, "up");
    if random.chance(1, 2) {
        timeline.set_unit(Some(Unit::Milliseconds));
    }
    system
        .insert_stream(timeline)
        .expect("the labels are distinct");
    if let (Some(own), Some(drawn)) = (system.observation_time(), common::observation_time(random))
    {
        let hull = ObservationTime::new(own.start().min(drawn.start()), own.end().max(drawn.end()))
            .expect("a hull is not empty");
        system
            .set_observation_time(hull)
            .expect("the hull covers the system");
    }
    system
}

/// The chunks `system` exports to a memory sink.
fn exported(system: &StreamSystem) -> Vec<Chunk> {
    let mut sink = MemorySink::new();
    match io::export_system(system, &mut sink) {
        Ok(()) => sink.into_chunks(),
        Err(never) => match never {},
    }
}

/// The system `description` describes with `chunks` recorded into it.
fn imported(
    description: &SystemDescription,
    chunks: Vec<Chunk>,
) -> Result<StreamSystem, ImportError<core::convert::Infallible>> {
    io::import_system(description, &mut MemorySource::new(chunks))
}

// Processing end to end

/// `result`, of the events layer, narrowed to `window` as a derived stream
/// is, as the events a sink is given.
fn narrowed_events(result: &EventList, window: ObservationTime) -> Vec<Event> {
    match result {
        EventList::Intervals(spans) => spans
            .iter()
            .filter_map(|span| {
                let start = span.start().max(window.start());
                let end = span.end().min(window.end());
                (start < end).then_some(interval(start, Some(end)))
            })
            .collect(),
        EventList::Points { points, .. } => points
            .iter()
            .filter(|point| window.contains(point.timestamp()))
            .cloned()
            .map(Event::Point)
            .collect(),
        other => panic!("no events layer result is {other:?}"),
    }
}

/// `events`, `(label, event)` in time order, cut into chunks at random.
fn cut_at_random(random: &mut Random, events: Vec<(String, Event)>) -> Vec<Chunk> {
    let mut chunks = vec![Chunk::new()];
    for (label, event) in events {
        if random.chance(1, 3) {
            chunks.push(Chunk::new());
        }
        let current = chunks.last_mut().expect("there is always a chunk");
        current.entry(label).or_default().push(event);
    }
    chunks.retain(|chunk| !chunk.is_empty());
    chunks
}

#[test]
fn streams_derived_from_imported_chunks_export_what_the_events_layer_gives() {
    use expressions::{
        mixed_tree, point_tree, singleton_points, Leaves, PointShifts, LARGEST_VALUE, POINT_NAME,
    };

    for_each_seed(property_cases(), |random, seed| {
        // A point sequence of integers, one value per instant, and a timeline
        // of closed spans.
        let points = singleton_points(random, 16);
        let mut door: Vec<(i64, i64)> =
            events::accepted(random, None, common::DOMAIN_START, common::DOMAIN_END)
                .into_iter()
                .filter_map(|event| match event {
                    Event::Interval {
                        start,
                        end: Some(end),
                    } => Some((start, end)),
                    _ => None,
                })
                .collect();
        door.sort_unstable();

        let window = ObservationTime::new(
            common::DOMAIN_START - random.between(0, 10),
            common::DOMAIN_END + random.between(0, 10),
        )
        .expect("the window is not empty");
        let mut described = if random.chance(1, 2) {
            StreamSystem::batch()
        } else {
            StreamSystem::live()
        };
        described
            .insert_stream(TimePointSequence::<i64>::new(POINT_NAME))
            .expect("the labels are distinct");
        described
            .insert_stream(TimeIntervalSequence::new("door"))
            .expect("the labels are distinct");
        described
            .set_observation_time(window)
            .expect("an empty system is widened to any window");

        let mut timed: Vec<(i64, String, Event)> = points
            .iter()
            .map(|drawn| {
                (
                    drawn.timestamp(),
                    POINT_NAME.to_owned(),
                    point(drawn.timestamp(), *drawn.value()),
                )
            })
            .chain(
                door.iter()
                    .map(|&(start, end)| (start, "door".to_owned(), interval(start, Some(end)))),
            )
            .collect();
        // A stable sort: points at one instant keep the order they were drawn in.
        timed.sort_by_key(|(at, _, _)| *at);
        let chunks = cut_at_random(
            random,
            timed
                .into_iter()
                .map(|(_, label, event)| (label, event))
                .collect(),
        );

        let mut system = imported(&described.description(), chunks)
            .unwrap_or_else(|error| panic!("seed {seed}: {error}"));
        assert_eq!(system.observation_time(), Some(window), "seed {seed}");

        let x = || Expression::leaf(POINT_NAME);
        let constant = random.between(0, LARGEST_VALUE + 1);
        let active = Expression::state_active_between(x().greater(constant), x().equals(0_i64));
        let outputs = [
            ("high", x().greater(constant)),
            ("middle", x().within(1_i64, 3_i64)),
            ("moved", x().not_equals(constant).shift(-3)),
            ("active", active.clone()),
            ("active or door shut", active.or(!Expression::leaf("door"))),
            (
                "drawn intervals",
                mixed_tree(random, 3, &["door"], PointShifts::OutsideSetOperators),
            ),
            (
                "drawn points",
                point_tree(random, 3, PointShifts::OutsideSetOperators),
            ),
        ];
        system
            .derive(
                outputs
                    .iter()
                    .map(|(label, expression)| ((*label).to_owned(), expression.clone())),
            )
            .unwrap_or_else(|error| panic!("seed {seed}: {error}"));

        let exported: Chunk = exported(&system).into_iter().flatten().collect();
        let leaves = Leaves {
            intervals: [(
                "door".to_owned(),
                door.iter().map(|&(start, end)| span(start, end)).collect(),
            )]
            .into(),
            points: [(POINT_NAME.to_owned(), points)].into(),
        };
        let bindings = leaves.events();
        for (label, expression) in &outputs {
            let result = expression
                .evaluate(&bindings)
                .unwrap_or_else(|error| panic!("seed {seed}: {expression}: {error}"));
            let expected = narrowed_events(&result, window);
            let found = exported.get(*label).cloned().unwrap_or_default();
            assert!(
                same_events(&found, &expected),
                "seed {seed}: {label} = {expression}: exported {found:?}, expected {expected:?}"
            );
        }
    });
}

// Round trips

#[test]
fn a_system_round_trips_through_memory() {
    let (mut open_spans, mut at_end, mut not_finite) = (0, 0, 0);
    for_each_seed(property_cases(), |random, seed| {
        let system = drawn_system(random);
        open_spans += u64::from(
            system
                .intervals("up")
                .is_some_and(|up| up.open_start().is_some()),
        );
        let (ends, floats) = system
            .labels()
            .fold((false, false), |(ends, floats), label| {
                let events = system.get(label).expect("a listed label is held").events();
                let (end, float) = holds_edge_values(&events);
                (ends || end, floats || float)
            });
        at_end += u64::from(ends);
        not_finite += u64::from(floats);
        let back = imported(&system.description(), exported(&system))
            .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
        assert_same_system(&back, &system, &format!("seed {seed}"));
        assert_eq!(back.description(), system.description(), "seed {seed}");
        let up = back.intervals("up").expect("the timeline is imported");
        assert_open_span_observed(up, &format!("seed {seed}"));
    });
    assert!(
        open_spans * 4 > property_cases(),
        "some systems hold an open span: {open_spans} did"
    );
    assert!(
        at_end * 4 > property_cases(),
        "some systems hold a point stamped `i64::MAX`: {at_end} did"
    );
    assert!(
        not_finite * 4 > property_cases(),
        "some systems hold a float not finite: {not_finite} did"
    );
}

#[test]
fn every_sequence_round_trips_through_memory() {
    for_each_seed(property_cases(), |random, seed| {
        let system = drawn_system(random);
        for label in system.labels() {
            let sequence = system.get(label).expect("a listed label is held");
            let mut sink = MemorySink::new();
            io::export_sequence(sequence, &mut sink).expect("a memory sink takes every chunk");
            let mut source = MemorySource::from(sink.into_chunks());
            let back = io::import_sequence(&sequence.description(), &mut source)
                .unwrap_or_else(|error| panic!("seed {seed}, `{label}`: {error}"));
            assert_same_sequence(&back, sequence, &format!("seed {seed}, `{label}`"));
        }
    });
}

#[test]
fn an_empty_system_round_trips_with_or_without_an_observation_time() {
    let never_observed = StreamSystem::batch();
    assert!(exported(&never_observed).is_empty());
    let back = imported(&never_observed.description(), Vec::new()).unwrap();
    assert_eq!(back, never_observed);
    assert_eq!(back.observation_time(), None);

    let mut observed = StreamSystem::live();
    observed
        .set_observation_time(ObservationTime::new(0, 10).unwrap())
        .unwrap();
    observed
        .insert_stream(TimePointSequence::<f64>::new("temperature"))
        .unwrap();
    assert!(exported(&observed).is_empty());
    let back = imported(&observed.description(), Vec::new()).unwrap();
    assert_eq!(back, observed);
    assert_eq!(back.mode(), DatasetMode::Live);
}

#[test]
fn a_sequence_never_observed_round_trips_empty() {
    let sequence = Sequence::from(TimeIntervalSequence::new("up"));
    let mut sink = MemorySink::new();
    io::export_sequence(&sequence, &mut sink).unwrap();
    assert!(sink.chunks().is_empty());
    let back =
        io::import_sequence(&sequence.description(), &mut MemorySource::new(Vec::new())).unwrap();
    assert_eq!(back, sequence);
    assert_eq!(back.observation_time(), None);
}

// What export writes

#[test]
fn export_writes_one_chunk_per_stream_with_data_in_label_order() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "count",
            vec![TimePointEvent::new(3, 4_i64)],
        ))
        .unwrap();
    system
        .insert_stream(TimePointSequence::<bool>::new("alarm"))
        .unwrap();
    let mut door = TimeIntervalSequence::new("door");
    door.record_interval(0, Some(4)).unwrap();
    system.insert_stream(door).unwrap();
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_batch([interval(5, Some(8)), interval(5, None)])
        .unwrap();
    system.insert_stream(up).unwrap();

    assert_eq!(
        exported(&system),
        [
            chunk([("count", vec![point(3, 4_i64)])]),
            chunk([("door", vec![interval(0, Some(4))])]),
            chunk([("up", vec![interval(5, Some(8)), interval(5, None)])]),
        ]
    );
}

// Chunking independence

/// The events of `system` as units in time order per stream, each unit a
/// single event, or an interval not closed with the closed interval at the
/// same start, which no cut separates.
fn units(system: &StreamSystem) -> Vec<Vec<(String, Vec<Event>)>> {
    system
        .labels()
        .map(|label| {
            let events = system.get(label).expect("a listed label is held").events();
            let mut units: Vec<(String, Vec<Event>)> = Vec::new();
            for event in events {
                let joins = matches!(
                    (units.last(), &event),
                    (Some((_, last)), Event::Interval { start, end: None })
                        if matches!(last.as_slice(), [Event::Interval { start: closed, end: Some(_) }] if closed == start)
                );
                match units.last_mut() {
                    Some((_, last)) if joins => last.push(event),
                    _ => units.push((label.to_owned(), vec![event])),
                }
            }
            units
        })
        .collect()
}

/// The units of every stream, interleaved at random, each stream's in its
/// order.
fn interleaved(
    random: &mut Random,
    mut streams: Vec<Vec<(String, Vec<Event>)>>,
) -> Vec<(String, Vec<Event>)> {
    for units in &mut streams {
        units.reverse();
    }
    let mut merged = Vec::new();
    loop {
        streams.retain(|units| !units.is_empty());
        if streams.is_empty() {
            return merged;
        }
        let drawn = random.below(streams.len() as u64) as usize;
        merged.extend(streams[drawn].pop());
    }
}

/// `units` cut into chunks after the units where `cut_after` says so.
fn cut(units: Vec<(String, Vec<Event>)>, mut cut_after: impl FnMut(usize) -> bool) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut current = Chunk::new();
    for (index, (label, events)) in units.into_iter().enumerate() {
        current.entry(label).or_default().extend(events);
        if cut_after(index) {
            chunks.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[test]
fn imports_do_not_depend_on_how_the_events_are_cut_into_chunks() {
    let mut pairs = 0;
    for_each_seed(property_cases(), |random, seed| {
        let system = drawn_system(random);
        let description = system.description();
        let streams = units(&system);
        pairs += u64::from(
            streams
                .iter()
                .flatten()
                .any(|(_, events)| events.len() == 2),
        );
        let order = interleaved(random, streams);

        let one_chunk = cut(order.clone(), |_| false);
        let one_per_event = cut(order.clone(), |_| true);
        let cuts: Vec<bool> = (0..order.len()).map(|_| random.chance(1, 3)).collect();
        let random_cuts = cut(order, |index| cuts[index]);

        for (how, chunks) in [
            ("one chunk", one_chunk),
            ("one chunk per event", one_per_event),
            ("random cuts", random_cuts),
        ] {
            let back = imported(&description, chunks.clone())
                .unwrap_or_else(|error| panic!("seed {seed}, {how}: {error} for {chunks:?}"));
            assert_same_system(&back, &system, &format!("seed {seed}, {how}: {chunks:?}"));
        }
    });
    assert!(
        pairs * 10 > property_cases(),
        "some open spans hold something recorded across their open instant: {pairs} did"
    );
}

#[test]
fn separating_an_open_interval_from_a_closed_one_at_its_start_gives_the_closed_span_or_a_refusal() {
    let mut system = StreamSystem::batch();
    let mut up = Sequence::from(TimeIntervalSequence::new("up"));
    up.record_batch([interval(5, None), interval(5, Some(8))])
        .unwrap();
    system.insert_stream(up).unwrap();
    system
        .set_observation_time(ObservationTime::new(0, 20).unwrap())
        .unwrap();
    let description = system.description();

    let together = imported(&description, exported(&system)).unwrap();
    assert_eq!(together, system);
    assert_eq!(
        together
            .intervals("up")
            .and_then(TimeIntervalSequence::open_start),
        Some(5)
    );

    let apart = imported(
        &description,
        vec![
            chunk([("up", vec![interval(5, None)])]),
            chunk([("up", vec![interval(5, Some(8))])]),
        ],
    )
    .unwrap();
    let up = apart.intervals("up").unwrap();
    assert_eq!(up.open_start(), None);
    assert_eq!(common::bounds(up), [(5, 8)]);

    let closed_first = imported(
        &description,
        vec![
            chunk([("up", vec![interval(5, Some(8))])]),
            chunk([("up", vec![interval(5, None)])]),
        ],
    );
    assert_eq!(
        closed_first,
        Err(ImportError::Record(RecordError::Refused {
            stream: "up".to_owned(),
            error: SequenceError::Interval(IntervalError::StartBeforeLastEnd { end: 8, start: 5 }),
        }))
    );
}

// Refusals

#[test]
fn a_chunk_naming_an_undeclared_label_is_refused() {
    let system = drawn_system(&mut Random::new(7));
    let refused = imported(
        &system.description(),
        vec![chunk([("nowhere", vec![point(1, 1_i64)])])],
    );
    assert_eq!(
        refused,
        Err(ImportError::Record(RecordError::Unknown {
            stream: "nowhere".to_owned(),
        }))
    );

    let sequence = TimePointSequence::<i64>::new("count");
    let description = Sequence::from(sequence).description();
    let refused = io::import_sequence(
        &description,
        &mut MemorySource::new(vec![
            chunk([("count", vec![point(1, 1_i64)])]),
            chunk([("counts", vec![point(2, 1_i64)])]),
        ]),
    );
    assert_eq!(
        refused,
        Err(ImportError::Record(RecordError::Unknown {
            stream: "counts".to_owned(),
        }))
    );
}

#[test]
fn events_a_stream_does_not_accept_are_refused() {
    let description = SystemDescription::new(
        DatasetMode::Batch,
        None,
        vec![
            SequenceDescription::new("count", Some(DType::Integer), None, None),
            SequenceDescription::new("up", None, None, None),
        ],
    );
    assert_eq!(
        imported(&description, vec![chunk([("count", vec![point(1, 2.5)])])]),
        Err(ImportError::Record(RecordError::Refused {
            stream: "count".to_owned(),
            error: SequenceError::DTypeMismatch {
                expected: DType::Integer,
                found: DType::Float,
            },
        }))
    );
    assert_eq!(
        imported(
            &description,
            vec![chunk([("count", vec![interval(0, Some(1))])])]
        ),
        Err(ImportError::Record(RecordError::Refused {
            stream: "count".to_owned(),
            error: SequenceError::ShapeMismatch,
        }))
    );
    assert_eq!(
        imported(
            &description,
            vec![
                chunk([("up", vec![interval(0, None)])]),
                chunk([("up", vec![interval(4, Some(6))])]),
            ]
        ),
        Err(ImportError::Record(RecordError::Refused {
            stream: "up".to_owned(),
            error: SequenceError::Interval(IntervalError::AfterOpenSpan { open: 0, start: 4 }),
        }))
    );
}

#[test]
fn data_outside_the_described_observation_time_is_refused() {
    let observed = ObservationTime::new(0, 10).unwrap();
    let description = SystemDescription::new(
        DatasetMode::Batch,
        Some(observed),
        vec![SequenceDescription::new(
            "count",
            Some(DType::Integer),
            None,
            Some(observed),
        )],
    );
    let refused = imported(
        &description,
        vec![chunk([("count", vec![point(12, 1_i64)])])],
    );
    assert!(
        matches!(
            refused,
            Err(ImportError::Record(RecordError::NotCovering { requested, .. })) if requested == observed
        ),
        "{refused:?}"
    );
}

#[test]
fn a_description_that_describes_no_system_is_refused() {
    let description = SystemDescription::new(
        DatasetMode::Batch,
        None,
        vec![
            SequenceDescription::new("up", None, None, None),
            SequenceDescription::new("up", None, None, None),
        ],
    );
    assert_eq!(
        imported(&description, Vec::new()),
        Err(ImportError::Record(RecordError::Duplicate {
            stream: "up".to_owned(),
        }))
    );
}

/// The failure of [`FailingSource`] and [`FailingSink`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct DiskGone;

impl fmt::Display for DiskGone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the disk is gone")
    }
}

impl std::error::Error for DiskGone {}

/// A source that gives its chunks, then fails.
struct FailingSource(Vec<Chunk>);

impl Source for FailingSource {
    type Error = DiskGone;

    fn next_chunk(&mut self) -> Result<Option<Chunk>, DiskGone> {
        if self.0.is_empty() {
            Err(DiskGone)
        } else {
            Ok(Some(self.0.remove(0)))
        }
    }
}

/// A sink that takes `room` chunks, then fails.
struct FailingSink {
    room: usize,
    taken: Vec<Chunk>,
}

impl Sink for FailingSink {
    type Error = DiskGone;

    fn write_chunk(&mut self, chunk: Chunk) -> Result<(), DiskGone> {
        if self.taken.len() == self.room {
            return Err(DiskGone);
        }
        self.taken.push(chunk);
        Ok(())
    }
}

#[test]
fn a_source_error_is_passed_through() {
    let description = SystemDescription::new(
        DatasetMode::Batch,
        None,
        vec![SequenceDescription::new(
            "count",
            Some(DType::Integer),
            None,
            None,
        )],
    );
    let mut source = FailingSource(vec![chunk([("count", vec![point(1, 1_i64)])])]);
    let error = io::import_system(&description, &mut source).unwrap_err();
    assert_eq!(error, ImportError::Source(DiskGone));
    assert_eq!(error.to_string(), "the source failed: the disk is gone");
    assert_eq!(
        error.source().map(ToString::to_string),
        Some("the disk is gone".to_owned())
    );

    let error =
        io::import_sequence(&description.streams()[0], &mut FailingSource(Vec::new())).unwrap_err();
    assert_eq!(error, ImportError::Source(DiskGone));
}

#[test]
fn a_refusal_names_the_record_error() {
    let error: ImportError<DiskGone> = ImportError::Record(RecordError::Unknown {
        stream: "nowhere".to_owned(),
    });
    assert_eq!(
        error.to_string(),
        "the data was refused: no stream labelled `nowhere` in the system"
    );
    assert!(error.source().is_some());
}

#[test]
fn a_sink_error_is_passed_through_after_the_chunks_it_took() {
    let system = drawn_system(&mut Random::new(3));
    let chunks = exported(&system);
    assert!(
        chunks.len() >= 2,
        "the drawn system has two streams with data"
    );
    let mut sink = FailingSink {
        room: 1,
        taken: Vec::new(),
    };
    assert_eq!(io::export_system(&system, &mut sink), Err(DiskGone));
    assert_eq!(sink.taken, chunks[..1]);
}

#[test]
fn a_memory_source_gives_its_chunks_in_order_then_none() {
    let first = chunk([("a", vec![point(1, true)])]);
    let second = chunk([("b", vec![point(2, false)])]);
    let mut source = MemorySource::new([first.clone(), second.clone()]);
    assert_eq!(source.next_chunk(), Ok(Some(first)));
    assert_eq!(source.next_chunk(), Ok(Some(second)));
    assert_eq!(source.next_chunk(), Ok(None));
    assert_eq!(source.next_chunk(), Ok(None));
}

// The full path: description through JSON, data through memory

/// The system `system` gives back when its description is saved as JSON and
/// read back, and its data exported to memory and imported with the read
/// description; checks on the way that the JSON holds the description only
/// and validates against the system description schema.
#[cfg(feature = "json-schema")]
fn through_json_and_memory(system: &StreamSystem, context: &str) -> StreamSystem {
    const SYSTEM_KEYS: [&str; 3] = ["mode", "observation_time", "streams"];
    const STREAM_KEYS: [&str; 4] = ["type", "label", "unit", "observation_time"];

    let text = serde_json::to_string(&system.description()).expect("a description serialises");
    let document: serde_json::Value = serde_json::from_str(&text).expect("the text is JSON");
    let problems = validator::validate(
        &chronoloom::configuration::system_description_json_schema(),
        &document,
    );
    assert!(problems.is_empty(), "{context}: {problems:?} in {text}");
    let keys = |object: &serde_json::Value| -> Vec<String> {
        object
            .as_object()
            .expect("a description is a JSON object")
            .keys()
            .cloned()
            .collect()
    };
    for key in keys(&document) {
        assert!(
            SYSTEM_KEYS.contains(&key.as_str()),
            "{context}: `{key}` in {text}"
        );
    }
    for stream in document["streams"]
        .as_array()
        .expect("the streams are a list")
    {
        for key in keys(stream) {
            assert!(
                STREAM_KEYS.contains(&key.as_str()),
                "{context}: `{key}` in {text}"
            );
        }
    }

    let description: SystemDescription = serde_json::from_str(&text).expect("the text loads");
    assert_eq!(description, system.description(), "{context}");
    imported(&description, exported(system))
        .unwrap_or_else(|error| panic!("{context}: {error} for {system:?}"))
}

#[cfg(feature = "json-schema")]
#[test]
fn a_system_round_trips_through_a_json_description_and_memory() {
    for_each_seed(property_cases(), |random, seed| {
        let system = drawn_system(random);
        let back = through_json_and_memory(&system, &format!("seed {seed}"));
        assert_same_system(&back, &system, &format!("seed {seed}"));
        let up = back.intervals("up").expect("the timeline is imported");
        assert_open_span_observed(up, &format!("seed {seed}"));
    });
}

#[cfg(feature = "json-schema")]
#[test]
fn an_empty_or_never_observed_system_round_trips_through_a_json_description_and_memory() {
    let empty = StreamSystem::live();
    let back = through_json_and_memory(&empty, "empty");
    assert_eq!(back, empty);
    assert_eq!(back.mode(), DatasetMode::Live);

    let mut observed_empty = StreamSystem::batch();
    observed_empty
        .set_observation_time(ObservationTime::new(-3, 8).unwrap())
        .unwrap();
    assert_eq!(
        through_json_and_memory(&observed_empty, "observed, empty"),
        observed_empty
    );

    let mut never_observed = StreamSystem::batch();
    let mut up = TimeIntervalSequence::new("up");
    up.set_unit(Some(Unit::Seconds));
    never_observed.insert_stream(up).unwrap();
    never_observed
        .insert_stream(TimePointSequence::<String>::new("name"))
        .unwrap();
    let back = through_json_and_memory(&never_observed, "never observed");
    assert_eq!(back, never_observed);
    assert_eq!(back.observation_time(), None);
}

// Through a folder of Parquet files

#[cfg(feature = "parquet")]
mod through_a_folder {
    use chronoloom::io::parquet::ParquetSource;

    use super::events::assert_same_chunks;
    use super::temporary_folder::TemporaryFolder;
    use super::*;

    #[test]
    fn a_system_round_trips_through_a_folder() {
        for_each_seed(property_cases(), |random, seed| {
            let system = drawn_system(random);
            let folder = TemporaryFolder::new(&format!("io-system-{seed}"));
            io::parquet::save_system(&system, &folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            let back = io::parquet::load_system(&folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            assert_same_system(&back, &system, &format!("seed {seed}"));
            let up = back.intervals("up").expect("the timeline is loaded");
            assert_open_span_observed(up, &format!("seed {seed}"));
        });
    }

    #[test]
    fn the_streams_of_a_system_round_trip_through_a_folder_as_a_set() {
        for_each_seed(property_cases(), |random, seed| {
            let system = drawn_system(random);
            let streams: Vec<&Sequence> = system
                .labels()
                .map(|label| system.get(label).expect("a listed label is held"))
                .collect();
            let folder = TemporaryFolder::new(&format!("io-sequences-{seed}"));
            io::parquet::save_sequences(streams.iter().copied(), &folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            let back = io::parquet::load_sequences(&folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            assert_eq!(back.len(), streams.len(), "seed {seed}");
            for (back, sequence) in back.iter().zip(streams) {
                let context = format!("seed {seed}, `{}`", sequence.label());
                assert_same_sequence(back, sequence, &context);
            }
        });
    }

    #[test]
    fn a_saved_folder_gives_the_chunks_a_memory_sink_is_given() {
        for_each_seed(property_cases(), |random, seed| {
            let system = drawn_system(random);
            let folder = TemporaryFolder::new(&format!("io-chunks-{seed}"));
            io::parquet::save_system(&system, &folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            let mut source = ParquetSource::open_folder(&folder)
                .unwrap_or_else(|error| panic!("seed {seed}: {error} for {system:?}"));
            let chunks: Vec<Chunk> =
                std::iter::from_fn(|| source.next_chunk().expect("the chunk is read")).collect();
            assert_same_chunks(&chunks, &exported(&system), &format!("seed {seed}"));
        });
    }
}
