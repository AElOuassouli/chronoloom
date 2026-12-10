//! Saving and loading, behind the `serde` feature: lossless round trips of
//! sequences and systems, and the refusals of a document that would
//! break an invariant.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/observed_over.rs"]
mod observed_over;
#[path = "common/open_spans.rs"]
mod open_spans;
#[path = "common/time_order.rs"]
mod time_order;
#[cfg(feature = "json-schema")]
#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::serialisation::FORMAT_VERSION;
use chronoloom::stream_system::{DatasetMode, StreamSystem};
use chronoloom::{
    DType, Event, IntervalError, ObservationTime, TimeIntervalEvent, TimeIntervalSequence,
    TimePointEvent, TimePointSequence, Unit,
};

use common::{
    bounds, for_each_seed, observation_time, property_cases, span, spans, Random, DOMAIN_END,
    DOMAIN_START,
};
use observed_over::ObservedOver;
use open_spans::{assert_open_span_observed, maybe_open_timeline};
use time_order::spans_in_time_order;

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

// ------------------------------------------------------------- sequences

#[test]
fn random_timelines_round_trip_losslessly() {
    for_each_seed(property_cases(), |random, _| {
        let mut timeline = TimeIntervalSequence::from_spans("up", spans(random, 6))
            .with_observed_over(observation_time(random));
        match random.below(3) {
            0 => timeline = timeline.transform(-2, 3).unwrap(),
            1 => timeline = timeline.complement(),
            _ => {}
        }
        timeline.set_unit(random_unit(random));

        let loaded = round_trip(&timeline);

        assert_eq!(loaded, timeline);
        assert_eq!(bounds(&loaded), bounds(&timeline));
        assert_eq!(loaded.observation_time(), timeline.observation_time());
        assert_eq!(loaded.label(), timeline.label());
        assert_eq!(loaded.unit(), timeline.unit());
        assert_eq!(loaded.active_duration(), timeline.active_duration());
    });
}

#[test]
fn random_point_sequences_round_trip_losslessly() {
    for_each_seed(property_cases(), |random, _| {
        let events = (0..random.below(8))
            .map(|order| {
                TimePointEvent::new(random.between(DOMAIN_START, DOMAIN_END), order as i64)
            })
            .collect();
        let mut points = TimePointSequence::from_events("readings", events)
            .with_observed_over(observation_time(random));
        points.set_unit(random_unit(random));

        assert_eq!(round_trip(&points), points);
    });
}

/// No unit, or one of the units, at random.
fn random_unit(random: &mut Random) -> Option<Unit> {
    match random.below(3) {
        0 => None,
        1 => Some(Unit::Seconds),
        _ => Some(Unit::Milliseconds),
    }
}

#[test]
fn a_timeline_document_has_a_stable_shape() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10), span(20, 30)])
        .with_observation_time(ObservationTime::new(0, 40).unwrap());

    assert_eq!(
        serde_json::to_value(&up).unwrap(),
        json!({
            "format": 3,
            "label": "up",
            "observation_time": [0, 40],
            "spans": [[0, 10], [20, 30]]
        })
    );
    assert_eq!(FORMAT_VERSION, 3);
}

#[test]
fn a_unit_is_saved_in_lower_case_and_left_out_when_there_is_none() {
    let mut latency = TimePointSequence::from_events("latency", vec![TimePointEvent::new(1, 2.5)]);
    let without = serde_json::to_value(&latency).unwrap();
    assert!(without.get("unit").is_none(), "{without}");

    latency.set_unit(Some(Unit::Milliseconds));
    let with = serde_json::to_value(&latency).unwrap();
    assert_eq!(with["unit"], "milliseconds");
    assert_eq!(round_trip(&latency), latency);

    let mut up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)])
        .with_observation_time(ObservationTime::new(0, 40).unwrap());
    assert!(serde_json::to_value(&up).unwrap().get("unit").is_none());
    up.set_unit(Some(Unit::Seconds));
    assert_eq!(
        serde_json::to_value(&up).unwrap(),
        json!({
            "format": 3,
            "label": "up",
            "unit": "seconds",
            "observation_time": [0, 40],
            "spans": [[0, 10]]
        })
    );
    assert_eq!(round_trip(&up), up);
}

#[test]
fn a_sequence_document_without_a_unit_loads_with_none() {
    let up: TimeIntervalSequence =
        load(&json!({"format": 3, "label": "up", "spans": [[0, 10]]})).unwrap();
    let points: TimePointSequence<i64> =
        load(&json!({"format": 3, "label": "p", "events": []})).unwrap();
    let null: TimePointSequence<i64> =
        load(&json!({"format": 3, "label": "p", "unit": null, "events": []})).unwrap();

    assert_eq!(up.unit(), None);
    assert_eq!(points.unit(), None);
    assert_eq!(null.unit(), None);
}

#[test]
fn an_unknown_unit_is_refused() {
    for unit in [json!("minutes"), json!("Seconds"), json!(1)] {
        let message = refusal::<TimeIntervalSequence>(
            &json!({"format": 3, "label": "up", "unit": unit, "spans": []}),
        );
        assert!(!message.is_empty(), "{unit}");
    }
}

#[test]
fn the_units_of_the_streams_of_a_system_round_trip() {
    let mut up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
    up.set_unit(Some(Unit::Seconds));
    let mut latency = TimePointSequence::from_events("latency", vec![TimePointEvent::new(1, 2.5)]);
    latency.set_unit(Some(Unit::Milliseconds));
    let plain = TimePointSequence::from_events("count", vec![TimePointEvent::new(1, 3_i64)]);

    let mut system = StreamSystem::batch();
    system.insert_stream(up).unwrap();
    system.insert_stream(latency).unwrap();
    system.insert_stream(plain).unwrap();

    let saved = serde_json::to_value(&system).unwrap();
    let units: Vec<Option<&Json>> = saved["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stream| stream.get("unit"))
        .collect();
    assert_eq!(
        units,
        [None, Some(&json!("milliseconds")), Some(&json!("seconds"))]
    );
    assert_eq!(round_trip(&system), system);
}

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_of_a_unit_accepts_both_units_and_nothing_else() {
    let schema = serde_json::to_value(schemars::schema_for!(Unit)).unwrap();

    for unit in [Unit::Seconds, Unit::Milliseconds] {
        let document = serde_json::to_value(unit).unwrap();
        let problems = validator::validate(&schema, &document);
        assert!(problems.is_empty(), "{problems:#?}\nin {document}");
    }
    for document in [json!("minutes"), json!(null), json!(1)] {
        assert!(
            !validator::validate(&schema, &document).is_empty(),
            "{document}"
        );
    }
}

#[test]
fn a_format_2_sequence_document_is_refused() {
    let interval = json!({
        "format": 2,
        "attribute": {"name": "up"},
        "transformation": [0, 0],
        "spans": [[0, 10]]
    });
    let point = json!({"format": 2, "attribute": {"name": "p"}, "events": []});

    for message in [
        refusal::<TimeIntervalSequence>(&interval),
        refusal::<TimePointSequence<i64>>(&point),
    ] {
        assert!(
            message.contains("unsupported format version 2"),
            "{message}"
        );
    }
}

#[test]
fn labels_with_spaces_and_symbols_round_trip() {
    let a = TimeIntervalSequence::from_spans("air temperature", vec![span(0, 10)]);
    let b = TimeIntervalSequence::from_spans("B", vec![span(5, 20)]);
    let derived = a.transform(1, 2).unwrap().union(&b).complement();
    assert_eq!(derived.label(), "¬((air temperature)[1, 2] ∪ B)");

    for timeline in [a, derived] {
        let loaded = round_trip(&timeline);
        assert_eq!(loaded.label(), timeline.label());
        assert_eq!(loaded, timeline);
    }

    let mut points = TimePointSequence::from_events("p", vec![TimePointEvent::new(1, 4_i64)]);
    points.set_label("x \\ \"y\" ∩ ¬z");
    let loaded = round_trip(&points);
    assert_eq!(loaded.label(), "x \\ \"y\" ∩ ¬z");
    assert_eq!(loaded, points);
}

#[test]
fn an_open_span_is_written_with_a_null_end_and_round_trips() {
    let mut up = TimeIntervalSequence::new("up");
    up.insert(span(0, 10)).unwrap();
    up.start_at(20).unwrap();

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[0, 10], [20, null]]));
    // The observation time grew from the span and the start's instant.
    assert_eq!(document["observation_time"], json!([0, 21]));

    let loaded = round_trip(&up);
    assert_eq!(loaded, up);
    assert_eq!(loaded.open_start(), Some(20));
}

#[test]
fn an_open_span_over_a_narrower_observation_time_is_written_from_its_start_and_round_trips() {
    let mut up =
        TimeIntervalSequence::new("up").with_observation_time(ObservationTime::new(0, 30).unwrap());
    up.insert(span(0, 5)).unwrap();
    up.start_at(10).unwrap();
    // Known to the end of the observation time.
    assert_eq!(bounds(&up), [(0, 5), (10, 30)]);

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[0, 5], [10, null]]));
    assert_eq!(round_trip(&up), up);

    // Cut before its start, the timeline is closed, and saved closed.
    let cut = up.slice(..8);
    let document = serde_json::to_value(&cut).unwrap();
    assert_eq!(document["spans"], json!([[0, 5]]));
    assert_eq!(document["observation_time"], json!([0, 8]));
    assert_eq!(round_trip(&cut), cut);
}

#[test]
fn a_timeline_document_refuses_an_open_span_starting_outside_its_observation_time() {
    for observation_time in [json!([0, 10]), json!([0, 8]), json!([12, 30])] {
        let refused = refusal::<TimeIntervalSequence>(&json!({
            "format": 3, "label": "up", "observation_time": observation_time,
            "spans": [[10, null]]
        }));
        assert!(refused.contains("open span starting at 10"), "{refused}");
    }
}

#[test]
fn timelines_narrowed_at_random_round_trip_without_a_null_observation_time() {
    for_each_seed(property_cases(), |random, _| {
        let mut timeline = maybe_open_timeline(random, "up");
        match random.below(3) {
            0 => {
                let (from, to) = (
                    random.between(DOMAIN_START - 4, DOMAIN_END + 4),
                    random.between(DOMAIN_START - 4, DOMAIN_END + 4),
                );
                timeline = timeline.slice(from..to);
            }
            1 => timeline.narrow_to(observation_time(random)),
            _ => {}
        }
        assert_open_span_observed(&timeline, "narrowed");

        let document = serde_json::to_value(&timeline).unwrap();
        assert_ne!(
            document.get("observation_time"),
            Some(&Json::Null),
            "{document}"
        );
        assert_eq!(round_trip(&timeline), timeline, "{document}");
    });
}

#[test]
fn a_re_opened_span_is_written_from_the_instant_it_was_opened_and_round_trips() {
    let mut up = TimeIntervalSequence::new("up");
    up.insert(span(0, 10)).unwrap();
    up.start_at(10).unwrap();
    assert_eq!(bounds(&up), [(0, 11)]);

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[0, 10], [10, null]]));
    let mut loaded = round_trip(&up);
    assert_eq!(loaded, up);
    assert_eq!(loaded.open_start(), Some(0));
    assert_eq!(loaded.end_at(5), Err(IntervalError::NoOpenSpan { end: 5 }));
}

#[test]
fn a_span_recorded_across_the_open_instant_is_written_closed_and_round_trips() {
    let up_to_twenty = ObservationTime::new(i64::MIN, 20).unwrap();
    let mut opened = TimeIntervalSequence::new("up").with_observation_time(up_to_twenty);
    opened.start_at(10).unwrap();
    // Derived: `insert` refuses a span reaching across the open instant.
    let up = opened.union(
        &TimeIntervalSequence::from_spans("up", vec![span(5, 20)])
            .with_observation_time(up_to_twenty),
    );

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[5, 10], [10, 20], [10, null]]));
    let mut loaded = round_trip(&up);
    assert_eq!(loaded, up);

    loaded.end_at(15).unwrap();
    assert_eq!(bounds(&loaded), [(5, 20)]);
}

#[test]
fn a_recorded_span_starting_at_the_open_instant_round_trips() {
    let mut opened = TimeIntervalSequence::new("up")
        .with_observation_time(ObservationTime::new(0, 100).unwrap());
    opened.start_at(10).unwrap();
    // Derived: `insert` refuses a span reaching across the open instant.
    let up = opened.union(
        &TimeIntervalSequence::from_spans("up", vec![span(5, 20)])
            .with_observation_time(ObservationTime::new(0, 100).unwrap()),
    );

    // Sliced from the open instant: nothing closed before it.
    let sliced = up.slice(10..);
    assert_eq!(
        serde_json::to_value(&sliced).unwrap()["spans"],
        json!([[10, 20], [10, null]])
    );
    // Narrowed to an observation time starting inside the span closed before it.
    let mut narrowed = up.clone();
    narrowed.observe(&ObservationTime::new(7, 100).unwrap());
    assert_eq!(
        serde_json::to_value(&narrowed).unwrap()["spans"],
        json!([[7, 10], [10, 20], [10, null]])
    );

    for (cut, closed) in [(sliced, vec![(10, 20)]), (narrowed, vec![(7, 20)])] {
        let mut loaded = round_trip(&cut);
        assert_eq!(loaded, cut);
        loaded.end_at(15).unwrap();
        assert_eq!(bounds(&loaded), closed);
    }
}

#[test]
fn an_open_timeline_cut_anywhere_round_trips_and_ends_alike() {
    for_each_seed(property_cases(), |random, _| {
        let pieces = spans_in_time_order(random, 6);
        let Some(&(since, _)) = pieces.last() else {
            return;
        };
        let mut up = TimeIntervalSequence::new("up").with_observed_over(observation_time(random));
        for &(start, end) in &pieces[..pieces.len() - 1] {
            up.start_at(start).unwrap();
            up.end_at(end).unwrap();
        }
        up.start_at(since).unwrap();
        // Sometimes a span recorded across the open instant.
        if random.chance(1, 2) {
            let start = random.between(DOMAIN_START - 4, since);
            let _ = up.insert(span(start, since + random.between(1, 20)));
        }

        // Sliced at a random window, sometimes one starting at the open
        // instant, or narrowed to a random observation time.
        let cut = match random.below(3) {
            0 => up.slice(since..since + random.between(1, DOMAIN_END)),
            1 => {
                let start = random.between(DOMAIN_START - 4, DOMAIN_END);
                up.slice(start..start + random.between(1, DOMAIN_END))
            }
            _ => {
                let mut narrowed = up.clone();
                narrowed.narrow_to(observation_time(random));
                narrowed
            }
        };

        let mut loaded = round_trip(&cut);
        assert_eq!(loaded, cut);
        let mut ended = cut.clone();
        let end = random.between(DOMAIN_START - 4, DOMAIN_END + 20);
        assert_eq!(loaded.end_at(end), ended.end_at(end));
        assert_eq!(loaded, ended);
    });
}

#[test]
fn a_null_end_loads_as_open_and_the_end_of_time_as_closed() {
    let open: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "spans": [[0, 5], [8, null]]
    }))
    .unwrap();
    assert_eq!(open.open_start(), Some(8));
    // Without an observation time, it grows from the data: known at the start
    // only, as after a start.
    assert_eq!(bounds(&open), [(0, 5), (8, 9)]);
    assert!(!open.is_observed(9));
    assert_eq!(
        open.observation_time(),
        Some(ObservationTime::new(0, 9).unwrap())
    );

    let closed: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "spans": [[0, 5], [8, i64::MAX]]
    }))
    .unwrap();
    assert!(!closed.is_open());
    assert_eq!(bounds(&closed), [(0, 5), (8, i64::MAX)]);

    let message = refusal::<TimeIntervalSequence>(&json!({
        "format": 3, "label": "up", "spans": [[i64::MAX, null]]
    }));
    assert!(message.contains("end of time"), "{message}");
}

#[test]
fn spans_after_an_open_span_load_merged_into_it() {
    for spans in [
        json!([[0, null], [5, null]]),
        json!([[5, null], [0, null]]),
        json!([[0, null], [10, 20]]),
    ] {
        let timeline: TimeIntervalSequence = load(&json!({
            "format": 3, "label": "up", "spans": spans,
            "observation_time": [-100, 100]
        }))
        .unwrap();
        assert_eq!(bounds(&timeline), [(0, 100)]);
        assert_eq!(timeline.open_start(), Some(0));
    }
}

#[test]
fn an_open_span_loads_known_to_the_end_of_the_observation_time() {
    let timeline: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "spans": [[10, null], [35, 40]],
        "observation_time": [0, 60]
    }))
    .unwrap();

    // The open span covers the observation time to its end, as after a start.
    assert_eq!(
        timeline.observation_time(),
        Some(ObservationTime::new(0, 60).unwrap())
    );
    assert_eq!(bounds(&timeline), [(10, 60)]);
    assert_eq!(timeline.open_start(), Some(10));
    assert!(!timeline.is_observed(60));
    assert_eq!(round_trip(&timeline), timeline);
}

#[test]
fn an_observation_time_is_one_pair() {
    let observed = ObservationTime::new(0, 30).unwrap();
    assert_eq!(serde_json::to_value(observed).unwrap(), json!([0, 30]));
    assert_eq!(round_trip(&observed), observed);
    assert_eq!(
        round_trip(&ObservationTime::everything()),
        ObservationTime::everything()
    );

    // An empty or reversed pair observes no instant, and is refused, as is
    // anything but one pair.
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
fn a_sequence_round_trips_with_and_without_an_observation_time() {
    // Observed over no instant: the key is left out.
    let unobserved = TimeIntervalSequence::new("up");
    let document = serde_json::to_value(&unobserved).unwrap();
    assert!(document.get("observation_time").is_none(), "{document}");
    assert_eq!(round_trip(&unobserved), unobserved);

    let readings = TimePointSequence::<i64>::new("readings");
    let document = serde_json::to_value(&readings).unwrap();
    assert!(document.get("observation_time").is_none(), "{document}");
    assert_eq!(round_trip(&readings), readings);

    // A point at the last instant adds nothing, so the key is left out too.
    let mut last = TimePointSequence::new("readings");
    last.insert(TimePointEvent::new(i64::MAX, 1_i64));
    assert_eq!(last.observation_time(), None);
    assert_eq!(round_trip(&last), last);

    // Observed over a span wider than the data: the key holds it.
    let up = TimeIntervalSequence::from_spans("up", vec![span(2, 5)])
        .with_observation_time(ObservationTime::new(0, 10).unwrap());
    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["observation_time"], json!([0, 10]));
    assert_eq!(round_trip(&up), up);

    let readings = TimePointSequence::from_events("readings", vec![TimePointEvent::new(3, 1_i64)])
        .with_observation_time(ObservationTime::everything());
    let document = serde_json::to_value(&readings).unwrap();
    assert_eq!(document["observation_time"], json!([i64::MIN, i64::MAX]));
    assert_eq!(round_trip(&readings), readings);
}

#[test]
fn a_sequence_refuses_an_empty_observation_time() {
    for observation_time in [json!([10, 10]), json!([10, 0])] {
        refusal::<TimeIntervalSequence>(&json!({
            "format": 3, "label": "up", "observation_time": observation_time, "spans": []
        }));
        refusal::<TimePointSequence<i64>>(&json!({
            "format": 3, "label": "p", "observation_time": observation_time, "events": []
        }));
    }
}

#[test]
fn a_timeline_document_with_a_null_observation_time_grows_it_from_its_spans() {
    // As in a point document, `null` reads as a missing key.
    let closed: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "observation_time": null, "spans": [[0, 5]]
    }))
    .unwrap();
    assert_eq!(closed.observation_time(), ObservationTime::new(0, 5).ok());
    assert!(!closed.is_open());

    let open: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "observation_time": null, "spans": [[0, 5], [10, null]]
    }))
    .unwrap();
    assert_eq!(open.observation_time(), ObservationTime::new(0, 11).ok());
    assert_eq!(open.open_start(), Some(10));
}

#[test]
fn a_timeline_document_with_a_null_observation_time_and_no_spans_is_unobserved() {
    let timeline: TimeIntervalSequence = load(&json!({
        "format": 3, "label": "up", "observation_time": null, "spans": []
    }))
    .unwrap();
    assert_eq!(timeline.observation_time(), None);
    assert!(!timeline.is_open());
    assert!(timeline.is_empty());
}

#[test]
fn a_point_document_with_a_null_observation_time_grows_it_from_its_events() {
    // In a point document, `null` reads as a missing key.
    let points: TimePointSequence<i64> = load(&json!({
        "format": 3, "label": "readings", "observation_time": null,
        "events": [{"timestamp": 7, "value": 1}, {"timestamp": 2, "value": 2}]
    }))
    .unwrap();
    assert_eq!(
        points.observation_time(),
        Some(ObservationTime::new(2, 8).unwrap())
    );
}

#[test]
fn a_derived_timeline_observed_over_no_instant_is_closed_and_round_trips() {
    let mut f =
        TimeIntervalSequence::new("f").with_observation_time(ObservationTime::new(0, 100).unwrap());
    f.start_at(20).unwrap();
    let g = TimeIntervalSequence::new("g")
        .with_observation_time(ObservationTime::new(200, i64::MAX).unwrap());
    let difference = f.difference(&g);
    // Observed over no instant, so closed, and written without the key.
    assert!(!difference.is_open());
    assert_eq!(difference.observation_time(), None);
    let document = serde_json::to_value(&difference).unwrap();
    assert_eq!(document.get("observation_time"), None);
    assert_eq!(round_trip(&difference), difference);
}

#[test]
fn a_derived_tail_to_the_end_of_time_is_saved_as_a_number() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)])
        .with_observation_time(ObservationTime::everything());
    let not_up = up.complement();
    assert_eq!(bounds(&not_up), [(i64::MIN, 0), (10, i64::MAX)]);

    assert_eq!(
        serde_json::to_value(&not_up).unwrap()["spans"],
        json!([[i64::MIN, 0], [10, i64::MAX]])
    );
    let loaded = round_trip(&not_up);
    assert_eq!(loaded, not_up);
    assert!(!loaded.is_open());
}

#[test]
fn an_interval_event_writes_its_end_as_a_number() {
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
}

#[test]
fn spans_that_are_not_normalized_are_normalized() {
    let timeline: TimeIntervalSequence = load(&json!({
        "format": 3,
        "label": "up",
        "observation_time": [0, 40],
        "spans": [[20, 30], [0, 5], [5, 9], [7, 12]]
    }))
    .unwrap();

    assert_eq!(bounds(&timeline), [(0, 12), (20, 30)]);
    assert_eq!(
        timeline.observation_time(),
        Some(ObservationTime::new(0, 40).unwrap())
    );
}

#[test]
fn a_point_at_the_last_instant_loads_without_an_observation_time_and_adds_nothing() {
    let points: TimePointSequence<i64> = load(&json!({
        "format": 3,
        "label": "readings",
        "events": [{"timestamp": i64::MAX, "value": 1}]
    }))
    .unwrap();

    assert_eq!(points.observation_time(), None);
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].timestamp(), i64::MAX);
}

#[test]
fn events_are_sorted_keeping_the_order_of_ties() {
    let points: TimePointSequence<i64> = load(&json!({
        "format": 3,
        "label": "readings",
        "events": [
            {"timestamp": 9, "value": 0},
            {"timestamp": 3, "value": 1},
            {"timestamp": 9, "value": 2},
            {"timestamp": 3, "value": 3}
        ]
    }))
    .unwrap();

    let order: Vec<(i64, i64)> = points
        .iter()
        .map(|event| (event.timestamp(), *event.value()))
        .collect();
    assert_eq!(order, [(3, 1), (3, 3), (9, 0), (9, 2)]);
    // An omitted observation time grows from the data, as in code.
    assert_eq!(
        points.observation_time(),
        Some(ObservationTime::new(3, 10).unwrap())
    );
    assert!(!points.is_observed(0));
}

#[test]
fn a_point_at_the_end_of_time_is_kept_outside_every_observation_time() {
    let points: TimePointSequence<i64> = load(&json!({
        "format": 3,
        "label": "readings",
        "observation_time": [0, 10],
        "events": [{"timestamp": i64::MAX, "value": 1}]
    }))
    .unwrap();

    assert_eq!(points.len(), 1);
}

#[test]
fn sequences_refuse_data_outside_their_observation_time() {
    let timeline = refusal::<TimeIntervalSequence>(&json!({
        "format": 3, "label": "up", "observation_time": [0, 10], "spans": [[5, 12]]
    }));
    let points = refusal::<TimePointSequence<i64>>(&json!({
        "format": 3, "label": "p", "observation_time": [0, 10],
        "events": [{"timestamp": 10, "value": 1}]
    }));

    assert!(timeline.contains("[5, 12)"), "{timeline}");
    assert!(
        points.contains("at 10") || points.contains("event at 10"),
        "{points}"
    );
}

#[test]
fn a_span_that_ends_before_it_starts_is_refused() {
    for pair in [json!([5, 5]), json!([9, 2])] {
        let message = refusal::<TimeIntervalSequence>(&json!({
            "format": 3, "label": "up", "spans": [pair]
        }));
        assert!(message.contains("strictly after"), "{message}");
    }
    assert!(load::<ObservationTime>(&json!([[4, 4]])).is_err());

    let event = refusal::<TimeIntervalEvent<String>>(&json!({"start": 3, "end": 1, "value": "x"}));
    assert!(event.contains("strictly after"), "{event}");
    let valid: TimeIntervalEvent<String> =
        load(&json!({"start": 1, "end": 3, "value": "x"})).unwrap();
    assert_eq!(round_trip(&valid), valid);
}

#[test]
fn every_document_refuses_another_format_version() {
    let documents = [
        (json!({"format": 4, "label": "up", "spans": []}), "interval"),
        (json!({"format": 0, "label": "p", "events": []}), "point"),
        (
            json!({"format": 7, "mode": "batch", "streams": []}),
            "system",
        ),
    ];

    for (document, kind) in documents {
        let message = match kind {
            "interval" => refusal::<TimeIntervalSequence>(&document),
            "point" => refusal::<TimePointSequence<i64>>(&document),
            _ => refusal::<StreamSystem>(&document),
        };
        assert!(
            message.contains("unsupported format version"),
            "{kind}: {message}"
        );
    }

    let missing = refusal::<StreamSystem>(&json!({"mode": "batch", "streams": []}));
    assert!(missing.contains("format"), "{missing}");
}

/// `sequence` as a stream of a system document, labelled `label`.
fn stream(label: &str, mut sequence: Json) -> Json {
    sequence["label"] = json!(label);
    sequence
}

fn points(dtype: &str, events: Json) -> Json {
    json!({"type": dtype, "label": "x", "events": events})
}

/// A system observed over `[0, 100)`, as every stream in it is: a stream that
/// does not say takes that observation time.
fn system_of(streams: Vec<Json>) -> Json {
    json!({"format": 3, "mode": "batch", "observation_time": [0, 100], "streams": streams})
}

#[test]
fn a_stream_of_an_unknown_value_type_is_refused_by_label_and_tag() {
    let message = refusal::<StreamSystem>(&system_of(vec![
        stream("good", points("integer", json!([]))),
        stream("odd", points("complex", json!([]))),
    ]));

    // Of several streams, only the refused one is named.
    assert!(
        message.contains("`odd`")
            && !message.contains("`good`")
            && message.contains("`complex`")
            && message.contains("`integer`")
            && message.contains("`intervals`"),
        "{message}"
    );

    // Named whichever of its label and its tag comes first in the text.
    for stream in [
        r#"{"label": "odd", "type": "complex", "events": []}"#,
        r#"{"type": "complex", "events": [], "label": "odd"}"#,
    ] {
        let text = format!(r#"{{"format": 3, "mode": "batch", "streams": [{stream}]}}"#);
        let message = serde_json::from_str::<StreamSystem>(&text)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("`odd`") && message.contains("`complex`"),
            "{message}"
        );
    }

    // A refused body, not only a refused tag, is named by label too.
    let text = r#"{"format": 3, "mode": "batch", "streams": [{"type": "integer",
        "events": [{"timestamp": 1, "value": "no"}], "label": "odd"}]}"#;
    let message = serde_json::from_str::<StreamSystem>(text)
        .unwrap_err()
        .to_string();
    assert!(message.contains("`odd`"), "{message}");
}

#[test]
fn floats_that_are_not_finite_are_written_as_text_and_load_bit_for_bit() {
    let values = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0, 1.5];
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "temperature",
            (1..)
                .zip(values)
                .map(|(at, value)| TimePointEvent::new(at, value))
                .collect(),
        ))
        .expect("every stream is accepted");

    let saved = serde_json::to_value(&system).expect("the system serialises");
    let written: Vec<Json> = saved["streams"][0]["events"]
        .as_array()
        .expect("events are a list")
        .iter()
        .map(|event| event["value"].clone())
        .collect();
    assert_eq!(
        written,
        [
            json!("NaN"),
            json!("Infinity"),
            json!("-Infinity"),
            json!(-0.0),
            json!(1.5)
        ]
    );
    assert!(
        written[3].as_f64().is_some_and(f64::is_sign_negative),
        "{saved}"
    );

    let text = serde_json::to_string(&system).expect("the system serialises");
    assert!(
        text.contains(r#""value":"NaN""#) && text.contains(r#""value":-0.0"#),
        "{text}"
    );
    let loaded: StreamSystem = serde_json::from_str(&text).expect("the document loads");
    let bits = |system: &StreamSystem| -> Vec<(i64, u64)> {
        system
            .points::<f64>("temperature")
            .expect("a float stream")
            .iter()
            .map(|event| (event.timestamp(), event.value().to_bits()))
            .collect()
    };
    assert_eq!(bits(&loaded), bits(&system));

    // Any other NaN, its sign or payload set, is written as the canonical one.
    let mut others = StreamSystem::batch();
    others
        .insert_stream(TimePointSequence::from_events(
            "temperature",
            vec![
                TimePointEvent::new(1, -f64::NAN),
                TimePointEvent::new(2, f64::from_bits(0x7ff8_0000_0000_0001)),
            ],
        ))
        .expect("every stream is accepted");
    let saved = serde_json::to_value(&others).expect("the system serialises");
    assert_eq!(
        saved["streams"][0]["events"],
        json!([{"timestamp": 1, "value": "NaN"}, {"timestamp": 2, "value": "NaN"}])
    );
    let loaded: StreamSystem = load(&saved).expect("the document loads");
    assert_eq!(
        bits(&loaded),
        [(1, f64::NAN.to_bits()), (2, f64::NAN.to_bits())]
    );

    // A number written without a fraction still reads as a float.
    let integral = system_of(vec![stream(
        "temperature",
        points("float", json!([{"timestamp": 1, "value": 3}])),
    )]);
    let loaded: StreamSystem = load(&integral).expect("the document loads");
    assert_eq!(
        loaded
            .points::<f64>("temperature")
            .map(|points| points.as_slice().to_vec()),
        Some(vec![TimePointEvent::new(1, 3.0)])
    );
}

/// A finite float drawn three ways: any finite bit pattern, a value in [0, 1),
/// or a value in [1e-12, 1e-9), the last two negated half the time.
/// These are values a parser that is not correctly rounded can load one unit
/// in the last place off: in the any-bit-pattern family mostly through large
/// exponents, whatever the digit count.
fn finite_float(random: &mut Random) -> f64 {
    // A uniform fraction in [0, 1) from the top 53 bits.
    let fraction = |random: &mut Random| (random.next_u64() >> 11) as f64 / (1_u64 << 53) as f64;
    let signed = |random: &mut Random, value: f64| {
        if random.chance(1, 2) {
            -value
        } else {
            value
        }
    };
    match random.below(3) {
        0 => loop {
            let value = f64::from_bits(random.next_u64());
            if value.is_finite() {
                break value;
            }
        },
        1 => {
            let value = fraction(random);
            signed(random, value)
        }
        _ => {
            let value = 1e-12 + fraction(random) * (1e-9 - 1e-12);
            signed(random, value)
        }
    }
}

#[test]
fn random_finite_floats_save_and_load_bit_for_bit() {
    for_each_seed(property_cases(), |random, _| {
        let values: Vec<f64> = (0..64).map(|_| finite_float(random)).collect();
        let mut system = StreamSystem::batch();
        system
            .insert_stream(TimePointSequence::from_events(
                "reading",
                (1..)
                    .zip(&values)
                    .map(|(at, value)| TimePointEvent::new(at, *value))
                    .collect(),
            ))
            .expect("every stream is accepted");

        let loaded = round_trip(&system);

        let loaded: Vec<u64> = loaded
            .points::<f64>("reading")
            .expect("a float stream")
            .iter()
            .map(|event| event.value().to_bits())
            .collect();
        let saved: Vec<u64> = values.iter().map(|value| value.to_bits()).collect();
        assert_eq!(loaded, saved, "values {values:?}");
    });
}

/// Values `serde_json` loads one unit in the last place off without its
/// `float_roundtrip` feature: pinned so that dropping it fails on every run,
/// not only for some seeds.
#[test]
fn floats_a_parser_that_is_not_correctly_rounded_loads_off_save_and_load_bit_for_bit() {
    let values = [3e-300, 2.908215050505e-36, 0.9856906946328695];
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "reading",
            (1..)
                .zip(&values)
                .map(|(at, value)| TimePointEvent::new(at, *value))
                .collect(),
        ))
        .expect("every stream is accepted");

    let loaded = round_trip(&system);

    let loaded: Vec<u64> = loaded
        .points::<f64>("reading")
        .expect("a float stream")
        .iter()
        .map(|event| event.value().to_bits())
        .collect();
    let saved: Vec<u64> = values.iter().map(|value| value.to_bits()).collect();
    assert_eq!(loaded, saved, "values {values:?}");
}

#[test]
fn a_standalone_float_sequence_writes_floats_that_are_not_finite_as_a_system_does() {
    let points = TimePointSequence::from_events(
        "temperature",
        vec![
            TimePointEvent::new(1, f64::NAN),
            TimePointEvent::new(2, f64::INFINITY),
            TimePointEvent::new(3, f64::NEG_INFINITY),
            TimePointEvent::new(4, -0.0),
            TimePointEvent::new(5, 1.5),
            TimePointEvent::new(6, -f64::NAN),
            TimePointEvent::new(7, f64::from_bits(0x7ff8_0000_0000_0001)),
        ],
    )
    .with_observation_time(ObservationTime::new(0, 10).unwrap());

    let text = serde_json::to_string(&points).expect("the sequence serialises");
    assert_eq!(
        text,
        r#"{"format":3,"label":"temperature","observation_time":[0,10],"events":[{"timestamp":1,"value":"NaN"},{"timestamp":2,"value":"Infinity"},{"timestamp":3,"value":"-Infinity"},{"timestamp":4,"value":-0.0},{"timestamp":5,"value":1.5},{"timestamp":6,"value":"NaN"},{"timestamp":7,"value":"NaN"}]}"#
    );

    let loaded: TimePointSequence<f64> = serde_json::from_str(&text).expect("the document loads");
    let bits: Vec<(i64, u64)> = loaded
        .iter()
        .map(|event| (event.timestamp(), event.value().to_bits()))
        .collect();
    assert_eq!(
        bits,
        [
            (1, f64::NAN.to_bits()),
            (2, f64::INFINITY.to_bits()),
            (3, f64::NEG_INFINITY.to_bits()),
            (4, (-0.0_f64).to_bits()),
            (5, 1.5_f64.to_bits()),
            (6, f64::NAN.to_bits()),
            (7, f64::NAN.to_bits()),
        ]
    );
    assert_eq!(loaded.label(), points.label());
    assert_eq!(loaded.observation_time(), points.observation_time());
}

#[test]
fn random_finite_floats_of_a_standalone_sequence_save_and_load_bit_for_bit() {
    for_each_seed(property_cases(), |random, _| {
        let values: Vec<f64> = (0..64).map(|_| finite_float(random)).collect();
        let points = TimePointSequence::from_events(
            "reading",
            (1..)
                .zip(&values)
                .map(|(at, value)| TimePointEvent::new(at, *value))
                .collect(),
        );

        let loaded: Vec<u64> = round_trip(&points)
            .iter()
            .map(|event| event.value().to_bits())
            .collect();
        let saved: Vec<u64> = values.iter().map(|value| value.to_bits()).collect();
        assert_eq!(loaded, saved, "values {values:?}");
    });
}

#[test]
fn a_standalone_sequence_reads_the_text_of_a_float_only_for_f64_values() {
    let document = |value: Json| {
        json!({
            "format": 3,
            "label": "reading",
            "events": [{"timestamp": 1, "value": value}]
        })
    };

    // A float written as a number without a fraction still reads as a float.
    let loaded: TimePointSequence<f64> = load(&document(json!(3))).expect("the document loads");
    assert_eq!(loaded.as_slice(), [TimePointEvent::new(1, 3.0)]);

    for value in ["nan", "inf", "Inf", "+Infinity", ""] {
        let message = refusal::<TimePointSequence<f64>>(&document(json!(value)));
        assert!(
            message.contains(&format!("unknown float `{value}`")),
            "{value}: {message}"
        );
    }
    refusal::<TimePointSequence<f64>>(&document(json!(null)));

    // Other types are written and read as `serde` writes and reads them.
    refusal::<TimePointSequence<i64>>(&document(json!("NaN")));
    let text: TimePointSequence<String> =
        load(&document(json!("NaN"))).expect("the document loads");
    assert_eq!(text.as_slice(), [TimePointEvent::new(1, "NaN".to_owned())]);

    let optional = TimePointSequence::from_events(
        "reading",
        vec![
            TimePointEvent::new(1, Some(f64::NAN)),
            TimePointEvent::new(2, None),
            TimePointEvent::new(3, Some(2.5)),
        ],
    );
    let saved = serde_json::to_value(&optional).expect("the sequence serialises");
    assert_eq!(
        saved["events"],
        json!([
            {"timestamp": 1, "value": null},
            {"timestamp": 2, "value": null},
            {"timestamp": 3, "value": 2.5}
        ])
    );
}

#[test]
fn a_float_written_as_unknown_text_or_null_is_refused() {
    for value in ["nan", "inf", "Inf", "+Infinity", ""] {
        let message = refusal::<StreamSystem>(&system_of(vec![stream(
            "temperature",
            points("float", json!([{"timestamp": 1, "value": value}])),
        )]));
        assert!(
            message.contains(&format!("unknown float `{value}`"))
                && message.contains("`temperature`"),
            "{value}: {message}"
        );
    }

    let message = refusal::<StreamSystem>(&system_of(vec![stream(
        "temperature",
        points("float", json!([{"timestamp": 1, "value": null}])),
    )]));
    assert!(message.contains("`temperature`"), "{message}");

    // Only a float reads the text of a float that is not finite.
    let message = refusal::<StreamSystem>(&system_of(vec![stream(
        "count",
        points("integer", json!([{"timestamp": 1, "value": "NaN"}])),
    )]));
    assert!(message.contains("`count`"), "{message}");
}

#[test]
fn a_stream_without_a_text_tag_is_refused() {
    let untagged = |tag: Option<Json>| {
        let mut sequence = points("integer", json!([]));
        match tag {
            Some(tag) => sequence["type"] = tag,
            None => {
                sequence.as_object_mut().unwrap().remove("type");
            }
        }
        system_of(vec![stream("p", sequence)])
    };
    let message = refusal::<StreamSystem>(&untagged(None));
    assert!(
        message.contains("`p`") && message.contains("missing field `type`"),
        "{message}"
    );
    // A variant index, which `serde` reads as a tag, is refused as any other
    // tag that is not text, naming the field.
    for tag in not_text_tags() {
        let message = refusal::<StreamSystem>(&untagged(Some(tag.clone())));
        assert!(
            message.contains("`p`") && message.contains("`type`") && message.contains("text"),
            "{tag}: {message}"
        );
        // The stream is named wherever its label comes in it.
        let text = format!(
            r#"{{"format": 3, "mode": "batch", "streams": [{{"type": {tag}, "events": [], "label": "p"}}]}}"#
        );
        let message = serde_json::from_str::<StreamSystem>(&text)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("`p`") && message.contains("`type`") && message.contains("text"),
            "{tag}: {message}"
        );
    }
}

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

#[test]
fn tags_and_keys_given_as_utf_8_bytes_load_as_text() {
    let document = system_of(vec![
        stream(
            "p",
            points("integer", json!([{"timestamp": 1, "value": 4}])),
        ),
        stream(
            "t",
            points("text", json!([{"timestamp": 2, "value": "open"}])),
        ),
    ]);
    let from_bytes: StreamSystem = load_from_bytes(&document).unwrap();
    assert_eq!(from_bytes, load::<StreamSystem>(&document).unwrap());
    assert_eq!(from_bytes.get("p").unwrap().dtype(), Some(DType::Integer));
    // A key that is not UTF-8 is not the tag: the body reads it as any key it
    // does not know.
    let mut sequence = points("integer", json!([{"timestamp": 1, "value": 4}]));
    sequence[NOT_UTF_8] = json!(1);
    let document = system_of(vec![stream("p", sequence)]);
    assert_eq!(
        load_from_bytes::<StreamSystem>(&document).unwrap(),
        load::<StreamSystem>(&document).unwrap()
    );
}

#[test]
fn a_tag_given_as_bytes_that_are_not_utf_8_is_refused_as_not_text() {
    let document = system_of(vec![stream("p", points(NOT_UTF_8, json!([])))]);
    let message = load_from_bytes::<StreamSystem>(&document).unwrap_err();
    assert!(
        message.contains("`p`") && message.contains("`type`") && message.contains("text"),
        "{message}"
    );
}

#[test]
fn a_text_tag_that_looks_like_an_index_is_refused_by_name() {
    // Refused as an unknown name, as any other text, not as a tag that is not
    // text: the error names the tag and the dtypes it expects.
    let named = |message: &str, stream: &str| {
        message.contains(&format!("`{stream}`"))
            && message.contains("unknown variant `0`")
            && message.contains("`integer`")
            && !message.contains("to be text")
    };
    let message = refusal::<StreamSystem>(&system_of(vec![stream("p", points("0", json!([])))]));
    assert!(named(&message, "p"), "{message}");
}

#[test]
fn a_text_tag_next_to_other_fields_in_any_order_loads() {
    let text = r#"{"format": 3, "mode": "batch", "observation_time": [1, 2], "streams": [
        {"events": [{"timestamp": 1, "value": 4}], "label": "p", "type": "integer",
         "observation_time": [1, 2]}]}"#;
    let system = serde_json::from_str::<StreamSystem>(text).unwrap();
    assert_eq!(system.get("p").unwrap().dtype(), Some(DType::Integer));
}

#[test]
fn a_stream_tagged_with_a_rust_type_name_is_refused() {
    for tag in ["f64", "i64", "String"] {
        let message =
            refusal::<StreamSystem>(&system_of(vec![stream("old", points(tag, json!([])))]));
        assert!(
            message.contains("`old`") && message.contains(&format!("`{tag}`")),
            "{message}"
        );
    }
}

#[test]
fn a_point_stream_of_every_dtype_loads_from_its_tag() {
    let documents = [
        (DType::Bool, json!([{"timestamp": 1, "value": true}])),
        (DType::Integer, json!([{"timestamp": 1, "value": 4}])),
        (DType::Float, json!([{"timestamp": 1, "value": 0.5}])),
        (DType::Text, json!([{"timestamp": 1, "value": "on"}])),
    ];

    for (dtype, events) in documents {
        let tag = serde_json::to_value(dtype).unwrap();
        let document = system_of(vec![stream("p", points(tag.as_str().unwrap(), events))]);
        let system = load::<StreamSystem>(&document).unwrap();
        assert_eq!(system.get("p").unwrap().dtype(), Some(dtype));
        let saved = serde_json::to_value(&system).unwrap();
        assert_eq!(saved["streams"][0]["type"], tag);
    }
}

#[test]
fn a_processors_field_of_a_system_document_is_ignored() {
    let mut document = system_of(vec![stream("p", points("integer", json!([])))]);
    let without = load::<StreamSystem>(&document).unwrap();

    document["processors"] = json!([
        {"id": "a", "output": "a", "formula": {"state": {"state": "p"}}},
        "not even a processor"
    ]);
    let with = load::<StreamSystem>(&document).unwrap();

    assert_eq!(with, without);
    assert!(serde_json::to_value(&with)
        .unwrap()
        .get("processors")
        .is_none());
}

#[test]
fn a_stream_of_record_values_is_refused_by_label() {
    let records = points("value", json!([{"timestamp": 1, "value": {"n": 1}}]));
    let mut with_path = records.clone();
    with_path["path"] = json!("n");

    // Record values were removed, with or without a path into them.
    for sequence in [records, with_path] {
        let message = refusal::<StreamSystem>(&system_of(vec![stream("records", sequence)]));
        assert!(
            message.contains("`records`") && message.contains("unknown variant `value`"),
            "{message}"
        );
    }
}

#[test]
fn a_stream_with_data_outside_its_observation_time_is_refused_by_label() {
    let mut outside = stream(
        "p",
        points("integer", json!([{"timestamp": 50, "value": 1}])),
    );
    outside["observation_time"] = json!([0, 10]);

    let message = refusal::<StreamSystem>(&system_of(vec![outside]));
    assert!(
        message.contains("`p`") && message.contains("outside"),
        "{message}"
    );
}

#[test]
fn a_label_that_appears_twice_is_refused_naming_it() {
    let message = refusal::<StreamSystem>(&system_of(vec![
        stream("p", points("integer", json!([]))),
        stream("p", points("bool", json!([]))),
    ]));

    assert!(
        message.contains("`p`") && message.contains("twice"),
        "{message}"
    );
}

#[test]
fn a_system_round_trips_with_its_mode() {
    let mut live = StreamSystem::live();
    live.insert_stream(TimeIntervalSequence::from_spans("up", vec![span(0, 10)]))
        .unwrap();
    let saved = serde_json::to_value(&live).unwrap();
    assert_eq!(saved["mode"], "live");

    let loaded = round_trip(&live);
    assert_eq!(loaded.mode(), DatasetMode::Live);
    assert_eq!(loaded, live);

    let batch: StreamSystem = round_trip(&StreamSystem::batch());
    assert_eq!(batch.mode(), DatasetMode::Batch);
    assert_eq!(serde_json::to_value(&batch).unwrap()["mode"], "batch");
}

#[test]
fn a_stream_named_under_key_is_refused() {
    let system = json!({"format": 3, "mode": "batch",
        "streams": [{"key": "p", "type": "integer", "events": []}]});
    let message = refusal::<StreamSystem>(&system);
    assert!(message.contains("missing field `label`"), "{message}");
}

#[test]
fn a_system_document_of_an_unknown_mode_or_none_is_refused() {
    let unknown = json!({"format": 3, "mode": "streaming", "streams": []});
    let message = refusal::<StreamSystem>(&unknown);
    assert!(message.contains("streaming"), "{message}");

    let without = json!({"format": 3, "streams": []});
    assert!(refusal::<StreamSystem>(&without).contains("mode"));
}

// --------------------------------------------------------------- systems

/// A system with a stream of every shape and value type.
fn full_system(random: &mut Random) -> StreamSystem {
    let mut system = StreamSystem::batch();
    let at = |random: &mut Random| random.between(DOMAIN_START, DOMAIN_END);

    let count = (0..random.below(6)).map(|_| TimePointEvent::new(at(random), random.between(0, 4)));
    system
        .insert_stream(
            TimePointSequence::from_events("count", count.collect())
                .with_observed_over(observation_time(random)),
        )
        .unwrap();
    let temperature = (0..random.below(5))
        .map(|_| TimePointEvent::new(at(random), random.between(-20, 20) as f64 / 4.0));
    system
        .insert_stream(TimePointSequence::from_events(
            "temperature",
            temperature.collect(),
        ))
        .unwrap();
    let flags = (0..random.below(5)).map(|_| TimePointEvent::new(at(random), random.chance(1, 2)));
    system
        .insert_stream(TimePointSequence::from_events("flag", flags.collect()))
        .unwrap();
    let lines = (0..random.below(4))
        .map(|_| TimePointEvent::new(at(random), format!("line {}", random.below(9))));
    system
        .insert_stream(TimePointSequence::from_events("log", lines.collect()))
        .unwrap();
    system
        .insert_stream(
            TimeIntervalSequence::from_spans("up", spans(random, 5))
                .with_observed_over(observation_time(random)),
        )
        .unwrap();
    system
        .insert_stream(
            TimeIntervalSequence::from_spans("raw", spans(random, 5))
                .transform(-1, 2)
                .unwrap(),
        )
        .unwrap();
    if random.chance(1, 2) {
        system.set_mode(DatasetMode::Live);
    }

    system
}

#[test]
fn random_systems_round_trip_losslessly() {
    for_each_seed(property_cases(), |random, _| {
        let system = full_system(random);

        let text = serde_json::to_string(&system).unwrap();
        let loaded: StreamSystem = serde_json::from_str(&text).unwrap();

        assert_eq!(loaded, system);
        assert_eq!(loaded.mode(), system.mode());
        for id in system.labels() {
            assert_eq!(loaded.get(id), system.get(id), "{id}");
        }
        assert_eq!(
            serde_json::to_string(&loaded).unwrap(),
            text,
            "writing is stable"
        );

        // Every stream is stored, in label order, each a sequence document.
        let saved: Json = serde_json::from_str(&text).unwrap();
        let stored: Vec<&str> = saved["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stream| stream["label"].as_str().unwrap())
            .collect();
        let streams: Vec<&str> = system.labels().collect();
        assert_eq!(stored, streams);
    });
}

#[test]
fn a_system_document_is_its_mode_observation_time_and_streams_and_round_trips() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "count",
            vec![TimePointEvent::new(3, 7_i64)],
        ))
        .unwrap();
    system
        .insert_stream(TimeIntervalSequence::from_spans("up", vec![span(0, 5)]))
        .unwrap();

    let document = json!({
        "format": 3,
        "mode": "batch",
        "observation_time": [0, 5],
        "streams": [
            {"type": "integer", "label": "count", "events": [{"timestamp": 3, "value": 7}]},
            {"type": "intervals", "label": "up", "spans": [[0, 5]]}
        ]
    });
    assert_eq!(serde_json::to_value(&system).unwrap(), document);
    assert_eq!(load::<StreamSystem>(&document), Ok(system.clone()));
    assert_eq!(round_trip(&system), system);

    // A document that repeats the system's observation time on every stream
    // loads the same system.
    let mut repeated = document.clone();
    for stream in repeated["streams"].as_array_mut().unwrap() {
        stream["observation_time"] = json!([0, 5]);
    }
    assert_eq!(load::<StreamSystem>(&repeated), Ok(system.clone()));

    // An empty system, in either mode, round trips too.
    for empty in [StreamSystem::batch(), StreamSystem::live()] {
        assert_eq!(round_trip(&empty), empty);
    }
}

#[test]
fn a_system_round_trips_with_and_without_an_observation_time() {
    // Observed over no instant: the key is left out, and the streams hold
    // none either.
    let mut unobserved = StreamSystem::batch();
    unobserved
        .insert_stream(TimeIntervalSequence::new("up"))
        .unwrap();
    let saved = serde_json::to_value(&unobserved).unwrap();
    assert!(saved.get("observation_time").is_none(), "{saved}");
    assert_eq!(round_trip(&unobserved), unobserved);

    // Observed, with an open span stored up to the shared end.
    let mut observed = unobserved.clone();
    observed
        .record_stream_event(
            "up",
            Event::Interval {
                start: 2,
                end: None,
            },
        )
        .unwrap();
    observed
        .set_observation_time(ObservationTime::new(-10, 40).unwrap())
        .unwrap();
    let saved = serde_json::to_value(&observed).unwrap();
    assert_eq!(saved["observation_time"], json!([-10, 40]));
    assert!(
        saved["streams"][0].get("observation_time").is_none(),
        "{saved}"
    );
    let loaded = round_trip(&observed);
    assert_eq!(loaded, observed);
    assert_eq!(loaded.observation_time(), observed.observation_time());

    // An observed system without streams keeps its observation time.
    let mut empty = StreamSystem::live();
    empty
        .set_observation_time(ObservationTime::new(0, 1).unwrap())
        .unwrap();
    assert_eq!(round_trip(&empty), empty);
}

#[test]
fn a_stream_observed_otherwise_than_its_system_is_refused_naming_both() {
    let up = |observed: Json| json!({"type": "intervals", "label": "up", "observation_time": observed, "spans": [[0, 5]]});
    let document = |system: Option<Json>, stream: Json| {
        let mut document = json!({"format": 3, "mode": "batch", "streams": [stream]});
        if let Some(system) = system {
            document["observation_time"] = system;
        }
        document
    };

    let message = refusal::<StreamSystem>(&document(Some(json!([0, 10])), up(json!([0, 5]))));
    assert!(
        message.contains("`up`") && message.contains("[0, 5)") && message.contains("[0, 10)"),
        "{message}"
    );

    // A system observed over no instant holds no observed stream.
    let message = refusal::<StreamSystem>(&document(None, up(json!([0, 5]))));
    assert!(
        message.contains("`up`") && message.contains("[0, 5)") && message.contains("no instant"),
        "{message}"
    );

    // A stream that gives the system's observation time loads.
    let loaded = load::<StreamSystem>(&document(Some(json!([0, 10])), up(json!([0, 10])))).unwrap();
    assert_eq!(
        loaded.get("up").unwrap().observation_time(),
        ObservationTime::new(0, 10).ok()
    );
}

#[test]
fn a_stream_without_an_observation_time_takes_the_systems() {
    let mut up = json!({"type": "intervals", "label": "up", "spans": [[2, 5]]});
    let count =
        json!({"type": "integer", "label": "count", "events": [{"timestamp": 3, "value": 7}]});
    let document = |system: Json, streams: Vec<Json>| json!({"format": 3, "mode": "batch", "observation_time": system, "streams": streams});

    // Wider than the data, which would grow `[2, 5)` and `[3, 4)`.
    let loaded =
        load::<StreamSystem>(&document(json!([0, 10]), vec![count.clone(), up.clone()])).unwrap();
    let observed = ObservationTime::new(0, 10).ok();
    assert_eq!(loaded.observation_time(), observed);
    assert_eq!(loaded.get("up").unwrap().observation_time(), observed);
    assert_eq!(loaded.get("count").unwrap().observation_time(), observed);
    assert_eq!(round_trip(&loaded), loaded);

    // A stream without the key next to one that gives it.
    let mut given = count.clone();
    given["observation_time"] = json!([0, 10]);
    assert_eq!(
        load::<StreamSystem>(&document(json!([0, 10]), vec![given, up.clone()])),
        Ok(loaded)
    );

    // A `null` observation time reads as a missing key.
    up["observation_time"] = json!(null);
    assert!(load::<StreamSystem>(&document(json!([0, 10]), vec![up.clone()])).is_ok());

    // Data outside the system's observation time is refused, naming the stream.
    let message = refusal::<StreamSystem>(&document(json!([0, 4]), vec![up.clone()]));
    assert!(
        message.contains("`up`") && message.contains("outside the observation time"),
        "{message}"
    );

    // A system observed over no instant gives a stream none: one with data is
    // refused, an empty one loads.
    up.as_object_mut().unwrap().remove("observation_time");
    let unobserved = json!({"format": 3, "mode": "batch", "streams": [up]});
    let message = refusal::<StreamSystem>(&unobserved);
    assert!(message.contains("`up`"), "{message}");
    let empty = json!({"format": 3, "mode": "batch", "streams": [
        {"type": "intervals", "label": "up", "spans": []}
    ]});
    let loaded = load::<StreamSystem>(&empty).unwrap();
    assert_eq!(loaded.get("up").unwrap().observation_time(), None);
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
fn the_guide_example_is_the_doctest_of_the_serialisation_module() {
    let guide = include_str!("../guide/saving-and-loading.md")
        .lines()
        .map(str::to_owned);
    let module = include_str!("../src/serialisation/mod.rs")
        .lines()
        .map(|line| line.strip_prefix("//!").unwrap_or(line))
        .map(|line| line.strip_prefix(' ').unwrap_or(line).to_owned());

    let documented = first_block(guide, "# Saving and loading", "```rust,ignore");
    let tested = first_block(
        module,
        "Saving and loading: the `serde` form of sequences and systems,",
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
    for category in [Category::Logic, Category::Time] {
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
