// Parked with the processor orchestration of the stream system, until the processing rework.
// Not compiled: Cargo builds only the files directly in `tests/`.

//! The minimal core as a whole: a system in either mode, processors in read
//! order whatever their ids, unique labels, timelines with an open last span,
//! format 2 documents, and refusals that change nothing.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;
#[path = "common/update.rs"]
mod update;

use serde_json::json;

use chronoloom::stream_system::{DatasetMode, StreamSystem, Update, UpdateError};
use chronoloom::{
    ObservationTime, Formula, Processor, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent,
    TimePointSequence,
};

use common::{bounds, for_each_seed, property_cases, span, Random};
use streams::{
    empty_streams, processors, stream, updates, POINT_INPUTS, STATE_INPUTS, TEXT_INPUTS,
};

const MODES: [DatasetMode; 2] = [DatasetMode::Batch, DatasetMode::Live];

fn round_trip(system: &StreamSystem) -> StreamSystem {
    let text = serde_json::to_string(system).expect("a system serialises");
    serde_json::from_str(&text).expect("a saved system loads")
}

fn ids(system: &StreamSystem) -> Vec<String> {
    system
        .processors()
        .map(|processor| processor.id().as_str().to_owned())
        .collect()
}

/// The read order by its definition: again and again, the processor of the
/// smallest id among those that read no output of a processor not yet taken.
fn read_order(system: &StreamSystem) -> Vec<String> {
    let mut remaining: Vec<&Processor> = system.processors().collect();
    remaining.sort_by(|left, right| left.id().as_str().cmp(right.id().as_str()));
    let mut order = Vec::new();
    while !remaining.is_empty() {
        let free = remaining
            .iter()
            .position(|processor| {
                let inputs = processor.inputs();
                !remaining
                    .iter()
                    .any(|other| inputs.contains(other.output()))
            })
            .expect("the processors of a system form no cycle");
        order.push(remaining.remove(free).id().as_str().to_owned());
    }
    order
}

/// Every derived stream of `system` equals its processors run from scratch
/// over `streams`, which holds the same streams and no processor.
fn derived_as_from_scratch(system: &StreamSystem, streams: &StreamSystem) {
    let list: Vec<Processor> = system.processors().cloned().collect();
    let expected = update::run(streams, &list).expect("the processors run from scratch");
    assert!(system.derived().eq(expected.derived()));
    for id in expected.derived() {
        assert_eq!(system.get(id.as_str()), expected.get(id.as_str()), "{id}");
    }
}

/// The empty input streams of the generator, in `mode`.
fn inputs_in(mode: DatasetMode) -> StreamSystem {
    let mut system = empty_streams();
    system.set_mode(mode);
    system
}

// ----------------------------------------------------------------- modes

#[test]
fn both_modes_save_the_same_format_2_document_but_for_the_mode_and_load_it_back() {
    for_each_seed(property_cases(), |random, _| {
        let list = processors(random);
        let stream = stream(random);
        let (mut live, mut batch) = (inputs_in(DatasetMode::Live), inputs_in(DatasetMode::Batch));
        for processor in &list {
            assert_eq!(
                live.add_processor(processor.clone()),
                batch.add_processor(processor.clone())
            );
        }
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(live.update(for_live), batch.update(for_batch));
        }
        if stream.from < stream.horizon {
            let window = ObservationTime::new(stream.from, stream.horizon).unwrap();
            assert_eq!(live.observe(&window), batch.observe(&window));
        }
        // A processor nothing reads, taken out of both.
        let last = list
            .last()
            .expect("the generator makes one processor at least");
        assert_eq!(
            live.remove_processor(last.id().as_str()),
            batch.remove_processor(last.id().as_str())
        );

        let saved_live = serde_json::to_value(&live).unwrap();
        let mut saved_batch = serde_json::to_value(&batch).unwrap();
        assert_eq!(saved_live["format"], 2);
        assert_eq!(saved_live["mode"], "live");
        assert_eq!(saved_batch["mode"], "batch");
        saved_batch["mode"] = json!("live");
        assert_eq!(saved_live, saved_batch);

        for system in [&live, &batch] {
            let loaded = round_trip(system);
            assert_eq!(&loaded, system);
            assert_eq!(loaded.mode(), system.mode());
            assert_eq!(ids(&loaded), ids(system));
        }
    });
}

#[test]
fn a_format_1_document_is_refused_in_both_modes() {
    for mode in MODES {
        let mut system = StreamSystem::batch();
        system.set_mode(mode);
        system
            .insert_stream(
                "door",
                TimeIntervalSequence::from_spans("door", vec![span(0, 5)]),
            )
            .unwrap();
        system
            .add_processor(Processor::new("p", "closed", !Formula::state("door")))
            .unwrap();
        assert_eq!(round_trip(&system), system);

        let mut old = serde_json::to_value(&system).unwrap();
        old["format"] = json!(1);
        let message = serde_json::from_value::<StreamSystem>(old)
            .expect_err("a format 1 document is refused")
            .to_string();
        assert!(
            message.contains("unsupported format version 1"),
            "{mode:?}: {message}"
        );
    }
}

// ------------------------------------------------------------ read order

#[test]
fn processors_keep_their_read_order_through_removals_and_a_round_trip() {
    for_each_seed(property_cases(), |random, _| {
        // The generator's ids run against the order its processors read each
        // other in.
        let list = processors(random);
        let stream = stream(random);
        let mut system = inputs_in(if random.chance(1, 2) {
            DatasetMode::Batch
        } else {
            DatasetMode::Live
        });
        let mut streams = empty_streams();
        for processor in &list {
            system.add_processor(processor.clone()).unwrap();
        }
        assert_eq!(ids(&system), read_order(&system));

        let mut removed = Vec::new();
        for (update, for_streams) in updates(random, &stream) {
            system.update(update).unwrap();
            streams.update(for_streams).unwrap();

            // A random processor out, refused while another reads it.
            if random.chance(1, 3) && system.processors().len() > 0 {
                let before = system.clone();
                let index = random.below(system.processors().len() as u64) as usize;
                let id = ids(&system)[index].clone();
                match system.remove_processor(&id) {
                    Ok(processor) => removed.push(processor),
                    Err(UpdateError::Read { .. }) => assert_eq!(system, before),
                    Err(other) => panic!("an unexpected refusal: {other}"),
                }
                assert_eq!(ids(&system), read_order(&system));
            }

            // Saved and loaded, the order and the derived streams are kept,
            // and the next update follows them as before.
            if random.chance(1, 4) {
                let loaded = round_trip(&system);
                assert_eq!(ids(&loaded), ids(&system));
                assert_eq!(loaded, system);
                system = loaded;
            }
            derived_as_from_scratch(&system, &streams);
        }

        // Added back the other way round, each takes its place again.
        for processor in removed.into_iter().rev() {
            system.add_processor(processor).unwrap();
            assert_eq!(ids(&system), read_order(&system));
        }
        let loaded = round_trip(&system);
        assert_eq!(ids(&loaded), ids(&system));
        derived_as_from_scratch(&loaded, &streams);
    });
}

// ---------------------------------------------------------------- labels

#[test]
fn a_formula_under_a_second_output_is_refused_until_the_first_is_removed() {
    for mode in MODES {
        let mut system = StreamSystem::batch();
        system.set_mode(mode);
        system
            .insert_stream(
                "door",
                TimeIntervalSequence::from_spans("door", vec![span(0, 5)]),
            )
            .unwrap();
        let closed = !Formula::state("door");
        system
            .add_processor(Processor::new("first", "closed", closed.clone()))
            .unwrap();
        let before = system.clone();

        let second = Processor::new("second", "shut", closed.clone());
        assert_eq!(
            system.add_processor(second.clone()),
            Err(UpdateError::LabelTaken {
                label: closed.to_string(),
                by: "first".into()
            }),
            "{mode:?}"
        );
        assert_eq!(system, before);

        system.remove_processor("first").unwrap();
        system.add_processor(second).unwrap();
        assert_eq!(system.get("shut").unwrap().label(), closed.to_string());
        assert!(!system.contains("closed"));
        assert_eq!(round_trip(&system), system);
    }
}

// ------------------------------------------------------ open last spans

#[test]
fn an_open_last_span_reaches_slices_observations_readers_and_documents() {
    for mode in MODES {
        let mut system = StreamSystem::batch();
        system.set_mode(mode);
        system
            .insert_stream(
                "door",
                TimeIntervalSequence::new("door")
                    .with_observation_time(ObservationTime::new(i64::MIN, 100).unwrap()),
            )
            .unwrap();
        system
            .add_processor(Processor::new("copy", "copy", Formula::state("door")))
            .unwrap();
        system
            .add_processor(Processor::new("closed", "closed", !Formula::state("door")))
            .unwrap();
        let mut update = Update::new();
        update.spans("door", [span(0, 10)]).starts("door", [20]);
        system.update(update).unwrap();

        let door = system.intervals("door").unwrap();
        assert_eq!(bounds(door), [(0, 10), (20, 100)]);
        assert_eq!(door.open_start(), Some(20));
        // A reader follows the open span: its copy is open from the same
        // instant, and its complement, closed, ends where the open span starts.
        let copy = system.intervals("copy").unwrap();
        assert!(copy.covers_same(door) && copy.open_start() == Some(20));
        let closed = system.intervals("closed").unwrap();
        assert_eq!(bounds(closed), [(i64::MIN, 0), (10, 20)]);
        assert!(!closed.is_open());

        // Cut inside the open span, it is cut at the cut and stays open.
        let inside = system.slice(..30);
        let door_inside = inside.intervals("door").unwrap();
        assert_eq!(bounds(door_inside), [(0, 10), (20, 30)]);
        assert!(door_inside.is_open());
        assert!(inside.intervals("copy").unwrap().covers_same(door_inside));
        assert_eq!(inside.mode(), mode);
        // Cut after its start, it stays open.
        let after = system.slice(30..);
        let open = after.intervals("door").unwrap();
        assert_eq!(bounds(open), [(30, 100)]);
        assert_eq!(open.open_start(), Some(20));
        assert!(after.intervals("copy").unwrap().covers_same(open));
        assert!(after.intervals("closed").unwrap().is_empty());
        // Cut before it starts, nothing of it is stored.
        let before = system.slice(..15);
        assert_eq!(bounds(before.intervals("door").unwrap()), [(0, 10)]);
        assert!(before
            .intervals("copy")
            .unwrap()
            .covers_same(before.intervals("door").unwrap()));
        assert_eq!(
            bounds(before.intervals("closed").unwrap()),
            [(i64::MIN, 0), (10, 15)]
        );
        // Cut exactly where it starts, it is kept whole and open.
        let from_start = system.slice(20..);
        let whole = from_start.intervals("door").unwrap();
        assert_eq!(bounds(whole), [(20, 100)]);
        assert!(whole.is_open());
        assert!(from_start.intervals("copy").unwrap().covers_same(whole));
        assert!(from_start.intervals("closed").unwrap().is_empty());

        // Saved with a null end, loaded open, and its readers evaluated again.
        let saved = serde_json::to_value(&system).unwrap();
        let door_document = saved["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|stream| stream["stream"] == "door")
            .unwrap();
        assert_eq!(
            door_document["sequence"]["spans"],
            json!([[0, 10], [20, null]])
        );
        let loaded = round_trip(&system);
        assert_eq!(loaded, system);
        assert!(loaded.intervals("door").unwrap().is_open());
        // A slice cut inside the open span saves it open, and loads open.
        let loaded_inside = round_trip(&inside);
        assert_eq!(loaded_inside.get("door"), inside.get("door"));
        assert!(loaded_inside.intervals("door").unwrap().is_open());

        // Observed up to 40, the open span stops at the end of the observation time,
        // and so does its copy; past it, the complement is unknown.
        let mut observed = system.clone();
        let report = observed
            .observe(&ObservationTime::new(0, 40).unwrap())
            .unwrap();
        assert!(report.changed().contains("copy") && report.changed().contains("closed"));
        assert_eq!(
            bounds(observed.intervals("door").unwrap()),
            [(0, 10), (20, 40)]
        );
        assert!(observed.intervals("door").unwrap().is_open());
        assert!(observed
            .intervals("copy")
            .unwrap()
            .covers_same(observed.intervals("door").unwrap()));
        assert_eq!(bounds(observed.intervals("closed").unwrap()), [(10, 20)]);
        assert!(!observed.intervals("closed").unwrap().is_observed(45));
        assert_eq!(round_trip(&observed), observed);
        // An end past the observation time is accepted, and grows the observation time to it.
        let mut late_end = Update::new();
        late_end.ends("door", [50]);
        observed.update(late_end).unwrap();
        assert_eq!(
            bounds(observed.intervals("door").unwrap()),
            [(0, 10), (20, 50)]
        );
        assert_eq!(bounds(observed.intervals("closed").unwrap()), [(10, 20)]);
        assert!(!observed.intervals("closed").unwrap().is_observed(50));

        // An end closes the open span, and its readers follow.
        let mut end = Update::new();
        end.ends("door", [50]);
        system.update(end).unwrap();
        assert_eq!(
            bounds(system.intervals("copy").unwrap()),
            [(0, 10), (20, 50)]
        );
        assert_eq!(
            bounds(system.intervals("closed").unwrap()),
            [(i64::MIN, 0), (10, 20), (50, 100)]
        );
    }
}

// -------------------------------------------------------------- refusals

/// One invalid operation, drawn at random over what `system` holds, and
/// applied to it.
fn invalid_operation(random: &mut Random, system: &mut StreamSystem) -> Result<(), UpdateError> {
    let derived: Vec<String> = system.derived().map(ToString::to_string).collect();
    let listed: Vec<Processor> = system.processors().cloned().collect();
    let read = |id: &str| {
        listed
            .iter()
            .any(|processor| processor.inputs().iter().any(|input| input.as_str() == id))
    };
    let point = POINT_INPUTS[random.below(2) as usize];
    let state = STATE_INPUTS[random.below(2) as usize];
    let at = random.between(0, 64);

    match random.below(14) {
        // Recording: into a derived stream, a value of another type, an
        // unknown stream, or a span after a start in one update. Each comes with
        // a valid part, which must not be recorded either.
        0..=3 => {
            let mut update = Update::new();
            update.points(point, [TimePointEvent::new(at, 1_i64)]);
            match random.below(4) {
                0 if !derived.is_empty() => {
                    let id = &derived[random.below(derived.len() as u64) as usize];
                    update.spans(id.as_str(), [span(at, at + 2)]);
                }
                1 => {
                    update.points(TEXT_INPUTS[0], [TimePointEvent::new(at, 2_i64)]);
                }
                2 => {
                    update.points("nowhere", [TimePointEvent::new(at, 2_i64)]);
                }
                _ => {
                    let start = system
                        .intervals(state)
                        .and_then(|timeline| timeline.last())
                        .map_or(at, TimeIntervalEvent::end)
                        .min(i64::MAX - 4);
                    update
                        .starts(state, [start])
                        .spans(state, [span(start + 1, start + 3)]);
                }
            }
            system.update(update).map(drop)
        }
        // A stream over a derived one, or of another shape under an id that
        // is read.
        4 => match derived.first() {
            Some(id) => system
                .insert_stream(id.as_str(), TimeIntervalSequence::new("over"))
                .map(drop),
            None => system.remove_processor("nothing").map(drop),
        },
        5 => {
            let id = [
                POINT_INPUTS[0],
                POINT_INPUTS[1],
                TEXT_INPUTS[0],
                STATE_INPUTS[0],
            ]
            .into_iter()
            .find(|id| read(id));
            match id {
                Some(id) if system.intervals(id).is_some() => system
                    .insert_stream(id, TimePointSequence::<bool>::new(id))
                    .map(drop),
                Some(id) => system
                    .insert_stream(id, TimeIntervalSequence::new(id))
                    .map(drop),
                None => system.relabel("nowhere", "label"),
            }
        }
        // Removing a stream that is read or a derived one, a processor that
        // is not there or whose output is read.
        6 => {
            let id = POINT_INPUTS
                .into_iter()
                .chain(TEXT_INPUTS)
                .chain(STATE_INPUTS)
                .find(|id| read(id));
            match (id, derived.first()) {
                (Some(id), _) => system.remove_stream(id).map(drop),
                (None, Some(id)) => system.remove_stream(id.as_str()).map(drop),
                (None, None) => system.remove_processor("p0").map(drop),
            }
        }
        7 => {
            let reader = listed
                .iter()
                .find(|processor| read(processor.output().as_str()));
            match reader {
                Some(processor) => system.remove_processor(processor.id().as_str()).map(drop),
                None => system.remove_processor("nothing").map(drop),
            }
        }
        // Adding a processor: a taken id, a taken label, a taken output, a
        // missing input, its own output, or a stream of another shape.
        8 => {
            let taken = &listed[random.below(listed.len() as u64) as usize];
            system
                .add_processor(Processor::new(
                    taken.id().as_str(),
                    "fresh",
                    Formula::state(state).shift(0, 1),
                ))
                .map(drop)
        }
        9 => {
            let taken = &listed[random.below(listed.len() as u64) as usize];
            system
                .add_processor(Processor::new("fresh", "fresh", taken.recipe().clone()))
                .map(drop)
        }
        10 => {
            let output = if random.chance(1, 2) || derived.is_empty() {
                state.to_owned()
            } else {
                derived[0].clone()
            };
            system
                .add_processor(Processor::new(
                    "fresh",
                    output.as_str(),
                    Formula::state(state).shift(0, 2),
                ))
                .map(drop)
        }
        11 => system
            .add_processor(Processor::new("fresh", "fresh", Formula::state("nowhere")))
            .map(drop),
        12 => system
            .add_processor(Processor::new(
                "fresh",
                "fresh",
                Formula::state("fresh").or(Formula::state(state)),
            ))
            .map(drop),
        // A timeline formula over points, or relabelling a derived stream.
        _ => match derived.first() {
            Some(id) if random.chance(1, 2) => system.relabel(id.as_str(), "label"),
            _ => system
                .add_processor(Processor::new("fresh", "fresh", Formula::state(point)))
                .map(drop),
        },
    }
}

#[test]
fn every_refusal_leaves_the_system_as_it_was() {
    for_each_seed(property_cases(), |random, seed| {
        let list = processors(random);
        let stream = stream(random);
        let mode = MODES[random.below(2) as usize];
        let mut system = inputs_in(mode);
        for processor in &list {
            system.add_processor(processor.clone()).unwrap();
        }
        for (update, _) in updates(random, &stream) {
            system.update(update).unwrap();
        }
        // Sometimes with an open last span in a timeline.
        if random.chance(1, 3) {
            let state = STATE_INPUTS[random.below(2) as usize];
            let after = system
                .intervals(state)
                .and_then(|timeline| timeline.last())
                .map_or(0, TimeIntervalEvent::end);
            if after < i64::MAX {
                let mut update = Update::new();
                update.starts(state, [after + random.between(0, 4)]);
                system.update(update).unwrap();
            }
        }

        for step in 0..12 {
            let before = system.clone();
            let outcome = invalid_operation(random, &mut system);
            assert!(outcome.is_err(), "seed {seed}, step {step}: accepted");
            assert_eq!(system, before, "seed {seed}, step {step}: {outcome:?}");
        }

        // The system still takes what is valid afterwards.
        let mut valid = Update::new();
        valid.points(
            POINT_INPUTS[0],
            [TimePointEvent::new(stream.horizon, 3_i64)],
        );
        system.update(valid).unwrap();
        let mut streams = empty_streams();
        for id in POINT_INPUTS.iter().chain(&TEXT_INPUTS).chain(&STATE_INPUTS) {
            streams
                .insert_stream(*id, system.get(id).unwrap().clone())
                .unwrap();
        }
        derived_as_from_scratch(&system, &streams);
    });
}
