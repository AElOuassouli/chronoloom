//! Every point dtype through a stream system without processors: inserted, read
//! back, recorded into, refused when the dtype is wrong, sliced, observed, and
//! saved and loaded.
//!
//! The tests run over a table with one row per [`DType`], each with typed sample
//! values, so adding a dtype means adding one row to [`rows`]. Values are
//! compared with [`Same`], floats bit for bit, so `f64::NAN` equals itself and
//! `-0.0` differs from `0.0`.

use std::collections::{BTreeMap, BTreeSet};

use chronoloom::primitives::{Event, TimeIntervalEvent, TimePointEvent, Timestamp, Value};
use chronoloom::sequences::{
    DType, ObservationTime, SequenceError, TimeIntervalSequence, TimePointSequence,
};
use chronoloom::stream_system::{PointValue, RecordError, Sequence, StreamSystem};

/// Events to record into a system, by the label of the stream they go to.
type Batch = BTreeMap<String, Vec<Event>>;

/// The instants the tests record points at.
/// As many as the largest number of samples of a row, so the points carry
/// every sample of every row.
const INSTANTS: [Timestamp; 9] = [10, 20, 30, 40, 50, 60, 70, 80, 90];
/// The distance between [`INSTANTS`]: the sample of an instant is picked by
/// the instant divided by it.
const STEP: Timestamp = 10;
/// The instants left by [`SLICE`] and by [`stream_observation_time`].
const KEPT: [Timestamp; 2] = [20, 30];
/// The range the systems are sliced to.
const SLICE: std::ops::Range<Timestamp> = 15..35;

/// Points of one dtype, with typed sample values: a row of the table.
trait Row {
    /// The dtype of the row.
    fn dtype(&self) -> DType;
    /// Insert an empty stream of this dtype labelled `id`.
    fn insert(&self, system: &mut StreamSystem, id: &str);
    /// Push one point at each of `instants` for `id`, carrying [`Row::value`].
    fn push(&self, batch: &mut Batch, id: &str, instants: &[Timestamp]);
    /// The instants of the stream under `id`, read with `points::<T>()`, after
    /// checking that each point carries the sample of its instant; `None` when
    /// the stream holds no point sequence of this dtype.
    fn read(&self, system: &StreamSystem, id: &str) -> Option<Vec<Timestamp>>;
    /// Check that the points of the stream under `id` carry every sample, and
    /// that no two neighbouring points carry the same one.
    fn assert_carries_every_sample(&self, system: &StreamSystem, id: &str);
    /// Check that the point streams under `id` of `left` and `right` are the
    /// same, their values compared with [`Same`].
    fn assert_same_points(&self, left: &StreamSystem, right: &StreamSystem, id: &str);
}

/// Equality of values that tells every value apart from every other: floats
/// are compared bit for bit, so `f64::NAN` is the same as itself and `-0.0` is
/// not the same as `0.0`. A document keeps only the canonical NaN: any other
/// NaN loads as `f64::NAN`, so the rows sample that one only.
trait Same: PointValue {
    fn same(&self, other: &Self) -> bool;
}

impl Same for bool {
    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl Same for i64 {
    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

impl Same for f64 {
    fn same(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Same for String {
    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// The sample values of one dtype: the point at an instant carries the sample
/// numbered by the instant divided by [`STEP`], modulo the number of samples,
/// so a point read back can be checked wherever it lands after slicing, and
/// the points at [`INSTANTS`] carry every sample, neighbours different ones.
struct Samples<T>(Vec<T>);

impl<T: Same> Samples<T> {
    fn value(&self, instant: Timestamp) -> T {
        let count = i64::try_from(self.0.len()).expect("few samples");
        let index =
            usize::try_from(instant.div_euclid(STEP).rem_euclid(count)).expect("non negative");
        self.0[index].clone()
    }
}

impl<T: Same + Into<Value>> Row for Samples<T> {
    fn dtype(&self) -> DType {
        T::DTYPE
    }

    fn insert(&self, system: &mut StreamSystem, id: &str) {
        system
            .insert_stream(TimePointSequence::<T>::new(id))
            .expect("every stream is accepted");
    }

    fn push(&self, batch: &mut Batch, id: &str, instants: &[Timestamp]) {
        batch
            .entry(id.to_owned())
            .or_default()
            .extend(instants.iter().map(|&instant| {
                Event::Point(TimePointEvent::new(instant, self.value(instant).into()))
            }));
    }

    fn read(&self, system: &StreamSystem, id: &str) -> Option<Vec<Timestamp>> {
        let points = system.points::<T>(id)?;
        for event in points.iter() {
            assert!(
                event.value().same(&self.value(event.timestamp())),
                "the {} point at {} of `{id}` carries {:?}",
                T::DTYPE,
                event.timestamp(),
                event.value()
            );
        }
        Some(points.iter().map(TimePointEvent::timestamp).collect())
    }

    fn assert_carries_every_sample(&self, system: &StreamSystem, id: &str) {
        let points = system.points::<T>(id).expect("a stream of this dtype");
        for sample in &self.0 {
            assert!(
                points.iter().any(|event| event.value().same(sample)),
                "no {} point of `{id}` carries {sample:?}",
                T::DTYPE
            );
        }
        for pair in points.as_slice().windows(2) {
            assert!(
                !pair[0].value().same(pair[1].value()),
                "the {} points of `{id}` at {} and {}",
                T::DTYPE,
                pair[0].timestamp(),
                pair[1].timestamp()
            );
        }
    }

    fn assert_same_points(&self, left: &StreamSystem, right: &StreamSystem, id: &str) {
        let (left, right) = (left.points::<T>(id), right.points::<T>(id));
        let (Some(left), Some(right)) = (left, right) else {
            panic!("`{id}` holds {} points on one side only", T::DTYPE);
        };
        assert_eq!(left.label(), right.label(), "the label of `{id}`");
        assert_eq!(
            left.observation_time(),
            right.observation_time(),
            "the observation time of `{id}`"
        );
        assert_eq!(left.len(), right.len(), "the points of `{id}`");
        for (left, right) in left.iter().zip(right.iter()) {
            assert!(
                left.timestamp() == right.timestamp() && left.value().same(right.value()),
                "the points of `{id}`: {left:?} and {right:?}"
            );
        }
    }
}

/// The table: one row per dtype. A new dtype is one more row here.
fn rows() -> Vec<Box<dyn Row>> {
    vec![
        Box::new(Samples(vec![false, true])),
        Box::new(Samples(vec![-7_i64, 0, 42, i64::MAX, i64::MIN])),
        Box::new(Samples(vec![
            -1.5_f64,
            0.0,
            // Seventeen digits that a parser that is not correctly rounded
            // loads one unit in the last place off (at most nine samples: one
            // per instant).
            0.985_690_694_632_869_5,
            f64::MAX,
            f64::MIN_POSITIVE,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.0,
        ])),
        Box::new(Samples(vec![
            String::new(),
            "boot".to_owned(),
            "été".to_owned(),
            "a \"quoted\"\nline".to_owned(),
        ])),
    ]
}

fn span(start: Timestamp, end: Timestamp) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).expect("test spans are valid")
}

/// The observation time the systems are observed over, which keeps [`KEPT`].
fn stream_observation_time() -> ObservationTime {
    ObservationTime::new(18, 32).unwrap()
}

/// A system holding one stream of `row`'s dtype under `id`, with a point at
/// each of [`INSTANTS`].
fn recorded(row: &dyn Row, id: &str) -> StreamSystem {
    let mut system = StreamSystem::batch();
    row.insert(&mut system, id);
    let mut batch = Batch::new();
    row.push(&mut batch, id, &INSTANTS);
    system
        .record_batch(batch)
        .expect("points of the stream's dtype");
    system
}

/// Check that `left` and `right` are the same system: the same mode, and the
/// same streams, their point values compared with [`Same`].
fn assert_same_system(left: &StreamSystem, right: &StreamSystem) {
    assert_eq!(left.mode(), right.mode(), "the mode");
    assert!(left.labels().eq(right.labels()), "the streams");
    for id in left.labels() {
        let dtype = left.get(id).and_then(Sequence::dtype);
        assert_eq!(
            dtype,
            right.get(id).and_then(Sequence::dtype),
            "the dtype of `{id}`"
        );
        match dtype {
            None => assert_eq!(left.get(id), right.get(id), "the timeline `{id}`"),
            Some(dtype) => rows()
                .iter()
                .find(|row| row.dtype() == dtype)
                .expect("every dtype has a row")
                .assert_same_points(left, right, id),
        }
    }
}

/// Check that the stream under `id` holds `row`'s dtype and the points at
/// `instants`, and is read as no other dtype.
fn assert_holds(system: &StreamSystem, row: &dyn Row, id: &str, instants: &[Timestamp]) {
    assert_eq!(
        system.get(id).map(Sequence::dtype),
        Some(Some(row.dtype())),
        "the dtype of `{id}`"
    );
    assert_eq!(
        row.read(system, id).as_deref(),
        Some(instants),
        "the {} points of `{id}`",
        row.dtype()
    );
    assert!(system.intervals(id).is_none(), "`{id}` is no timeline");
    for other in rows().iter().filter(|other| other.dtype() != row.dtype()) {
        assert!(
            other.read(system, id).is_none(),
            "`{id}` of dtype {} read as {}",
            row.dtype(),
            other.dtype()
        );
    }
}

#[test]
fn the_table_has_one_row_per_dtype() {
    let dtypes: Vec<DType> = rows().iter().map(|row| row.dtype()).collect();
    let distinct: BTreeSet<String> = dtypes.iter().map(ToString::to_string).collect();

    assert_eq!(
        distinct.len(),
        dtypes.len(),
        "a dtype has two rows: {dtypes:?}"
    );
    assert_eq!(
        dtypes,
        [DType::Bool, DType::Integer, DType::Float, DType::Text],
        "every dtype has a row"
    );
}

#[test]
fn a_stream_of_every_dtype_is_inserted_and_read_back_as_its_dtype() {
    for row in rows() {
        let mut system = StreamSystem::batch();
        row.insert(&mut system, "stream");

        assert_eq!(system.len(), 1);
        assert_holds(&system, row.as_ref(), "stream", &[]);
    }
}

#[test]
fn points_of_every_dtype_are_recorded_into_a_stream_of_their_dtype() {
    for row in rows() {
        let system = recorded(row.as_ref(), "stream");

        assert_holds(&system, row.as_ref(), "stream", &INSTANTS);
        row.assert_carries_every_sample(&system, "stream");

        // A second batch adds to the points already there.
        let mut system = system;
        let mut batch = Batch::new();
        row.push(&mut batch, "stream", &[5, 25]);
        system
            .record_batch(batch)
            .expect("points of the stream's dtype");
        assert_holds(
            &system,
            row.as_ref(),
            "stream",
            &[5, 10, 20, 25, 30, 40, 50, 60, 70, 80, 90],
        );
    }
}

#[test]
fn points_of_every_other_dtype_are_refused_naming_both_dtypes_and_nothing_is_recorded() {
    for expected in rows() {
        for found in rows()
            .into_iter()
            .filter(|found| found.dtype() != expected.dtype())
        {
            let mut system = recorded(expected.as_ref(), "target");
            found.insert(&mut system, "companion");
            system
                .insert_stream(TimeIntervalSequence::new("up"))
                .expect("every stream is accepted");
            let before = system.clone();

            // Valid events for other streams around the mistyped one: the
            // batch is refused whole.
            let mut batch = Batch::new();
            found.push(&mut batch, "companion", &INSTANTS);
            batch.insert(
                "up".to_owned(),
                vec![Event::Interval {
                    start: 0,
                    end: Some(10),
                }],
            );
            found.push(&mut batch, "target", &[50]);
            expected.push(&mut batch, "target", &[100]);

            let error = system
                .record_batch(batch)
                .expect_err("a point of another dtype");

            assert_eq!(
                error,
                RecordError::Refused {
                    stream: "target".to_owned(),
                    error: SequenceError::DTypeMismatch {
                        expected: expected.dtype(),
                        found: found.dtype(),
                    },
                },
            );
            let message = error.to_string();
            assert!(
                message.contains(&expected.dtype().to_string())
                    && message.contains(&found.dtype().to_string()),
                "{message}"
            );
            assert_same_system(&system, &before);
        }
    }
}

#[test]
fn slicing_a_stream_of_every_dtype_keeps_its_dtype() {
    for row in rows() {
        let system = recorded(row.as_ref(), "stream");

        let sliced = system.slice(SLICE);

        assert_holds(&sliced, row.as_ref(), "stream", &KEPT);
        assert_holds(&system, row.as_ref(), "stream", &INSTANTS);
        assert_eq!(sliced.mode(), system.mode());
    }
}

#[test]
fn observing_a_stream_of_every_dtype_keeps_its_dtype() {
    for row in rows() {
        let mut system = recorded(row.as_ref(), "stream");

        system
            .observe(&stream_observation_time())
            .expect("observing is accepted");

        assert_holds(&system, row.as_ref(), "stream", &KEPT);
        assert_eq!(
            system.get("stream").and_then(Sequence::observation_time),
            Some(stream_observation_time())
        );
    }
}

#[cfg(feature = "serde")]
fn round_trip(system: &StreamSystem) -> StreamSystem {
    let saved = serde_json::to_value(system).expect("the system serialises");
    let keys: Vec<&str> = saved
        .as_object()
        .expect("a system is an object")
        .keys()
        .map(String::as_str)
        .collect();
    if system.observation_time().is_some() {
        assert_eq!(
            keys,
            ["format", "mode", "observation_time", "streams"],
            "{saved}"
        );
    } else {
        assert_eq!(keys, ["format", "mode", "streams"], "{saved}");
    }
    assert_eq!(saved["format"], 3);

    let text = serde_json::to_string(system).expect("the system serialises");
    serde_json::from_str(&text).expect("the document loads")
}

#[cfg(feature = "serde")]
#[test]
fn a_system_of_every_dtype_saves_and_loads_unchanged() {
    for row in rows() {
        let system = recorded(row.as_ref(), "stream");

        let loaded = round_trip(&system);

        assert_same_system(&loaded, &system);
        assert_holds(&loaded, row.as_ref(), "stream", &INSTANTS);
        row.assert_carries_every_sample(&loaded, "stream");

        let mut empty = StreamSystem::batch();
        row.insert(&mut empty, "empty");
        let loaded = round_trip(&empty);
        assert_same_system(&loaded, &empty);
        assert_holds(&loaded, row.as_ref(), "empty", &[]);
    }
}

#[cfg(feature = "serde")]
#[test]
fn a_point_stream_of_every_dtype_is_tagged_with_the_saved_name_of_its_dtype() {
    for row in rows() {
        let dtype = row.dtype();
        let system = recorded(row.as_ref(), "stream");

        let saved = serde_json::to_value(&system).expect("the system serialises");
        let tag = saved["streams"][0]["type"].clone();
        assert_eq!(
            tag,
            serde_json::to_value(dtype).expect("a dtype serialises")
        );
        assert_eq!(tag, dtype.to_string());
        assert_eq!(serde_json::from_value::<DType>(tag).ok(), Some(dtype));

        let loaded: StreamSystem = serde_json::from_value(saved).expect("the document loads");
        assert_eq!(
            loaded.get("stream").and_then(|sequence| sequence.dtype()),
            Some(dtype)
        );
        assert_same_system(&loaded, &system);
    }
}

/// The id of the stream of `dtype` in the system holding every dtype.
fn id_of(dtype: DType) -> String {
    dtype.to_string()
}

/// Check that `system` holds every dtype under [`id_of`] with the points at
/// `instants`, and the timeline `up`.
fn assert_holds_every_dtype(
    system: &StreamSystem,
    instants: &[Timestamp],
    timeline: &TimeIntervalSequence,
) {
    for row in rows() {
        assert_holds(system, row.as_ref(), &id_of(row.dtype()), instants);
        if instants == INSTANTS {
            row.assert_carries_every_sample(system, &id_of(row.dtype()));
        }
    }
    assert_eq!(system.intervals("up"), Some(timeline));
    assert_eq!(system.get("up").map(Sequence::dtype), Some(None));
    assert_eq!(system.len(), rows().len() + 1);
}

#[test]
fn a_system_holding_every_dtype_and_a_timeline_goes_through_every_step() {
    let mut system = StreamSystem::live();
    for row in rows() {
        row.insert(&mut system, &id_of(row.dtype()));
    }
    system
        .insert_stream(TimeIntervalSequence::new("up"))
        .expect("every stream is accepted");

    // Record: one batch carries every dtype and the spans.
    let mut batch = Batch::new();
    for row in rows() {
        row.push(&mut batch, &id_of(row.dtype()), &INSTANTS);
    }
    batch.insert(
        "up".to_owned(),
        vec![Event::Interval {
            start: 10,
            end: Some(30),
        }],
    );
    system
        .record_batch(batch)
        .expect("every event matches its stream");
    // The timeline shares the system's observation time, which the points grew.
    let timeline = TimeIntervalSequence::from_spans("up", vec![span(10, 30)])
        .with_observation_time(
            system
                .observation_time()
                .expect("the batch grew the observation time"),
        );
    assert_holds_every_dtype(&system, &INSTANTS, &timeline);

    // Refuse: every dtype recorded into the stream of the next dtype, after
    // valid events for every stream.
    let before = system.clone();
    let table = rows();
    let mut batch = Batch::new();
    for row in &table {
        row.push(&mut batch, &id_of(row.dtype()), &[100]);
    }
    batch.insert(
        "up".to_owned(),
        vec![Event::Interval {
            start: 60,
            end: Some(70),
        }],
    );
    for (index, found) in table.iter().enumerate() {
        let expected = &table[(index + 1) % table.len()];
        found.push(&mut batch, &id_of(expected.dtype()), &[110]);
    }
    let error = system
        .record_batch(batch)
        .expect_err("points of another dtype");
    // Streams are checked in label order: the first mismatch is the text
    // points recorded into the bool stream.
    assert_eq!(
        error,
        RecordError::Refused {
            stream: "bool".to_owned(),
            error: SequenceError::DTypeMismatch {
                expected: DType::Bool,
                found: DType::Text,
            },
        },
    );
    assert_same_system(&system, &before);

    // Slice.
    let sliced = system.slice(SLICE);
    assert_holds_every_dtype(&sliced, &KEPT, &timeline.slice(SLICE));
    assert_eq!(sliced.mode(), system.mode());

    // Observe.
    let mut observed = system.clone();
    observed
        .observe(&stream_observation_time())
        .expect("observing is accepted");
    let mut observed_timeline = timeline.clone();
    observed_timeline.observe(&stream_observation_time());
    assert_holds_every_dtype(&observed, &KEPT, &observed_timeline);

    // Save and load.
    #[cfg(feature = "serde")]
    {
        let loaded = round_trip(&system);
        assert_same_system(&loaded, &system);
        assert_eq!(loaded.mode(), chronoloom::stream_system::DatasetMode::Live);
        assert_holds_every_dtype(&loaded, &INSTANTS, &timeline);
        assert_same_system(&round_trip(&observed), &observed);
    }
}
