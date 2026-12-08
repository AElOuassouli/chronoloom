// Parked with the processor orchestration of the stream system, until the processing rework.
// Not compiled: Cargo builds only the files directly in `tests/`.

//! Saving and loading, behind the `serde` feature: lossless round trips of
//! sequences, systems and processors, and the refusals of a document that would
//! break an invariant.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/observed_over.rs"]
mod observed_over;
#[path = "common/time_order.rs"]
mod time_order;
#[cfg(feature = "json-schema")]
#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::serialisation::FORMAT_VERSION;
use chronoloom::stream_system::{DatasetMode, StreamSystem, Update};
use chronoloom::{
    Condition, Events, ObservationTime, Formula, Input, IntervalError, DType, Pattern, Processor, Sequence,
    TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence,
};

use observed_over::ObservedOver;
use common::{
    bounds, observation_time, for_each_seed, property_cases, span, spans, Random, DOMAIN_END, DOMAIN_START,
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
            TimePointSequence::from_events("count", count.collect()).with_observed_over(observation_time(random)),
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
            TimeIntervalSequence::from_spans("up", spans(random, 5)).with_observed_over(observation_time(random)),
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
                        "type": "integer", "attribute": {"name": "count"},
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

fn points(dtype: &str, events: Json) -> Json {
    json!({"type": dtype, "attribute": {"name": "x"}, "events": events})
}

fn system_of(streams: Vec<Json>, processors: Vec<Json>) -> Json {
    json!({"format": 2, "mode": "batch", "streams": streams, "processors": processors})
}

/// The body of a processor in a system document, its id its output.
fn rules(output: &str, formula: Json) -> Json {
    json!({"id": output, "output": output, "formula": formula})
}

#[test]
fn processors_are_evaluated_on_load_and_a_failing_one_is_the_load_error() {
    let streams = vec![
        stream("a", points("integer", json!([{"timestamp": 1, "value": 5}]))),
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
                TimePointSequence::from_events(id, events).with_observed_over(observation_time(random)),
            )
            .unwrap();
    }
    for id in ["s", "t"] {
        system
            .insert_stream(
                id,
                TimeIntervalSequence::from_spans(id, spans(random, 4))
                    .with_observed_over(observation_time(random)),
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

fn processor_of(output: &str, formula: Json) -> Json {
    json!({"format": 2, "id": output, "output": output, "formula": formula})
}

// ------------------------------------------------------- declared inputs

fn with_inputs(processor: Processor) -> Processor {
    processor
        .with_input("timeline", Input::Timeline)
        .with_input("floats", Input::Points(DType::Float))
        .with_input("log", Input::Points(DType::Text))
}

// ----------------------------------------------------------- JSON Schema

#[cfg(feature = "json-schema")]
fn assert_matches_schema(processor: &Processor) {
    let schema = chronoloom::serialisation::processor_json_schema();
    let document = serde_json::to_value(processor).unwrap();
    let problems = validator::validate(&schema, &document);

    assert!(problems.is_empty(), "{problems:#?}\nin {document}");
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
    assert!(matches!(derived, Sequence::Interval(_)));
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
