//! Saving and loading, behind the `serde` feature: lossless round trips of
//! sequences, systems and processors, and the refusals of a document that would
//! break an invariant.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/time_order.rs"]
mod time_order;
#[cfg(feature = "json-schema")]
#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::serialisation::FORMAT_VERSION;
use chronoloom::stream_system::{DatasetMode, StreamSystem, Update};
use chronoloom::{
    Condition, Events, Extent, Formula, Input, IntervalError, Kind, Pattern, Processor, Sequence,
    TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence,
};

use common::{
    bounds, extent, for_each_seed, property_cases, span, spans, Random, DOMAIN_END, DOMAIN_START,
};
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
        let mut timeline =
            TimeIntervalSequence::from_spans("up", spans(random, 6)).with_observed(extent(random));
        match random.below(3) {
            0 => timeline = timeline.transform(-2, 3).unwrap(),
            1 => timeline = timeline.complement(),
            _ => {}
        }

        let loaded = round_trip(&timeline);

        assert_eq!(loaded, timeline);
        assert_eq!(bounds(&loaded), bounds(&timeline));
        assert_eq!(loaded.observed(), timeline.observed());
        assert_eq!(loaded.transformation(), timeline.transformation());
        assert_eq!(loaded.attribute(), timeline.attribute());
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
        let points =
            TimePointSequence::from_events("readings", events).with_observed(extent(random));

        assert_eq!(round_trip(&points), points);
    });
}

#[test]
fn a_timeline_document_has_a_stable_shape() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10), span(20, 30)])
        .with_observed(Extent::from_spans(vec![span(0, 40)]));

    assert_eq!(
        serde_json::to_value(&up).unwrap(),
        json!({
            "format": 2,
            "attribute": {"name": "up"},
            "transformation": [0, 0],
            "observed": [[0, 40]],
            "spans": [[0, 10], [20, 30]]
        })
    );
    assert_eq!(FORMAT_VERSION, 2);
}

#[test]
fn an_open_span_is_written_with_a_null_end_and_round_trips() {
    let mut up = TimeIntervalSequence::new("up");
    up.insert(span(0, 10)).unwrap();
    up.start_at(20).unwrap();

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[0, 10], [20, null]]));
    // The start cut the default extent at its instant. The extent is not a
    // timeline: its unbounded side stays a number.
    assert_eq!(document["observed"], json!([[i64::MIN, 21]]));

    let loaded = round_trip(&up);
    assert_eq!(loaded, up);
    assert_eq!(loaded.open_start(), Some(20));
}

#[test]
fn an_open_span_over_a_narrower_extent_is_written_from_its_start_and_round_trips() {
    let mut up = TimeIntervalSequence::new("up")
        .with_observed(Extent::from_spans(vec![span(0, 30), span(40, 60)]));
    up.insert(span(0, 5)).unwrap();
    up.start_at(10).unwrap();
    // The run after the one holding the start is unknown.
    assert_eq!(bounds(&up), [(0, 5), (10, 30)]);

    let document = serde_json::to_value(&up).unwrap();
    assert_eq!(document["spans"], json!([[0, 5], [10, null]]));
    assert_eq!(round_trip(&up), up);

    // Cut before its start, the open span is saved with nothing stored of it.
    let cut = up.slice(..8);
    assert_eq!(
        serde_json::to_value(&cut).unwrap()["spans"],
        json!([[0, 5], [10, null]])
    );
    assert_eq!(round_trip(&cut), cut);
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
    let mut opened = TimeIntervalSequence::new("up");
    opened.start_at(10).unwrap();
    // Derived: `insert` refuses a span reaching across the open instant.
    let up = opened.union(
        &TimeIntervalSequence::from_spans("up", vec![span(5, 20)])
            .with_observed(Extent::from_spans(vec![span(i64::MIN, 20)])),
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
    let mut opened =
        TimeIntervalSequence::new("up").with_observed(Extent::from_spans(vec![span(0, 100)]));
    opened.start_at(10).unwrap();
    // Derived: `insert` refuses a span reaching across the open instant.
    let up = opened.union(
        &TimeIntervalSequence::from_spans("up", vec![span(5, 20)])
            .with_observed(Extent::from_spans(vec![span(0, 100)])),
    );

    // Sliced from the open instant: nothing closed before it.
    let sliced = up.slice(10..);
    assert_eq!(
        serde_json::to_value(&sliced).unwrap()["spans"],
        json!([[10, 20], [10, null]])
    );
    // Narrowed to an extent with a gap ending at the open instant.
    let mut narrowed = up.clone();
    narrowed.observe(&Extent::from_spans(vec![span(0, 8), span(10, 100)]));
    assert_eq!(
        serde_json::to_value(&narrowed).unwrap()["spans"],
        json!([[5, 8], [10, 20], [10, null]])
    );

    for (cut, closed) in [(sliced, vec![(10, 20)]), (narrowed, vec![(5, 8), (10, 20)])] {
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
        let mut up = TimeIntervalSequence::new("up").with_observed(extent(random));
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
        // instant, or narrowed to a random extent.
        let cut = match random.below(3) {
            0 => up.slice(since..since + random.between(1, DOMAIN_END)),
            1 => {
                let start = random.between(DOMAIN_START - 4, DOMAIN_END);
                up.slice(start..start + random.between(1, DOMAIN_END))
            }
            _ => {
                let mut narrowed = up.clone();
                narrowed.observe(&extent(random));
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
        "format": 2, "attribute": {"name": "up"}, "spans": [[0, 5], [8, null]]
    }))
    .unwrap();
    assert_eq!(open.open_start(), Some(8));
    // Over the default extent, known at its start only, as after a start.
    assert_eq!(bounds(&open), [(0, 5), (8, 9)]);
    assert!(!open.is_observed(9));

    let closed: TimeIntervalSequence = load(&json!({
        "format": 2, "attribute": {"name": "up"}, "spans": [[0, 5], [8, i64::MAX]]
    }))
    .unwrap();
    assert!(!closed.is_open());
    assert_eq!(bounds(&closed), [(0, 5), (8, i64::MAX)]);

    let message = refusal::<TimeIntervalSequence>(&json!({
        "format": 2, "attribute": {"name": "up"}, "spans": [[i64::MAX, null]]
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
            "format": 2, "attribute": {"name": "up"}, "spans": spans,
            "observed": [[-100, 100]]
        }))
        .unwrap();
        assert_eq!(bounds(&timeline), [(0, 100)]);
        assert_eq!(timeline.open_start(), Some(0));
    }
}

#[test]
fn an_open_span_loads_unknown_after_the_run_holding_its_start() {
    let timeline: TimeIntervalSequence = load(&json!({
        "format": 2, "attribute": {"name": "up"}, "spans": [[10, null], [35, 40]],
        "observed": [[0, 20], [30, 60]]
    }))
    .unwrap();

    // The later run is unknown, as after a start: the span may have ended in
    // the gap.
    assert_eq!(bounds(&timeline), [(10, 20)]);
    assert_eq!(timeline.open_start(), Some(10));
    assert_eq!(timeline.observed(), &Extent::from_spans(vec![span(0, 20)]));
    assert!(!timeline.is_observed(40));
    assert_eq!(round_trip(&timeline), timeline);
}

#[test]
fn a_derived_open_span_storing_nothing_round_trips() {
    let mut f =
        TimeIntervalSequence::new("f").with_observed(Extent::from_spans(vec![span(0, 100)]));
    f.start_at(20).unwrap();
    let g = TimeIntervalSequence::new("g")
        .with_observed(Extent::from_spans(vec![span(0, 10), span(200, i64::MAX)]));
    let difference = f.difference(&g);
    assert_eq!(difference.open_start(), Some(200));

    let loaded = round_trip(&difference);
    assert_eq!(loaded, difference);
    assert_eq!(loaded.open_start(), Some(200));
}

#[test]
fn a_derived_tail_to_the_end_of_time_is_saved_as_a_number() {
    let up = TimeIntervalSequence::from_spans("up", vec![span(0, 10)]);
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
fn spans_and_extents_that_are_not_normalized_are_normalized() {
    let timeline: TimeIntervalSequence = load(&json!({
        "format": 2,
        "attribute": {"name": "up"},
        "observed": [[20, 40], [0, 25]],
        "spans": [[20, 30], [0, 5], [5, 9], [7, 12]]
    }))
    .unwrap();

    assert_eq!(bounds(&timeline), [(0, 12), (20, 30)]);
    assert_eq!(timeline.observed().as_slice().len(), 1);
    assert_eq!(timeline.observed().as_slice()[0].bounds(), (0, 40));
}

#[test]
fn events_are_sorted_keeping_the_order_of_ties() {
    let points: TimePointSequence<i64> = load(&json!({
        "format": 2,
        "attribute": {"name": "readings"},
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
    assert!(
        points.observed().contains(0),
        "an omitted extent is everything"
    );
}

#[test]
fn a_point_at_the_end_of_time_is_kept_outside_every_extent() {
    let points: TimePointSequence<i64> = load(&json!({
        "format": 2,
        "attribute": {"name": "readings"},
        "observed": [[0, 10]],
        "events": [{"timestamp": i64::MAX, "value": 1}]
    }))
    .unwrap();

    assert_eq!(points.len(), 1);
}

#[test]
fn sequences_refuse_data_outside_their_extent() {
    let timeline = refusal::<TimeIntervalSequence>(&json!({
        "format": 2, "attribute": {"name": "up"}, "observed": [[0, 10]], "spans": [[5, 12]]
    }));
    let points = refusal::<TimePointSequence<i64>>(&json!({
        "format": 2, "attribute": {"name": "p"}, "observed": [[0, 10]],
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
            "format": 2, "attribute": {"name": "up"}, "spans": [pair]
        }));
        assert!(message.contains("strictly after"), "{message}");
    }
    assert!(load::<Extent>(&json!([[4, 4]])).is_err());

    let event = refusal::<TimeIntervalEvent<String>>(&json!({"start": 3, "end": 1, "value": "x"}));
    assert!(event.contains("strictly after"), "{event}");
    let valid: TimeIntervalEvent<String> =
        load(&json!({"start": 1, "end": 3, "value": "x"})).unwrap();
    assert_eq!(round_trip(&valid), valid);
}

#[test]
fn every_document_refuses_another_format_version() {
    let documents = [
        (
            json!({"format": 3, "attribute": {"name": "up"}, "spans": []}),
            "interval",
        ),
        (
            json!({"format": 0, "attribute": {"name": "p"}, "events": []}),
            "point",
        ),
        (
            json!({"format": 7, "mode": "batch", "streams": []}),
            "system",
        ),
        (json!({"format": 3, "outputs": []}), "processor"),
    ];

    for (document, kind) in documents {
        let message = match kind {
            "interval" => refusal::<TimeIntervalSequence>(&document),
            "point" => refusal::<TimePointSequence<i64>>(&document),
            "system" => refusal::<StreamSystem>(&document),
            _ => refusal::<Processor>(&document),
        };
        assert!(
            message.contains("unsupported format version"),
            "{kind}: {message}"
        );
    }

    let missing = refusal::<StreamSystem>(&json!({"mode": "batch", "streams": []}));
    assert!(missing.contains("format"), "{missing}");
}

// --------------------------------------------------------------- systems

/// A system with a stream of every shape and value type, and processors of
/// every kind: derived points and derived timelines.
fn full_system(random: &mut Random) -> StreamSystem {
    let mut system = StreamSystem::batch();
    let at = |random: &mut Random| random.between(DOMAIN_START, DOMAIN_END);

    let count = (0..random.below(6)).map(|_| TimePointEvent::new(at(random), random.between(0, 4)));
    system
        .insert_stream(
            "count",
            TimePointSequence::from_events("count", count.collect()).with_observed(extent(random)),
        )
        .unwrap();
    let temperature = (0..random.below(5))
        .map(|_| TimePointEvent::new(at(random), random.between(-20, 20) as f64 / 4.0));
    system
        .insert_stream(
            "temperature",
            TimePointSequence::from_events("temperature", temperature.collect()),
        )
        .unwrap();
    let flags = (0..random.below(5)).map(|_| TimePointEvent::new(at(random), random.chance(1, 2)));
    system
        .insert_stream(
            "flag",
            TimePointSequence::from_events("flag", flags.collect()),
        )
        .unwrap();
    let lines = (0..random.below(4))
        .map(|_| TimePointEvent::new(at(random), format!("line {}", random.below(9))));
    system
        .insert_stream(
            "log",
            TimePointSequence::from_events("log", lines.collect()),
        )
        .unwrap();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::from_spans("up", spans(random, 5)).with_observed(extent(random)),
        )
        .unwrap();
    system
        .insert_stream(
            "shifted",
            TimeIntervalSequence::from_spans("raw", spans(random, 5))
                .transform(-1, 2)
                .unwrap(),
        )
        .unwrap();

    // The processors read what is above.
    if random.chance(2, 3) {
        let kept = Events::Matching(Pattern::new("count", Condition::Less(3_i64)));
        system
            .add_processor(Processor::new("count.kept", "count.kept", kept))
            .unwrap();
    }
    if random.chance(2, 3) {
        let busy = Formula::state("up").or(Formula::state("shifted"));
        system
            .add_processor(Processor::new("busy", "busy", busy))
            .unwrap();
    }
    if random.chance(2, 3) {
        let busy = Formula::occurs(Pattern::new("count", Condition::Greater(1_i64)));
        system
            .add_processor(Processor::new("high", "high", busy))
            .unwrap();
    }
    if random.chance(2, 3) {
        let inside = Formula::between(
            Pattern::new("log", Condition::Equals("line 1".to_owned())),
            Pattern::new("log", Condition::Equals("line 2".to_owned())),
        );
        system
            .add_processor(Processor::new("present", "present", inside))
            .unwrap();
    }

    if random.chance(1, 2) {
        let kept = Events::Matching(Pattern::new(
            "log",
            Condition::NotEquals("line 0".to_owned()),
        ));
        system
            .add_processor(Processor::new("log.kept", "log.kept", kept))
            .unwrap();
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
        for id in system.stream_ids() {
            let id = id.as_str();
            assert_eq!(loaded.get(id), system.get(id), "{id}");
            assert_eq!(loaded.is_derived(id), system.is_derived(id), "{id}");
        }
        assert_eq!(
            serde_json::to_string(&loaded).unwrap(),
            text,
            "writing is stable"
        );

        // Derived streams are not stored, only the recorded data and the rules.
        let saved: Json = serde_json::from_str(&text).unwrap();
        let stored: Vec<&str> = saved["streams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stream| stream["stream"].as_str().unwrap())
            .collect();
        let streams: Vec<String> = system.streams().map(ToString::to_string).collect();
        assert_eq!(stored, streams);
        assert_eq!(
            saved["processors"].as_array().unwrap().len(),
            system.processors().len()
        );
    });
}

#[test]
fn a_slice_loads_with_the_derived_streams_of_its_own_streams() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "motion",
            TimePointSequence::from_events(
                "motion",
                vec![
                    TimePointEvent::new(0, "start".to_owned()),
                    TimePointEvent::new(20, "end".to_owned()),
                ],
            ),
        )
        .unwrap();
    system
        .add_processor(Processor::new(
            "presence",
            "presence",
            Formula::between(
                Pattern::new("motion", Condition::Equals("start".to_owned())),
                Pattern::new("motion", Condition::Equals("end".to_owned())),
            ),
        ))
        .unwrap();

    // The slice holds the presence of the whole system, cut to the window,
    // although the window holds neither event.
    let slice = system.slice(5..10);
    assert_eq!(slice.intervals("presence").unwrap().len(), 1);

    // Saving keeps the streams and the processors, and loading evaluates them
    // again over the streams the slice holds.
    let loaded = round_trip(&slice);
    assert_ne!(loaded, slice);
    assert_eq!(loaded.get("motion"), slice.get("motion"));
    assert!(loaded.processors().eq(slice.processors()));
    assert!(loaded.intervals("presence").unwrap().is_empty());
    assert_eq!(round_trip(&loaded), loaded);
}

#[test]
fn a_loaded_system_keeps_behaving_like_the_original() {
    let mut random = Random::new(11);
    let mut system = full_system(&mut random);
    let mut loaded = round_trip(&system);

    // The same update gives the same report and the same derived streams.
    let update = || {
        let mut update = Update::new();
        update.points("count", [TimePointEvent::new(DOMAIN_START + 1, 2_i64)]);
        update.spans("up", [span(DOMAIN_START, DOMAIN_START + 3)]);
        update
    };
    assert_eq!(
        loaded.update(update()).unwrap(),
        system.update(update()).unwrap()
    );
    assert_eq!(loaded, system);

    // A value of another type is still refused, and a derived stream is read-only.
    let mut wrong = Update::new();
    wrong.points("log", [TimePointEvent::new(3, 1_i64)]);
    assert!(loaded.update(wrong).is_err());
    for id in loaded.derived().cloned().collect::<Vec<_>>() {
        let mut into_derived = Update::new();
        into_derived.spans(id.as_str(), [span(0, 1)]);
        assert!(loaded.update(into_derived).is_err(), "{id}");
    }
}

#[test]
fn a_system_document_has_a_stable_shape() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "count",
            TimePointSequence::from_events("count", vec![TimePointEvent::new(3, 7_i64)]),
        )
        .unwrap();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::from_spans("up", vec![span(0, 5)]),
        )
        .unwrap();
    let processor = Processor::new("again", "again", Formula::state("up"));
    system.add_processor(processor.clone()).unwrap();

    let mut rules = serde_json::to_value(&processor).unwrap();
    rules.as_object_mut().unwrap().remove("format");

    let everything = json!([[i64::MIN, i64::MAX]]);
    assert_eq!(
        serde_json::to_value(&system).unwrap(),
        json!({
            "format": 2,
            "mode": "batch",
            "streams": [
                {
                    "stream": "count",
                    "sequence": {
                        "type": "i64", "attribute": {"name": "count"},
                        "observed": everything, "events": [{"timestamp": 3, "value": 7}]
                    }
                },
                {
                    "stream": "up",
                    "sequence": {
                        "type": "intervals", "attribute": {"name": "up"},
                        "transformation": [0, 0], "observed": everything, "spans": [[0, 5]]
                    }
                }
            ],
            "processors": [rules]
        })
    );
}

#[test]
fn a_cleaned_stream_is_saved_as_recorded_and_its_clean_stream_evaluated_again() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "motion",
            TimePointSequence::from_events(
                "motion",
                vec![
                    TimePointEvent::new(1, "start".to_owned()),
                    TimePointEvent::new(2, "noise".to_owned()),
                    TimePointEvent::new(3, "end".to_owned()),
                ],
            ),
        )
        .unwrap();
    let clean = Events::Matching(Pattern::new(
        "motion",
        Condition::NotEquals("noise".to_owned()),
    ));
    system
        .add_processor(Processor::new("motion.clean", "motion.clean", clean))
        .unwrap();

    // Only the recorded stream is saved, noise included.
    let saved = serde_json::to_value(&system).unwrap();
    let streams = saved["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0]["stream"], "motion");
    assert_eq!(
        streams[0]["sequence"]["events"].as_array().unwrap().len(),
        3
    );

    let loaded: StreamSystem = round_trip(&system);
    assert_eq!(loaded, system);
    assert_eq!(loaded.points::<String>("motion").unwrap().len(), 3);
    assert_eq!(loaded.get("motion.clean"), system.get("motion.clean"));
    assert_eq!(loaded.points::<String>("motion.clean").unwrap().len(), 2);
    assert!(loaded.is_derived("motion.clean"));
}

fn stream(id: &str, sequence: Json) -> Json {
    json!({"stream": id, "sequence": sequence})
}

fn points(kind: &str, events: Json) -> Json {
    json!({"type": kind, "attribute": {"name": "x"}, "events": events})
}

fn system_of(streams: Vec<Json>, processors: Vec<Json>) -> Json {
    json!({"format": 2, "mode": "batch", "streams": streams, "processors": processors})
}

/// The body of a processor in a system document, its id its output.
fn rules(output: &str, formula: Json) -> Json {
    json!({"id": output, "output": output, "formula": formula})
}

#[test]
fn a_stream_of_an_unknown_value_type_is_refused_by_id() {
    let message = refusal::<StreamSystem>(&system_of(
        vec![
            stream("good", points("i64", json!([]))),
            stream("odd", points("complex", json!([]))),
        ],
        vec![],
    ));

    assert!(
        message.contains("`odd`") && message.contains("does not support"),
        "{message}"
    );
}

#[test]
fn a_stream_of_record_values_is_refused_by_id() {
    let message = refusal::<StreamSystem>(&system_of(
        vec![stream(
            "records",
            points("value", json!([{"timestamp": 1, "value": {"n": 1}}])),
        )],
        vec![],
    ));

    assert!(
        message.contains("`records`") && message.contains("does not support"),
        "{message}"
    );
}

#[test]
fn a_stream_with_data_outside_its_extent_is_refused_by_id() {
    let mut outside = stream("p", points("i64", json!([{"timestamp": 50, "value": 1}])));
    outside["sequence"]["observed"] = json!([[0, 10]]);

    let message = refusal::<StreamSystem>(&system_of(vec![outside], vec![]));
    assert!(
        message.contains("`p`") && message.contains("outside"),
        "{message}"
    );
}

#[test]
fn a_stream_that_appears_twice_is_refused() {
    let message = refusal::<StreamSystem>(&system_of(
        vec![
            stream("p", points("i64", json!([]))),
            stream("p", points("bool", json!([]))),
        ],
        vec![],
    ));

    assert!(
        message.contains("`p`") && message.contains("twice"),
        "{message}"
    );
}

#[test]
fn a_system_round_trips_with_its_mode() {
    let mut live = StreamSystem::live();
    live.insert_stream(
        "up",
        TimeIntervalSequence::from_spans("up", vec![span(0, 10)]),
    )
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
fn a_stream_pattern_or_input_named_under_key_is_refused() {
    let system = json!({"format": 2, "mode": "batch",
        "streams": [{"key": "p", "sequence": points("i64", json!([]))}]});
    let message = refusal::<StreamSystem>(&system);
    assert!(message.contains("missing field `stream`"), "{message}");

    let pattern = json!({"key": "p", "type": "i64", "condition": "any"});
    let message = serde_json::from_value::<Pattern>(pattern)
        .unwrap_err()
        .to_string();
    assert!(message.contains("missing field `stream`"), "{message}");

    let processor = json!({"format": 2, "id": "a", "output": "a",
        "formula": {"state": {"state": "b"}}, "inputs": [{"key": "b", "input": "timeline"}]});
    let message = refusal::<Processor>(&processor);
    assert!(message.contains("missing field `stream`"), "{message}");
}

#[test]
fn a_system_document_of_an_unknown_mode_or_none_is_refused() {
    let unknown = json!({"format": 2, "mode": "streaming", "streams": []});
    let message = refusal::<StreamSystem>(&unknown);
    assert!(message.contains("streaming"), "{message}");

    let without = json!({"format": 2, "streams": []});
    assert!(refusal::<StreamSystem>(&without).contains("mode"));
}

#[test]
fn processors_are_evaluated_on_load_and_a_failing_one_is_the_load_error() {
    let streams = vec![
        stream("a", points("i64", json!([{"timestamp": 1, "value": 5}]))),
        stream(
            "up",
            json!({"type": "intervals", "attribute": {"name": "up"}, "spans": [[0, 5]]}),
        ),
    ];

    // Derived streams come back from the processors, in order.
    let document = system_of(
        streams.clone(),
        vec![
            rules("first", json!({"state": {"state": "up"}})),
            rules("second", json!({"state": {"state": "first"}})),
        ],
    );
    let system: StreamSystem = load(&document).unwrap();
    assert_eq!(system.derived().count(), 2);
    assert_eq!(system.intervals("second").unwrap().len(), 1);
    assert_eq!(system.processors().len(), 2);

    // A processor that reads a stream nobody holds.
    let missing = system_of(
        streams.clone(),
        vec![rules("out", json!({"state": {"state": "nowhere"}}))],
    );
    let message = refusal::<StreamSystem>(&missing);
    assert!(
        message.contains("`out`") && message.contains("nowhere"),
        "{message}"
    );

    // A processor that reads a stream of another shape than it asks for.
    let wrong_shape = system_of(
        streams.clone(),
        vec![rules("out", json!({"state": {"state": "a"}}))],
    );
    assert!(refusal::<StreamSystem>(&wrong_shape).contains("`out`"));

    // A processor that writes a stream the system already holds.
    let taken = system_of(
        streams.clone(),
        vec![rules("up", json!({"state": {"state": "first"}}))],
    );
    assert!(refusal::<StreamSystem>(&taken).contains("`up`"));

    // A processor that fails its own check.
    let invalid = system_of(
        streams.clone(),
        vec![
            json!({"id": "out", "output": "out", "formula": {"state": {"state": "up"}},
            "inputs": [{"stream": "up", "input": "timeline"}, {"stream": "up", "input": "timeline"}]}),
        ],
    );
    assert!(refusal::<StreamSystem>(&invalid).contains("twice"));

    // Two processors under one id, and two of one formula.
    let same_id = system_of(
        streams.clone(),
        vec![
            json!({"id": "p", "output": "first", "formula": {"state": {"state": "up"}}}),
            json!({"id": "p", "output": "second", "formula": {"state": {"not": {"state": "up"}}}}),
        ],
    );
    let message = refusal::<StreamSystem>(&same_id);
    assert!(message.contains("processor `p`"), "{message}");
    let same_label = system_of(
        streams,
        vec![
            rules("first", json!({"state": {"state": "up"}})),
            rules("second", json!({"state": {"state": "up"}})),
        ],
    );
    let message = refusal::<StreamSystem>(&same_label);
    assert!(message.contains("label"), "{message}");
}

#[test]
fn processor_ids_round_trip_and_a_format_1_document_is_refused() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::from_spans("up", vec![span(0, 5)]),
        )
        .unwrap();
    // The id that sorts first reads the output of the one that sorts last.
    system
        .add_processor(Processor::new("z-source", "down", !Formula::state("up")))
        .unwrap();
    system
        .add_processor(Processor::new("a-reader", "again", Formula::state("down")))
        .unwrap();

    let document = serde_json::to_value(&system).unwrap();
    assert_eq!(document["format"], 2);
    let ids: Vec<&Json> = document["processors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|processor| &processor["id"])
        .collect();
    assert_eq!(ids, [&json!("z-source"), &json!("a-reader")]);

    let loaded: StreamSystem = round_trip(&system);
    assert_eq!(loaded, system);
    assert_eq!(
        loaded
            .processor("a-reader")
            .map(|processor| processor.output().as_str()),
        Some("again")
    );
    assert_eq!(loaded.get("again").unwrap().label(), "down");

    let mut old = document;
    old["format"] = json!(1);
    let message = refusal::<StreamSystem>(&old);
    assert!(
        message.contains("unsupported format version 1"),
        "{message}"
    );
    // A format 2 document without an id, alone or in a system.
    let formula = json!({"state": {"state": "up"}});
    let message =
        refusal::<Processor>(&json!({"format": 2, "output": "o", "formula": formula.clone()}));
    assert!(message.contains("`id`"), "{message}");
    let message = refusal::<StreamSystem>(&json!({
        "format": 2,
        "mode": "batch",
        "streams": [],
        "processors": [{"output": "o", "formula": formula}],
    }));
    assert!(message.contains("`id`"), "{message}");

    let mut old = serde_json::to_value(system.processor("a-reader").unwrap()).unwrap();
    old["format"] = json!(1);
    let message = refusal::<Processor>(&old);
    assert!(
        message.contains("unsupported format version 1"),
        "{message}"
    );
}

// ------------------------------------------------------------ processors

fn condition(random: &mut Random) -> Condition<i64> {
    let bound = random.between(0, 4);
    match random.below(7) {
        0 => Condition::Equals(bound),
        1 => Condition::Less(bound),
        2 => Condition::GreaterOrEqual(bound),
        3 => Condition::Within {
            low: bound,
            high: bound + 2,
        },
        4 => Condition::In(vec![bound, bound + 1]),
        5 => Condition::Not(Box::new(Condition::Equals(bound))),
        _ => Condition::Or(vec![
            Condition::Less(1),
            Condition::And(vec![Condition::Any, Condition::Equals(bound)]),
        ]),
    }
}

fn pattern(random: &mut Random) -> Pattern {
    let id = if random.chance(1, 2) { "p" } else { "q" };
    Pattern::new(id, condition(random))
}

fn leaf(random: &mut Random) -> Formula {
    match random.below(6) {
        0 => Formula::state(if random.chance(1, 2) { "s" } else { "t" }),
        1 => Formula::occurs(pattern(random)),
        2 => Formula::while_matching(pattern(random)),
        3 => Formula::while_within(pattern(random), random.between(1, 6)),
        4 => Formula::hold(pattern(random), random.between(1, 5)),
        _ => Formula::between(pattern(random), pattern(random)),
    }
}

fn formula(random: &mut Random, depth: u32) -> Formula {
    if depth == 0 || random.chance(1, 3) {
        return leaf(random);
    }
    match random.below(5) {
        0 => !formula(random, depth - 1),
        1 => formula(random, depth - 1).and(formula(random, depth - 1)),
        2 => formula(random, depth - 1).or(formula(random, depth - 1)),
        3 => formula(random, depth - 1).shift(random.between(-3, 3), random.between(-3, 3)),
        _ => formula(random, depth - 1).conjunctive_normal_form(),
    }
}

fn world(random: &mut Random) -> StreamSystem {
    let mut system = StreamSystem::batch();
    for id in ["p", "q"] {
        let events = (0..random.below(8))
            .map(|_| {
                TimePointEvent::new(
                    random.between(DOMAIN_START, DOMAIN_END),
                    random.between(0, 4),
                )
            })
            .collect();
        system
            .insert_stream(
                id,
                TimePointSequence::from_events(id, events).with_observed(extent(random)),
            )
            .unwrap();
    }
    for id in ["s", "t"] {
        system
            .insert_stream(
                id,
                TimeIntervalSequence::from_spans(id, spans(random, 4))
                    .with_observed(extent(random)),
            )
            .unwrap();
    }

    system
}

/// What `processor` derives from the members of `world`: the sequence it
/// produces, or the message of the failure.
fn derive(processor: &Processor, world: &StreamSystem) -> Result<Sequence, String> {
    let mut system = world.clone();
    system
        .add_processor(processor.clone())
        .map_err(|error| error.to_string())?;
    Ok(system
        .get(processor.output().as_str())
        .expect("the output is derived")
        .clone())
}

#[test]
fn random_processors_round_trip_and_evaluate_identically() {
    for_each_seed(property_cases(), |random, _| {
        let processor = Processor::new("o0", "o0", formula(random, 3));
        let loaded = round_trip(&processor);
        let world = world(random);

        assert_eq!(loaded, processor);
        assert!(loaded.check().is_ok());
        assert_eq!(derive(&loaded, &world), derive(&processor, &world));
    });
}

/// A processor for a pattern of every value type and for an output of every
/// kind.
fn every_kind(patterns: &[Pattern]) -> Vec<Processor> {
    let mut processors = Vec::new();
    for (index, pattern) in patterns.iter().enumerate() {
        processors.push(Processor::new(
            format!("occurs {index}"),
            format!("occurs {index}"),
            Formula::occurs(pattern.clone()),
        ));
    }
    processors.extend([
        Processor::new(
            "matching",
            "matching",
            chronoloom::Events::Matching(patterns[0].clone()),
        ),
        Processor::new("changes", "changes", chronoloom::Events::changes("i")),
    ]);

    processors
}

fn every_pattern() -> [Pattern; 4] {
    [
        Pattern::new(
            "f",
            Condition::Within {
                low: 0.5,
                high: 2.5,
            },
        ),
        Pattern::new("i", Condition::In(vec![1_i64, 2])),
        Pattern::new("b", Condition::Equals(true)),
        Pattern::new("t", Condition::NotEquals(String::from("off"))),
    ]
}

#[test]
fn every_pattern_type_and_output_kind_round_trips() {
    let patterns = every_pattern();
    let processors = every_kind(&patterns);

    for processor in &processors {
        assert_eq!(&round_trip(processor), processor);
    }
    let value_types: Vec<&str> = patterns.iter().map(Pattern::value_type_name).collect();
    assert_eq!(
        value_types,
        ["f64", "i64", "bool", "alloc::string::String",]
    );
}

#[test]
fn a_processor_document_has_a_stable_shape() {
    let processor = Processor::new(
        "detector",
        "motion",
        Formula::between(
            Pattern::new("door", Condition::Equals(String::from("open"))),
            Pattern::new("count", Condition::Less(3_i64)),
        ),
    );

    assert_eq!(
        serde_json::to_value(&processor).unwrap(),
        json!({
            "format": 2,
            "id": "detector",
            "output": "motion",
            "formula": {"state": {"between": {
                "start": {"stream": "door", "type": "text", "condition": {"equals": "open"}},
                "end": {"stream": "count", "type": "i64", "condition": {"less": 3}}
            }}}
        })
    );
}

fn processor_of(output: &str, formula: Json) -> Json {
    json!({"format": 2, "id": output, "output": output, "formula": formula})
}

#[test]
fn a_processor_that_reads_its_own_output_is_a_cycle_and_is_refused() {
    let message = refusal::<Processor>(&processor_of("a", json!({"state": {"state": "a"}})));
    assert!(message.contains("circle"), "{message}");

    let chain: Processor = load(&processor_of("a", json!({"state": {"state": "b"}}))).unwrap();
    assert!(chain.check().is_ok());
}

#[test]
fn a_formula_of_a_kind_that_was_removed_is_refused() {
    let by = json!({"stream": "r", "path": "id"});
    for kind in ["per_entity", "any_entity", "count_entities"] {
        let document = processor_of("a", json!({kind: {"by": by, "formula": {"state": "b"}}}));
        let message = refusal::<Processor>(&document);
        assert!(message.contains(kind), "{message}");
    }
}

#[test]
fn a_pattern_of_an_unknown_or_removed_value_type_is_refused() {
    let pattern = |extra: Json| {
        let mut base = json!({"stream": "k", "type": "f64", "condition": "any"});
        for (name, value) in extra.as_object().unwrap() {
            base[name] = value.clone();
        }
        processor_of("a", json!({"state": {"occurs": base}}))
    };

    let unknown = refusal::<Processor>(&pattern(json!({"type": "decimal"})));
    assert!(
        unknown.contains("`k`") && unknown.contains("unsupported"),
        "{unknown}"
    );
    // Record values were removed: a pattern on them, with or without a path,
    // is a value type the format no longer supports.
    for removed in [
        json!({"type": "value"}),
        json!({"type": "value", "path": "a"}),
    ] {
        let message = refusal::<Processor>(&pattern(removed));
        assert!(message.contains("unsupported"), "{message}");
    }
}

#[test]
fn a_timeout_that_holds_nothing_is_refused() {
    let document = |timeout: i64| {
        processor_of(
            "a",
            json!({"state": {"while": {
                "pattern": {"stream": "k", "type": "i64", "condition": "any"},
                "timeout": timeout
            }}}),
        )
    };

    for timeout in [0, -4] {
        assert!(refusal::<Processor>(&document(timeout)).contains("at least one tick"));
    }
    assert!(load::<Processor>(&document(1)).is_ok());
}

// ------------------------------------------------------- declared inputs

fn with_inputs(processor: Processor) -> Processor {
    processor
        .with_input("timeline", Input::Timeline)
        .with_input("floats", Input::Points(Kind::Float))
        .with_input("log", Input::Points(Kind::Text))
}

#[test]
fn declared_inputs_round_trip_and_are_left_out_when_there_are_none() {
    let processor = with_inputs(Processor::new("a", "a", Formula::state("timeline")));
    let document = serde_json::to_value(&processor).unwrap();

    assert_eq!(
        document["inputs"],
        json!([
            {"stream": "floats", "input": {"points": "float"}},
            {"stream": "log", "input": {"points": "text"}},
            {"stream": "timeline", "input": "timeline"},
        ])
    );
    assert_eq!(round_trip(&processor), processor);
    assert_eq!(round_trip(&processor).inputs(), processor.inputs());

    let plain = serde_json::to_value(Processor::new("a", "a", Formula::state("b"))).unwrap();
    assert!(plain.get("inputs").is_none());
}

#[test]
fn an_input_declared_twice_is_refused() {
    let message = refusal::<Processor>(&json!({
        "format": 2,
        "inputs": [
            {"stream": "a", "input": "timeline"},
            {"stream": "a", "input": {"points": "bool"}},
        ],
        "id": "o",
        "output": "o",
        "formula": {"state": {"state": "x"}},
    }));
    assert!(
        message.contains("`a`") && message.contains("twice"),
        "{message}"
    );
}

#[test]
fn a_document_without_declared_inputs_loads() {
    let loaded: Processor = load(&processor_of("a", json!({"state": {"state": "b"}}))).unwrap();
    assert!(loaded.declared("b").is_none());
}

// ----------------------------------------------------------- JSON Schema

#[cfg(feature = "json-schema")]
fn assert_matches_schema(processor: &Processor) {
    let schema = chronoloom::serialisation::processor_json_schema();
    let document = serde_json::to_value(processor).unwrap();
    let problems = validator::validate(&schema, &document);

    assert!(problems.is_empty(), "{problems:#?}\nin {document}");
}

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_accepts_the_documents_of_random_processors() {
    for_each_seed(property_cases(), |random, _| {
        let mut processor = Processor::new("o0", "o0", formula(random, 3));
        if random.chance(1, 2) {
            processor = with_inputs(processor);
        }
        assert_matches_schema(&processor);
    });
}

#[cfg(feature = "json-schema")]
#[test]
fn the_schema_accepts_every_pattern_type_and_output_kind() {
    for processor in every_kind(&every_pattern()) {
        assert_matches_schema(&with_inputs(processor));
    }
    assert_matches_schema(&Processor::new(
        "timeout",
        "timeout",
        Formula::while_within(Pattern::new("p", Condition::Any::<f64>), 3),
    ));
}

// ------------------------------------------------------------ a mixed use

#[test]
fn a_saved_system_and_processor_reproduce_a_derived_result() {
    let mut random = Random::new(5);
    let world = world(&mut random);
    let processor = Processor::new("a", "a", Formula::state("s").or(Formula::state("t")));

    let derived = derive(&processor, &world).unwrap();
    let mut system = world.clone();
    system.add_processor(processor.clone()).unwrap();
    let loaded = round_trip(&system);
    assert_eq!(loaded.get("a"), Some(&derived));
    let again = derive(&round_trip(&processor), &world).unwrap();

    assert_eq!(again, derived);
    assert!(matches!(derived, Sequence::TimeInterval(_)));
}

// ------------------------------------------------------------- the README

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
fn the_readme_example_is_the_doctest_of_the_serialisation_module() {
    let readme = include_str!("../README.md").lines().map(str::to_owned);
    let module = include_str!("../src/serialisation/mod.rs")
        .lines()
        .map(|line| line.strip_prefix("//!").unwrap_or(line))
        .map(|line| line.strip_prefix(' ').unwrap_or(line).to_owned());

    let documented = first_block(readme, "## Saving and loading", "```rust,ignore");
    let tested = first_block(
        module,
        "Saving and loading: the `serde` form of sequences, systems and processors,",
        "```",
    );

    assert!(!documented.is_empty());
    assert_eq!(documented, tested);
}
