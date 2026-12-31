//! Configuration, behind the `serde` feature: the descriptions of sequences
//! and systems written and read back, built back into empty sequences and
//! systems, and the refusals of a description that describes none.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/observed_over.rs"]
mod observed_over;
#[cfg(feature = "json-schema")]
#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::stream_system::{DatasetMode, RecordError, StreamSystem};
use chronoloom::{
    DType, ObservationTime, Sequence, SequenceDescription, SystemDescription, TimeIntervalEvent,
    TimeIntervalSequence, TimePointEvent, TimePointSequence, Unit,
};

use common::{
    for_each_seed, observation_time, property_cases, span, spans, Random, DOMAIN_END, DOMAIN_START,
};
use observed_over::ObservedOver;

fn round_trip<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
    let text = serde_json::to_string(value).expect("the value serialises");
    serde_json::from_str(&text).expect("the document loads")
}

fn load<T: serde::de::DeserializeOwned>(document: &Json) -> Result<T, String> {
    serde_json::from_value(document.clone()).map_err(|error| error.to_string())
}

fn refusal<T: serde::de::DeserializeOwned>(document: &Json) -> String {
    match load::<T>(document) {
        Ok(_) => panic!("the document should have been refused: {document}"),
        Err(message) => message,
    }
}

/// Every dtype a sequence description names, and `None` for a timeline.
const DTYPES: [Option<DType>; 5] = [
    Some(DType::Bool),
    Some(DType::Integer),
    Some(DType::Float),
    Some(DType::Text),
    None,
];

/// The tag a description of `dtype` is written with.
fn tag(dtype: Option<DType>) -> &'static str {
    match dtype {
        Some(DType::Bool) => "bool",
        Some(DType::Integer) => "integer",
        Some(DType::Float) => "float",
        Some(DType::Text) => "text",
        None => "intervals",
        Some(other) => panic!("no tag known for {other}"),
    }
}

fn random_unit(random: &mut Random) -> Option<Unit> {
    match random.below(3) {
        0 => None,
        1 => Some(Unit::Seconds),
        _ => Some(Unit::Milliseconds),
    }
}

fn random_dtype(random: &mut Random) -> Option<DType> {
    DTYPES[random.below(DTYPES.len() as u64) as usize]
}

// ------------------------------------------------- sequence descriptions

#[test]
fn a_sequence_description_of_every_type_round_trips_with_and_without_unit_and_observation_time() {
    let observed = ObservationTime::new(-5, 40).unwrap();
    for dtype in DTYPES {
        for unit in [None, Some(Unit::Seconds), Some(Unit::Milliseconds)] {
            for observation_time in [None, Some(observed), Some(ObservationTime::everything())] {
                let description = SequenceDescription::new("a b/c", dtype, unit, observation_time);
                let written = serde_json::to_value(&description).unwrap();

                assert_eq!(written["label"], "a b/c");
                assert_eq!(written["type"], tag(dtype));
                assert_eq!(written.get("unit").is_some(), unit.is_some(), "{written}");
                assert_eq!(
                    written.get("observation_time").is_some(),
                    observation_time.is_some(),
                    "{written}"
                );
                assert_eq!(round_trip(&description), description);
            }
        }
    }
}

#[test]
fn a_sequence_description_has_a_stable_shape_and_holds_no_data() {
    let description = SequenceDescription::new(
        "latency",
        Some(DType::Float),
        Some(Unit::Milliseconds),
        Some(ObservationTime::new(0, 40).unwrap()),
    );
    assert_eq!(
        serde_json::to_value(&description).unwrap(),
        json!({
            "type": "float",
            "label": "latency",
            "unit": "milliseconds",
            "observation_time": [0, 40]
        })
    );
    assert_eq!(
        serde_json::to_value(SequenceDescription::new("up", None, None, None)).unwrap(),
        json!({"type": "intervals", "label": "up"})
    );
}

#[test]
fn a_tag_of_a_points_type_is_the_saved_name_of_its_dtype() {
    for dtype in DTYPES.into_iter().flatten() {
        assert_eq!(serde_json::to_value(dtype).unwrap(), tag(Some(dtype)));
        assert_eq!(dtype.to_string(), tag(Some(dtype)));
    }
}

#[test]
fn a_null_unit_or_observation_time_reads_as_none() {
    let description: SequenceDescription = load(&json!({
        "label": "p", "type": "integer", "unit": null, "observation_time": null
    }))
    .unwrap();
    assert_eq!(
        description,
        SequenceDescription::new("p", Some(DType::Integer), None, None)
    );
}

#[test]
fn an_unknown_unit_is_refused() {
    for unit in [json!("minutes"), json!("Seconds"), json!(1)] {
        let message = refusal::<SequenceDescription>(
            &json!({"label": "up", "type": "intervals", "unit": unit}),
        );
        assert!(!message.is_empty(), "{unit}");
    }
}

#[test]
fn an_empty_or_reversed_observation_time_is_refused() {
    for pair in [json!([5, 5]), json!([6, 5]), json!([]), json!([0, 10, 20])] {
        let message = refusal::<SequenceDescription>(
            &json!({"label": "up", "type": "intervals", "observation_time": pair}),
        );
        assert!(!message.is_empty(), "{pair}");
    }
}

#[test]
fn an_unknown_tag_is_refused_naming_it_and_the_tags_read() {
    for unknown in ["complex", "f64", "String", "value", "0"] {
        let message = refusal::<SequenceDescription>(&json!({"label": "p", "type": unknown}));
        assert!(
            message.contains(&format!("unknown variant `{unknown}`"))
                && message.contains("`integer`")
                && message.contains("`intervals`")
                && !message.contains("to be text"),
            "{message}"
        );
    }
    let message = refusal::<SequenceDescription>(&json!({"label": "p"}));
    assert!(message.contains("missing field `type`"), "{message}");
    let message = refusal::<SequenceDescription>(&json!({"type": "bool"}));
    assert!(message.contains("missing field `label`"), "{message}");
}

#[test]
fn a_tag_that_is_not_text_is_refused_naming_the_field() {
    for tag in not_text_tags() {
        let message = refusal::<SequenceDescription>(&json!({"label": "p", "type": tag}));
        assert!(
            message.contains("`type`") && message.contains("text"),
            "{tag}: {message}"
        );
    }
}

#[test]
fn a_format_field_and_data_fields_are_ignored() {
    let plain = json!({"label": "p", "type": "integer"});
    let mut older = plain.clone();
    older["format"] = json!(3);
    older["events"] = json!([{"timestamp": 1, "value": 2}]);
    assert_eq!(
        load::<SequenceDescription>(&older).unwrap(),
        load::<SequenceDescription>(&plain).unwrap()
    );
}

// --------------------------------------------------- system descriptions

/// A system description observed over `[0, 100)`, as every stream in it is.
fn system_of(streams: Vec<Json>) -> Json {
    json!({"mode": "batch", "observation_time": [0, 100], "streams": streams})
}

fn stream(label: &str, tag: &str) -> Json {
    json!({"type": tag, "label": label})
}

#[test]
fn a_system_description_round_trips_with_and_without_an_observation_time() {
    for mode in [DatasetMode::Batch, DatasetMode::Live] {
        for observation_time in [None, Some(ObservationTime::new(0, 50).unwrap())] {
            let streams = DTYPES
                .iter()
                .enumerate()
                .map(|(index, &dtype)| {
                    let unit = (index % 2 == 0).then_some(Unit::Seconds);
                    SequenceDescription::new(tag(dtype), dtype, unit, observation_time)
                })
                .collect();
            let description = SystemDescription::new(mode, observation_time, streams);
            let written = serde_json::to_value(&description).unwrap();

            let keys: Vec<&str> = written
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            if observation_time.is_some() {
                assert_eq!(keys, ["mode", "observation_time", "streams"], "{written}");
            } else {
                assert_eq!(keys, ["mode", "streams"], "{written}");
            }
            for stream in written["streams"].as_array().unwrap() {
                assert!(stream.get("observation_time").is_none(), "{written}");
            }
            assert_eq!(round_trip(&description), description);
        }
    }
}

#[test]
fn a_system_description_has_a_stable_shape() {
    let mut system = StreamSystem::live();
    let mut up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
    up.set_unit(Some(Unit::Seconds));
    system.insert_stream(up).unwrap();
    system
        .insert_stream(TimePointSequence::from_events(
            "count",
            vec![TimePointEvent::new(4, 3_i64)],
        ))
        .unwrap();

    assert_eq!(
        serde_json::to_value(system.description()).unwrap(),
        json!({
            "mode": "live",
            "observation_time": [0, 10],
            "streams": [
                {"type": "integer", "label": "count"},
                {"type": "intervals", "label": "up", "unit": "seconds"}
            ]
        })
    );
}

#[test]
fn a_stream_without_an_observation_time_reads_with_the_systems() {
    let description: SystemDescription = load(&system_of(vec![stream("p", "integer")])).unwrap();
    let observed = Some(ObservationTime::new(0, 100).unwrap());
    assert_eq!(description.streams()[0].observation_time(), observed);

    // One that gives the system's is read as it.
    let mut same = stream("p", "integer");
    same["observation_time"] = json!([0, 100]);
    assert_eq!(
        load::<SystemDescription>(&system_of(vec![same])).unwrap(),
        description
    );
}

#[test]
fn a_stream_observed_otherwise_than_its_system_is_refused_naming_it() {
    let mut other = stream("p", "integer");
    other["observation_time"] = json!([0, 10]);
    let message = refusal::<SystemDescription>(&system_of(vec![stream("q", "bool"), other]));
    assert!(
        message.contains("`p`")
            && !message.contains("`q`")
            && message.contains("[0, 10)")
            && message.contains("[0, 100)"),
        "{message}"
    );

    // A system observed over no instant has no stream observed over one.
    let mut observed = stream("p", "intervals");
    observed["observation_time"] = json!([0, 10]);
    let message = refusal::<SystemDescription>(&json!({"mode": "batch", "streams": [observed]}));
    assert!(
        message.contains("`p`") && message.contains("no instant"),
        "{message}"
    );
}

#[test]
fn a_label_that_appears_twice_is_refused_naming_it() {
    let message = refusal::<SystemDescription>(&system_of(vec![
        stream("p", "integer"),
        stream("p", "bool"),
    ]));
    assert!(
        message.contains("`p`") && message.contains("twice"),
        "{message}"
    );
}

#[test]
fn a_stream_of_an_unknown_tag_is_refused_by_label_and_tag() {
    let message = refusal::<SystemDescription>(&system_of(vec![
        stream("good", "integer"),
        stream("odd", "complex"),
    ]));
    assert!(
        message.contains("`odd`")
            && !message.contains("`good`")
            && message.contains("`complex`")
            && message.contains("`intervals`"),
        "{message}"
    );

    // Named whichever of its label and its tag comes first in the text.
    for stream in [
        r#"{"label": "odd", "type": "complex"}"#,
        r#"{"type": "complex", "unit": "seconds", "label": "odd"}"#,
    ] {
        let text = format!(r#"{{"mode": "batch", "streams": [{stream}]}}"#);
        let message = serde_json::from_str::<SystemDescription>(&text)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("`odd`") && message.contains("`complex`"),
            "{message}"
        );
    }

    // A refused field, not only a refused tag, is named by label too.
    let text =
        r#"{"mode": "batch", "streams": [{"type": "integer", "unit": "hours", "label": "odd"}]}"#;
    let message = serde_json::from_str::<SystemDescription>(text)
        .unwrap_err()
        .to_string();
    assert!(message.contains("`odd`"), "{message}");
}

#[test]
fn a_stream_without_a_text_tag_is_refused_naming_it() {
    let message = refusal::<SystemDescription>(&system_of(vec![json!({"label": "p"})]));
    assert!(
        message.contains("`p`") && message.contains("missing field `type`"),
        "{message}"
    );
    for tag in not_text_tags() {
        let text = format!(r#"{{"mode": "batch", "streams": [{{"type": {tag}, "label": "p"}}]}}"#);
        let message = serde_json::from_str::<SystemDescription>(&text)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("`p`") && message.contains("`type`") && message.contains("text"),
            "{tag}: {message}"
        );
    }
}

#[test]
fn a_stream_without_a_label_or_a_system_without_a_mode_is_refused() {
    let message =
        refusal::<SystemDescription>(&system_of(vec![json!({"key": "p", "type": "integer"})]));
    assert!(message.contains("missing field `label`"), "{message}");

    let message = refusal::<SystemDescription>(&json!({"mode": "streaming", "streams": []}));
    assert!(message.contains("streaming"), "{message}");
    assert!(refusal::<SystemDescription>(&json!({"streams": []})).contains("mode"));
}

#[test]
fn tags_and_keys_given_as_utf_8_bytes_load_as_text() {
    let document = system_of(vec![stream("p", "integer"), stream("t", "intervals")]);
    let from_bytes: SystemDescription = load_from_bytes(&document).unwrap();
    assert_eq!(from_bytes, load::<SystemDescription>(&document).unwrap());

    // A key that is not UTF-8 is not the tag: it is read as any key the
    // description does not know.
    let mut odd = stream("p", "integer");
    odd[NOT_UTF_8] = json!(1);
    let document = system_of(vec![odd]);
    assert_eq!(
        load_from_bytes::<SystemDescription>(&document).unwrap(),
        load::<SystemDescription>(&document).unwrap()
    );
}

#[test]
fn a_tag_given_as_bytes_that_are_not_utf_8_is_refused_as_not_text() {
    let document = system_of(vec![stream("p", NOT_UTF_8)]);
    let message = load_from_bytes::<SystemDescription>(&document).unwrap_err();
    assert!(
        message.contains("`p`") && message.contains("`type`") && message.contains("text"),
        "{message}"
    );
}

// ------------------------------------------- descriptions of the values

/// A random sequence of any dtype or a timeline, with a unit, observed over
/// a random observation time.
fn random_sequence(random: &mut Random) -> Sequence {
    let at = |random: &mut Random| random.between(DOMAIN_START, DOMAIN_END);
    let observed = observation_time(random);
    let mut sequence: Sequence = match random_dtype(random) {
        Some(DType::Bool) => TimePointSequence::from_events(
            "flag",
            (0..random.below(5))
                .map(|_| TimePointEvent::new(at(random), random.chance(1, 2)))
                .collect(),
        )
        .with_observed_over(observed)
        .into(),
        Some(DType::Integer) => TimePointSequence::from_events(
            "count",
            (0..random.below(5))
                .map(|_| TimePointEvent::new(at(random), random.between(0, 4)))
                .collect(),
        )
        .with_observed_over(observed)
        .into(),
        Some(DType::Float) => TimePointSequence::from_events(
            "temperature",
            (0..random.below(5))
                .map(|_| TimePointEvent::new(at(random), random.between(-20, 20) as f64 / 4.0))
                .collect(),
        )
        .with_observed_over(observed)
        .into(),
        Some(_) => TimePointSequence::from_events(
            "log",
            (0..random.below(5))
                .map(|_| TimePointEvent::new(at(random), format!("line {}", random.below(9))))
                .collect(),
        )
        .with_observed_over(observed)
        .into(),
        None => TimeIntervalSequence::from_spans("up", spans(random, 5))
            .with_observed_over(observed)
            .into(),
    };
    sequence.set_unit(random_unit(random));
    sequence
}

#[test]
fn a_sequence_built_from_its_description_is_empty_and_describes_back_the_same() {
    for_each_seed(property_cases(), |random, _| {
        let sequence = random_sequence(random);
        let description = sequence.description();
        assert_eq!(description.label(), sequence.label());
        assert_eq!(description.dtype(), sequence.dtype());
        assert_eq!(description.unit(), sequence.unit());
        assert_eq!(description.observation_time(), sequence.observation_time());

        let empty = Sequence::from_description(&description);
        assert!(empty.is_empty());
        assert_eq!(empty.description(), description);
        assert_eq!(round_trip(&description), description);
    });
}

#[test]
fn an_empty_sequence_of_every_type_is_built_from_a_description() {
    for dtype in DTYPES {
        let observed = ObservationTime::new(2, 9).unwrap();
        let description = SequenceDescription::new("s", dtype, Some(Unit::Seconds), Some(observed));
        let sequence = Sequence::from_description(&description);
        assert_eq!(sequence.dtype(), dtype);
        assert_eq!(sequence.label(), "s");
        assert_eq!(sequence.unit(), Some(Unit::Seconds));
        assert_eq!(sequence.observation_time(), Some(observed));
        assert!(sequence.is_empty());
        if dtype.is_none() {
            let timeline = sequence.as_time_interval().unwrap();
            assert!(!timeline.is_open() && timeline.is_observed(2) && !timeline.contains(2));
        }
    }
}

/// A random system of every shape and dtype, units and modes drawn.
fn random_system(random: &mut Random) -> StreamSystem {
    let mut system = StreamSystem::batch();
    for _ in 0..random.below(6) {
        let mut sequence = random_sequence(random);
        sequence.set_label(format!("{} {}", sequence.label(), random.below(4)));
        // A label drawn twice keeps the first stream.
        let _ = system.insert_stream(sequence);
    }
    if random.chance(1, 2) {
        system.set_mode(DatasetMode::Live);
    }
    system
}

#[test]
fn a_system_built_from_its_description_is_empty_and_describes_back_the_same() {
    for_each_seed(property_cases(), |random, _| {
        let system = random_system(random);
        let description = system.description();
        assert_eq!(description.mode(), system.mode());
        assert_eq!(description.observation_time(), system.observation_time());
        let labels: Vec<&str> = description
            .streams()
            .iter()
            .map(SequenceDescription::label)
            .collect();
        assert!(system.labels().eq(labels));
        for stream in description.streams() {
            assert_eq!(stream.observation_time(), system.observation_time());
            assert_eq!(
                Some(stream),
                system
                    .get(stream.label())
                    .map(Sequence::description)
                    .as_ref()
            );
        }

        let empty = StreamSystem::from_description(&description).unwrap();
        assert!(empty
            .labels()
            .all(|label| empty.get(label).is_some_and(Sequence::is_empty)));
        assert_eq!(empty.description(), description);
        assert_eq!(round_trip(&description), description);
    });
}

#[test]
fn a_system_described_with_a_label_twice_is_refused() {
    let streams = vec![
        SequenceDescription::new("p", Some(DType::Integer), None, None),
        SequenceDescription::new("p", None, None, None),
    ];
    assert_eq!(
        StreamSystem::from_description(&SystemDescription::new(DatasetMode::Batch, None, streams)),
        Err(RecordError::Duplicate {
            stream: "p".to_owned()
        })
    );
}

#[test]
fn a_system_described_with_a_stream_observed_otherwise_is_refused() {
    let system_time = ObservationTime::new(0, 100).unwrap();
    let stream_time = ObservationTime::new(0, 10).unwrap();
    for (system, stream) in [
        (Some(system_time), Some(stream_time)),
        (Some(system_time), None),
        (None, Some(stream_time)),
    ] {
        let description = SystemDescription::new(
            DatasetMode::Live,
            system,
            vec![
                SequenceDescription::new("a", None, None, system),
                SequenceDescription::new("p", Some(DType::Float), None, stream),
            ],
        );
        let error = StreamSystem::from_description(&description).unwrap_err();
        assert_eq!(
            error,
            RecordError::ObservationTimeDiffers {
                stream: "p".to_owned(),
                stream_observation_time: stream,
                system_observation_time: system,
            }
        );
        assert!(error.to_string().contains("`p`"), "{error}");
    }
}

#[test]
fn an_empty_system_description_builds_an_empty_system_in_its_mode() {
    let observed = ObservationTime::new(3, 7).unwrap();
    let description = SystemDescription::new(DatasetMode::Live, Some(observed), vec![]);
    let system = StreamSystem::from_description(&description).unwrap();
    assert!(system.is_empty());
    assert_eq!(system.mode(), DatasetMode::Live);
    assert_eq!(system.observation_time(), Some(observed));
    assert_eq!(system.description(), description);
    assert_eq!(round_trip(&description), description);
}

#[test]
fn a_system_built_from_a_description_records_as_one_built_in_code() {
    use chronoloom::Event;
    use std::collections::BTreeMap;

    let mut in_code = StreamSystem::batch();
    in_code
        .insert_stream(TimeIntervalSequence::new("door"))
        .unwrap();
    in_code
        .insert_stream(TimePointSequence::<f64>::new("heat"))
        .unwrap();
    let mut built = StreamSystem::from_description(&round_trip(&in_code.description())).unwrap();

    let batch = BTreeMap::from([
        (
            "door".to_owned(),
            vec![Event::Interval {
                start: 0,
                end: Some(10),
            }],
        ),
        (
            "heat".to_owned(),
            vec![Event::Point(TimePointEvent::new(4, 21.5.into()))],
        ),
    ]);
    in_code.record_batch(batch.clone()).unwrap();
    built.record_batch(batch).unwrap();
    assert_eq!(built, in_code);
}

// ------------------------------------------------- other values

#[test]
fn an_observation_time_is_one_pair() {
    let observed = ObservationTime::new(0, 30).unwrap();
    assert_eq!(serde_json::to_value(observed).unwrap(), json!([0, 30]));
    assert_eq!(round_trip(&observed), observed);
    assert_eq!(
        round_trip(&ObservationTime::everything()),
        ObservationTime::everything()
    );
    for refused in [
        json!([5, 5]),
        json!([6, 5]),
        json!([[0, 10]]),
        json!([]),
        json!([0, 10, 20]),
    ] {
        assert!(
            serde_json::from_value::<ObservationTime>(refused.clone()).is_err(),
            "{refused}"
        );
    }
}

#[test]
fn an_interval_event_writes_its_end_as_a_number_and_refuses_one_before_its_start() {
    let to_the_end = TimeIntervalEvent::new(4, i64::MAX, String::from("x")).unwrap();
    assert_eq!(
        serde_json::to_value(&to_the_end).unwrap(),
        json!({"start": 4, "end": i64::MAX, "value": "x"})
    );
    assert_eq!(round_trip(&to_the_end), to_the_end);
    assert!(serde_json::from_value::<TimeIntervalEvent<String>>(
        json!({"start": 4, "end": null, "value": "x"})
    )
    .is_err());

    let event = refusal::<TimeIntervalEvent<String>>(&json!({"start": 3, "end": 1, "value": "x"}));
    assert!(event.contains("strictly after"), "{event}");
}

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_of_a_unit_accepts_both_units_and_nothing_else() {
    let schema = serde_json::to_value(schemars::schema_for!(Unit)).unwrap();
    for unit in [Unit::Seconds, Unit::Milliseconds] {
        let document = serde_json::to_value(unit).unwrap();
        assert!(
            validator::validate(&schema, &document).is_empty(),
            "{document}"
        );
    }
    for document in [json!("minutes"), json!(null), json!(1)] {
        assert!(
            !validator::validate(&schema, &document).is_empty(),
            "{document}"
        );
    }
}

// ------------------------------------------------- tags given otherwise

/// Tags that are not text: every variant index of the tagged enums, and
/// values of the other types.
fn not_text_tags() -> Vec<Json> {
    let mut tags: Vec<Json> = (0..=5).map(|index| json!(index)).collect();
    tags.extend([
        json!(-1),
        json!(0.0),
        json!(true),
        json!(null),
        json!(["integer"]),
        json!({"kind": "integer"}),
    ]);
    tags
}

/// A JSON value read as a format that writes strings as bytes would give it:
/// every key, and every value of a `type` field, as bytes; the key or tag
/// `NOT_UTF_8` as bytes that are not UTF-8. Other values read as JSON gives them, since a
/// derived enumeration buffered by `serde` reads no bytes.
struct AsBytes<'a> {
    value: &'a Json,
    tag: bool,
}

impl<'a> AsBytes<'a> {
    fn new(value: &'a Json) -> Self {
        Self { value, tag: false }
    }
}

const NOT_UTF_8: &str = "not UTF-8";

impl<'de> serde::Deserializer<'de> for AsBytes<'_> {
    type Error = serde_json::Error;

    fn deserialize_any<V: serde::de::Visitor<'de>>(
        self,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        use serde::de::value::{MapDeserializer, SeqDeserializer};
        match self.value {
            Json::String(tag) if self.tag && tag == NOT_UTF_8 => visitor.visit_bytes(&[0xff, 0xfe]),
            Json::String(tag) if self.tag => visitor.visit_bytes(tag.as_bytes()),
            Json::Array(values) => {
                visitor.visit_seq(SeqDeserializer::new(values.iter().map(AsBytes::new)))
            }
            Json::Object(entries) => {
                visitor.visit_map(MapDeserializer::new(entries.iter().map(|(key, value)| {
                    let value = AsBytes {
                        value,
                        tag: key == "type",
                    };
                    let key: &[u8] = if key == NOT_UTF_8 {
                        &[0xff, 0xfe]
                    } else {
                        key.as_bytes()
                    };
                    (key, value)
                })))
            }
            other => other.clone().deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: serde::de::Visitor<'de>>(
        self,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self.value {
            Json::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: serde::de::Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: serde::de::Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.value.clone().deserialize_enum(name, variants, visitor)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

impl<'de, 'a> serde::de::IntoDeserializer<'de, serde_json::Error> for AsBytes<'a> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

fn load_from_bytes<T: serde::de::DeserializeOwned>(document: &Json) -> Result<T, String> {
    T::deserialize(AsBytes::new(document)).map_err(|error| error.to_string())
}

// -------------------------------------------------------------- the guide

/// The lines of the first code block after `heading`, without the fences.
fn first_block(lines: impl Iterator<Item = String>, heading: &str, fence: &str) -> Vec<String> {
    lines
        .skip_while(|line| line != heading)
        .skip_while(|line| line != fence)
        .skip(1)
        .take_while(|line| line != "```")
        .collect()
}

#[test]
fn the_guide_example_is_the_doctest_of_the_configuration_module() {
    let guide = include_str!("../guide/saving-and-loading.md")
        .lines()
        .map(str::to_owned);
    let module = include_str!("../src/configuration/mod.rs")
        .lines()
        .map(|line| line.strip_prefix("//!").unwrap_or(line))
        .map(|line| line.strip_prefix(' ').unwrap_or(line).to_owned());

    let documented = first_block(guide, "# Saving and loading", "```rust");
    let tested = first_block(
        module,
        "Configuration: what a sequence or a system is, without its data, in its",
        "```",
    );

    assert!(!documented.is_empty());
    assert_eq!(documented, tested);
}

/// `value` written to JSON and read back.
fn json_round_trip<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let written = serde_json::to_string(value).expect("a value of the expression model writes");
    serde_json::from_str(&written).expect("what was written reads back")
}

#[test]
fn the_expression_model_round_trips() {
    use chronoloom::expression::{Category, Causality, Operator, Shape};

    let operators = [
        Operator::Not,
        Operator::And,
        Operator::Or,
        Operator::Shift { alpha: -3 },
        Operator::Transform {
            alpha: i64::MIN,
            beta: i64::MAX,
        },
        Operator::Equals {
            constant: chronoloom::Value::from(true),
        },
        Operator::Less {
            constant: chronoloom::Value::from(i64::MIN),
        },
        Operator::Greater {
            constant: chronoloom::Value::from(-0.0),
        },
        Operator::Equals {
            constant: chronoloom::Value::from("say \"hi\""),
        },
        Operator::StateActiveBetween,
    ];
    for operator in operators {
        assert_eq!(json_round_trip(&operator), operator);
    }
    for shape in [
        Shape::Points(DType::Bool),
        Shape::Points(DType::Integer),
        Shape::Points(DType::Float),
        Shape::Points(DType::Text),
        Shape::Intervals,
    ] {
        assert_eq!(json_round_trip(&shape), shape);
    }
    for causality in [
        Causality::PastOnly,
        Causality::BoundedFuture(3),
        Causality::UnboundedFuture,
    ] {
        assert_eq!(json_round_trip(&causality), causality);
    }
    for category in [
        Category::Value,
        Category::Time,
        Category::Set,
        Category::Shape,
    ] {
        assert_eq!(json_round_trip(&category), category);
    }
}

#[test]
fn an_expression_with_every_operator_round_trips_and_keeps_its_notation() {
    use chronoloom::expression::Expression;

    let leaf = Expression::leaf;
    let expression = leaf("a")
        .and(!leaf("door open"))
        .and(leaf("c"))
        .or(leaf("say \"hi\"").shift(-3))
        .transform(i64::MIN, i64::MAX)
        .shift(i64::MAX);
    let read = json_round_trip(&expression);

    assert_eq!(read, expression);
    assert_eq!(read.to_string(), expression.to_string());
    assert_eq!(
        read.to_string(),
        "shift(transform(a ∧ ¬\"door open\" ∧ c ∨ shift(\"say \\\"hi\\\"\", -3), \
         -9223372036854775808, 9223372036854775807), 9223372036854775807)"
    );
    assert_eq!(
        serde_json::to_value(leaf("a").shift(2)).expect("an expression writes"),
        json!({"apply": {"operator": {"shift": {"alpha": 2}}, "arguments": [{"leaf": "a"}]}})
    );
}

#[test]
fn a_state_active_between_round_trips_and_keeps_its_notation() {
    use chronoloom::expression::{Expression, Operator};

    let leaf = Expression::leaf;
    let expression = Expression::state_active_between(
        leaf("motion").equals("start"),
        leaf("motion").equals("end"),
    );
    let read = json_round_trip(&expression);

    assert_eq!(read, expression);
    assert_eq!(
        read.to_string(),
        "state_active_between(motion = \"start\", motion = \"end\")"
    );
    assert_eq!(
        serde_json::to_value(Operator::StateActiveBetween).expect("an operator writes"),
        json!("state_active_between")
    );
}

#[test]
fn an_expression_with_a_constant_of_each_dtype_round_trips_and_keeps_its_notation() {
    use chronoloom::expression::{Expression, Operator};

    let leaf = Expression::leaf;
    let expression = leaf("X")
        .greater(10.0)
        .and(leaf("X").less(-0.5))
        .or(leaf("count").less(3_i64).shift(2))
        .or(leaf("flag").equals(true))
        .or(leaf("motion").equals("say \"hi\""));
    let read = json_round_trip(&expression);

    assert_eq!(read, expression);
    assert_eq!(read.to_string(), expression.to_string());
    assert_eq!(
        read.to_string(),
        "X > 10.0 ∧ X < -0.5 ∨ shift(count < 3, 2) ∨ flag = true ∨ motion = \"say \\\"hi\\\"\""
    );
    assert_eq!(
        serde_json::to_value(Operator::Greater {
            constant: chronoloom::Value::from(30.0)
        })
        .expect("an operator writes"),
        json!({"greater": {"constant": {"float": 30.0}}})
    );
    // The known caveat of `Value`: a float that is not finite writes as
    // `null`, which does not load back.
    let not_finite = serde_json::to_value(leaf("X").greater(f64::INFINITY)).expect("it writes");
    assert_eq!(
        not_finite["apply"]["operator"],
        json!({"greater": {"constant": {"float": null}}})
    );
    assert!(serde_json::from_value::<Expression>(not_finite).is_err());
}

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_of_an_expression_accepts_every_operator_and_refuses_other_trees() {
    use chronoloom::expression::Expression;

    let schema = serde_json::to_value(schemars::schema_for!(Expression)).unwrap();
    let leaf = Expression::leaf;
    let accepted = [
        leaf("a"),
        leaf("door open"),
        leaf(""),
        leaf("a")
            .and(!leaf("door open"))
            .and(leaf("c"))
            .or(leaf("say \"hi\"").shift(-3))
            .transform(i64::MIN, i64::MAX)
            .shift(i64::MAX),
        leaf("X").greater(10.0).and(leaf("X").less(-1.5)),
        leaf("count").less(3_i64),
        leaf("flag").equals(true),
        leaf("motion").equals("start"),
    ];
    for expression in accepted {
        let document = serde_json::to_value(&expression).unwrap();
        let problems = validator::validate(&schema, &document);
        assert!(problems.is_empty(), "{problems:#?}\nin {document}");
    }

    let refused = [
        json!({"leaf": 1}),
        json!("a"),
        json!({"apply": {"operator": "xor", "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": {"shift": {}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": {"shift": {"alpha": 1.5}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": "not"}}),
        json!({"apply": {"operator": {"greater": {}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": {"greater": {"constant": 1.0}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": {"less": {"constant": {"decimal": 1}}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": {"equals": {"constant": {"text": 1}}}, "arguments": [{"leaf": "a"}]}}),
        json!({"apply": {"operator": "not", "arguments": [{"leaf": 2}]}}),
    ];
    for document in refused {
        assert!(
            !validator::validate(&schema, &document).is_empty(),
            "{document}"
        );
        assert!(
            serde_json::from_value::<Expression>(document.clone()).is_err(),
            "the schema and the reader disagree on {document}"
        );
    }
}

#[test]
fn an_operator_is_saved_as_its_name_holding_its_parameters() {
    use chronoloom::expression::{Operator, Shape};

    assert_eq!(
        serde_json::to_value(Operator::Shift { alpha: -3 }).expect("an operator writes"),
        json!({"shift": {"alpha": -3}})
    );
    assert_eq!(
        serde_json::to_value(Operator::And).expect("an operator writes"),
        json!("and")
    );
    assert_eq!(
        serde_json::to_value(Shape::Points(DType::Float)).expect("a shape writes"),
        json!({"points": "float"})
    );
}
