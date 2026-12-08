// Parked with the processor orchestration of the stream system, until the processing rework.
// Not compiled: Cargo builds only the files directly in `tests/`.

//! A stream system: its mode, streams, one-output processors by id, and
//! derived streams that follow every change.

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;
#[path = "common/time_order.rs"]
mod time_order;
#[path = "common/update.rs"]
mod update;

use chronoloom::processor::Processor;
use chronoloom::stream_system::{DatasetMode, RecordError, StreamSystem, Update, UpdateError};
use chronoloom::{
    Condition, Events, ObservationTime, Formula, IntervalError, Pattern, ProcessError, TimeIntervalSequence,
    TimePointEvent, TimePointSequence,
};

use common::{bounds, for_each_seed, property_cases, span, spans, Random, DOMAIN_START};
use streams::{
    empty_streams, processors, stream, updates, POINT_INPUTS, STATE_INPUTS, TEXT_INPUTS,
};
use time_order::spans_in_time_order;

/// A room: motion events, a door timeline, presence derived from motion, and
/// occupancy derived from presence and the door.
fn room() -> StreamSystem {
    let mut room = StreamSystem::batch();
    room.insert_stream("motion", TimePointSequence::<String>::new("motion"))
        .unwrap();
    room.insert_stream(
        "door",
        TimeIntervalSequence::from_spans("door", vec![span(40, 50)]),
    )
    .unwrap();
    room.add_processor(Processor::new("presence", "presence", presence()))
        .unwrap();
    room.add_processor(Processor::new(
        "occupied",
        "occupied",
        Formula::state("presence").or(Formula::state("door")),
    ))
    .unwrap();
    room
}

fn presence() -> Formula {
    Formula::between(
        Pattern::new("motion", Condition::Equals("start".to_owned())),
        Pattern::new("motion", Condition::Equals("end".to_owned())),
    )
}

fn motion(events: &[(i64, &'static str)]) -> Update {
    let mut update = Update::new();
    update.points(
        "motion",
        events
            .iter()
            .map(|&(timestamp, word)| TimePointEvent::new(timestamp, word.to_owned())),
    );
    update
}

#[test]
fn an_update_reaches_every_processor_that_reads_it_and_no_other() {
    let mut room = room();
    room.insert_stream("light", TimePointSequence::<f64>::new("light"))
        .unwrap();
    room.add_processor(Processor::new(
        "bright",
        "bright",
        Formula::while_matching(Pattern::new("light", Condition::Greater(100.0))),
    ))
    .unwrap();

    let report = room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    assert_eq!(
        report
            .changed()
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["occupied", "presence"]
    );
    assert_eq!(bounds(room.intervals("presence").unwrap()), [(10, 25)]);
    assert_eq!(
        bounds(room.intervals("occupied").unwrap()),
        [(10, 25), (40, 50)]
    );

    // Light reaches only the processor that reads it.
    let mut light = Update::new();
    light.points("light", [TimePointEvent::new(5, 150.0_f64)]);
    let report = room.update(light).unwrap();
    assert_eq!(
        report
            .changed()
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["bright"]
    );
}

#[test]
fn an_update_reaches_a_processor_through_two_levels_of_outputs() {
    let mut room = room();
    room.add_processor(Processor::new(
        "alarm",
        "alarm",
        Formula::state("occupied").and(Formula::state("door")),
    ))
    .unwrap();
    room.insert_stream("light", TimePointSequence::<f64>::new("light"))
        .unwrap();
    room.add_processor(Processor::new(
        "bright",
        "bright",
        Formula::while_matching(Pattern::new("light", Condition::Greater(100.0))),
    ))
    .unwrap();

    // Motion reaches `alarm` only through `presence` and `occupied`.
    let report = room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    let evaluated: Vec<&str> = report.evaluated().iter().map(|id| id.as_str()).collect();
    assert_eq!(evaluated, ["alarm", "occupied", "presence"]);
    assert_eq!(bounds(room.intervals("alarm").unwrap()), [(40, 50)]);
}

#[test]
fn a_processor_that_reads_nothing_that_changed_is_not_evaluated() {
    let mut room = room();
    room.insert_stream("light", TimePointSequence::<f64>::new("light"))
        .unwrap();
    room.add_processor(Processor::new(
        "bright",
        "bright",
        Formula::while_matching(Pattern::new("light", Condition::Greater(100.0))),
    ))
    .unwrap();

    let report = room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    assert!(!report.evaluated().contains("bright"));
    assert!(report.evaluated().contains("presence"));
}

#[test]
fn an_output_id_that_starts_with_another_output_id_is_independent() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "door",
            TimeIntervalSequence::from_spans("door", vec![span(1, 5)]),
        )
        .unwrap();
    system
        .insert_stream(
            "light",
            TimeIntervalSequence::from_spans("light", vec![span(3, 9)]),
        )
        .unwrap();

    system
        .add_processor(Processor::new(
            "presence",
            "presence",
            Formula::state("door"),
        ))
        .unwrap();
    system
        .add_processor(Processor::new(
            "presence/ada",
            "presence/ada",
            Formula::state("light"),
        ))
        .unwrap();
    let ada = system.intervals("presence/ada").cloned();
    assert_eq!(bounds(ada.as_ref().unwrap()), [(3, 9)]);

    system.remove_processor("presence").unwrap();
    assert!(system.get("presence").is_none());
    assert!(system.is_derived("presence/ada"));
    assert_eq!(system.intervals("presence/ada").cloned(), ada);

    system
        .insert_stream(
            "presence/carol",
            TimeIntervalSequence::from_spans("carol", vec![span(2, 4)]),
        )
        .unwrap();
    assert!(!system.is_derived("presence/carol"));
    assert!(system.is_derived("presence/ada"));
}

#[test]
fn streams_and_derived_streams_are_told_apart() {
    let room = room();
    let streams: Vec<&str> = room.streams().map(|id| id.as_str()).collect();
    let derived: Vec<&str> = room.derived().map(|id| id.as_str()).collect();
    assert_eq!(streams, ["door", "motion"]);
    assert_eq!(derived, ["occupied", "presence"]);
    assert!(room.is_derived("presence") && !room.is_derived("motion"));
    assert_eq!(
        room.producer("occupied")
            .map(|processor| processor.output().as_str()),
        Some("occupied")
    );
    let inputs: Vec<&str> = room
        .processors()
        .nth(1)
        .unwrap()
        .inputs()
        .into_iter()
        .map(|id| id.as_str())
        .collect();
    assert_eq!(inputs, ["door", "presence"]);
}

#[test]
fn the_producer_of_a_stream_is_found_by_its_id_alone() {
    let mut room = room();
    let producer_of = |system: &StreamSystem, id: &str| {
        system
            .producer(id)
            .map(|processor| processor.output().as_str().to_owned())
    };

    // A slice and a clone keep who produces what, with no recipe stored on
    // the members.
    let slice = room.slice(0..5);
    assert_eq!(producer_of(&slice, "presence").as_deref(), Some("presence"));
    assert!(slice.is_derived("occupied") && !slice.is_derived("motion"));
    assert_eq!(
        producer_of(&room.clone(), "occupied").as_deref(),
        Some("occupied")
    );

    // What the processor writes follows the processor: removed, the id is
    // neither derived nor produced, and a stream can take it.
    room.remove_processor("occupied").unwrap();
    assert!(!room.contains("occupied"));
    room.insert_stream("occupied", TimeIntervalSequence::new("occupied"))
        .unwrap();
    assert!(!room.is_derived("occupied") && room.producer("occupied").is_none());
}

#[test]
fn a_derived_stream_is_read_only() {
    let mut room = room();
    let before = room.clone();

    let mut into_derived = Update::new();
    into_derived.spans("presence", [span(0, 5)]);
    assert_eq!(
        room.update(into_derived),
        Err(UpdateError::Derived {
            stream: "presence".into()
        })
    );
    assert!(matches!(
        room.insert_stream("occupied", TimeIntervalSequence::new("x")),
        Err(UpdateError::Derived { .. })
    ));
    assert!(matches!(
        room.remove_stream("presence"),
        Err(UpdateError::Derived { .. })
    ));
    assert!(matches!(
        room.relabel("presence", "x"),
        Err(UpdateError::Derived { .. })
    ));
    assert_eq!(room, before);
}

#[test]
fn a_processor_reads_only_what_exists_and_takes_a_free_id() {
    let mut room = room();
    let before = room.clone();

    // Its own output (a cycle), or a stream the system does not hold.
    assert!(matches!(
        room.add_processor(Processor::new("loop", "loop", Formula::state("loop"))),
        Err(UpdateError::Process {
            error: ProcessError::Cycle { .. },
            ..
        })
    ));
    assert!(matches!(
        room.add_processor(Processor::new("later", "later", Formula::state("missing"))),
        Err(UpdateError::Process { .. })
    ));
    // An output id already in use, by a stream or another processor.
    for (taken, read) in [("door", "presence"), ("presence", "door")] {
        assert_eq!(
            room.add_processor(Processor::new("fresh", taken, Formula::state(read))),
            Err(UpdateError::Taken {
                stream: taken.into()
            })
        );
    }
    // A member of another shape than the formula reads.
    assert!(matches!(
        room.add_processor(Processor::new(
            "wrong",
            "wrong",
            Formula::occurs(Pattern::new("door", Condition::<i64>::Any))
        )),
        Err(UpdateError::Process { .. })
    ));
    assert_eq!(room, before);
}

#[test]
fn what_a_processor_reads_cannot_be_removed() {
    let mut room = room();
    let before = room.clone();

    assert_eq!(
        room.remove_stream("motion"),
        Err(UpdateError::Read {
            stream: "motion".into(),
            by: "presence".into()
        })
    );
    assert_eq!(
        room.remove_processor("presence"),
        Err(UpdateError::Read {
            stream: "presence".into(),
            by: "occupied".into()
        })
    );
    assert_eq!(
        room.remove_processor("nothing"),
        Err(UpdateError::UnknownProcessor {
            id: "nothing".into()
        })
    );
    assert_eq!(room, before);

    // Readers first, everything comes apart.
    room.remove_processor("occupied").unwrap();
    room.remove_processor("presence").unwrap();
    assert_eq!(room.derived().count(), 0);
    assert!(room.remove_stream("motion").unwrap().is_some());
}

#[test]
fn processors_are_evaluated_in_read_order_whatever_their_ids() {
    let mut room = StreamSystem::batch();
    room.insert_stream(
        "door",
        TimeIntervalSequence::from_spans("door", vec![span(10, 20)]),
    )
    .unwrap();
    // `b` writes what `a` reads, and `a` writes what `c` reads: by id the
    // order would be `a`, `b`, `c`, but `a` must come after `b`. `d` reads
    // only a stream, so it sorts by id among the processors it is free of.
    room.add_processor(Processor::new("b", "closed", !Formula::state("door")))
        .unwrap();
    room.add_processor(Processor::new("a", "open", !Formula::state("closed")))
        .unwrap();
    room.add_processor(Processor::new(
        "c",
        "both",
        Formula::state("open").and(Formula::state("door")),
    ))
    .unwrap();
    room.add_processor(Processor::new(
        "d",
        "either",
        Formula::state("closed").or(Formula::state("door")),
    ))
    .unwrap();

    let order: Vec<&str> = room
        .processors()
        .map(|processor| processor.id().as_str())
        .collect();
    assert_eq!(order, ["b", "a", "c", "d"]);
    assert_eq!(room.processor("a").unwrap().output().as_str(), "open");

    // A change reaches the whole chain, each reading what came before.
    let mut update = Update::new();
    update.spans("door", [span(30, 40)]);
    let report = room.update(update).unwrap();
    let evaluated: Vec<&str> = report.evaluated().iter().map(|id| id.as_str()).collect();
    assert_eq!(evaluated, ["both", "closed", "either", "open"]);
    assert_eq!(
        bounds(room.intervals("open").unwrap()),
        bounds(room.intervals("door").unwrap())
    );
    assert_eq!(room.intervals("both").unwrap().len(), 2);
}

#[test]
fn a_taken_id_label_or_output_is_refused_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();

    // The id of a processor the system holds, whatever it writes.
    assert_eq!(
        room.add_processor(Processor::new(
            "presence",
            "elsewhere",
            Formula::state("door")
        )),
        Err(UpdateError::ProcessorTaken {
            id: "presence".into()
        })
    );
    // The formula of another processor, under another output: its label.
    assert_eq!(
        room.add_processor(Processor::new("copy", "presence again", presence())),
        Err(UpdateError::LabelTaken {
            label: presence().to_string(),
            by: "presence".into()
        })
    );
    // An output already written, by another id and another formula.
    assert_eq!(
        room.add_processor(Processor::new("other", "occupied", Formula::state("door"))),
        Err(UpdateError::Taken {
            stream: "occupied".into()
        })
    );
    assert_eq!(room, before);
}

#[test]
fn a_derived_stream_is_labelled_with_its_formula() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();

    assert_eq!(
        room.get("presence").unwrap().label(),
        presence().to_string()
    );
    assert_eq!(room.get("occupied").unwrap().label(), "presence ∨ door");
    // A reference to one stream is labelled with the formula too, not the
    // stream's own label, and so are points.
    room.insert_stream(
        "count",
        TimePointSequence::from_events("my count", vec![TimePointEvent::new(1, 3_i64)]),
    )
    .unwrap();
    room.add_processor(Processor::new(
        "door copy",
        "door copy",
        Formula::state("door"),
    ))
    .unwrap();
    room.add_processor(Processor::new(
        "repeats",
        "repeats",
        Events::changes("count"),
    ))
    .unwrap();
    assert_eq!(room.get("door copy").unwrap().label(), "door");
    assert_eq!(
        room.get("repeats").unwrap().label(),
        Events::changes("count").to_string()
    );
    // A derived stream cannot be relabelled.
    assert!(room.relabel("repeats", "other").is_err());
}

#[test]
fn a_processor_is_removed_by_id_unless_its_output_is_read() {
    let mut room = StreamSystem::batch();
    room.insert_stream("door", TimeIntervalSequence::new("door"))
        .unwrap();
    room.add_processor(Processor::new("p1", "closed", !Formula::state("door")))
        .unwrap();
    room.add_processor(Processor::new("p2", "open", !Formula::state("closed")))
        .unwrap();
    let before = room.clone();

    // By output, nothing is found: processors are found by id.
    assert_eq!(
        room.remove_processor("closed"),
        Err(UpdateError::UnknownProcessor {
            id: "closed".into()
        })
    );
    assert_eq!(
        room.remove_processor("p1"),
        Err(UpdateError::Read {
            stream: "closed".into(),
            by: "p2".into()
        })
    );
    assert_eq!(room, before);

    let removed = room.remove_processor("p2").unwrap();
    assert_eq!(removed.id().as_str(), "p2");
    assert!(!room.contains("open") && room.processor("p2").is_none());
    room.remove_processor("p1").unwrap();
    assert_eq!(room.processors().len(), 0);
    assert_eq!(room.stream_ids().count(), 1);
}

#[test]
fn removing_a_processor_frees_its_id_and_its_label() {
    let mut room = StreamSystem::batch();
    room.insert_stream("door", TimeIntervalSequence::new("door"))
        .unwrap();
    room.add_processor(Processor::new("p1", "closed", !Formula::state("door")))
        .unwrap();
    room.add_processor(Processor::new("p2", "open", !Formula::state("closed")))
        .unwrap();
    room.remove_processor("p2").unwrap();

    // The formula of `p2`, under another id and output.
    room.add_processor(Processor::new(
        "p3",
        "open again",
        !Formula::state("closed"),
    ))
    .unwrap();
    // The id `p2`, for another formula and output.
    room.add_processor(Processor::new("p2", "door copy", Formula::state("door")))
        .unwrap();
    let ids: Vec<&str> = room
        .processors()
        .map(|processor| processor.id().as_str())
        .collect();
    assert_eq!(ids, ["p1", "p2", "p3"]);
}

#[test]
fn a_change_a_processor_cannot_follow_changes_nothing() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    let before = room.clone();

    // Motion as a timeline: presence reads points, so the change is refused.
    let replaced = room.insert_stream("motion", TimeIntervalSequence::new("motion"));
    assert!(matches!(
        replaced,
        Err(UpdateError::Process { processor, .. }) if processor.as_str() == "presence"
    ));
    // A point of another value type is refused by the recording itself.
    let mut wrong = Update::new();
    wrong.points("motion", [TimePointEvent::new(30, 1_i64)]);
    assert!(matches!(room.update(wrong), Err(UpdateError::Record(_))));
    assert_eq!(room, before);
}

#[test]
fn a_processor_reading_only_an_unchanged_output_is_not_evaluated() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();

    // A word that is neither start nor end reaches `presence` and changes nothing.
    let report = room.update(motion(&[(30, "noise")])).unwrap();
    assert!(report.evaluated().contains("presence"));
    assert!(!report.changed().contains("presence"));
    // `occupied` reads `presence`, which came out unchanged: it does not run.
    assert!(!report.evaluated().contains("occupied"));
    assert!(!report.changed().contains("occupied"));
    assert_eq!(bounds(room.intervals("presence").unwrap()), [(10, 25)]);
}

#[test]
fn a_changed_output_still_reaches_its_readers() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();

    let report = room.update(motion(&[(40, "start"), (50, "end")])).unwrap();
    assert!(report.changed().contains("presence"));
    assert!(report.evaluated().contains("occupied"));
}

#[test]
fn a_slice_cuts_the_derived_streams_of_the_whole_system() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();

    // The start at 10 lies before the window: presence still holds from 20.
    let window = room.slice(20..45);
    assert_eq!(bounds(window.intervals("presence").unwrap()), [(20, 25)]);
    assert_eq!(
        bounds(window.intervals("occupied").unwrap()),
        [(20, 25), (40, 45)]
    );
    assert!(window.processors().eq(room.processors()));
}

#[test]
fn derived_streams_always_equal_the_processors_run_from_scratch() {
    for_each_seed(property_cases(), |random, _| {
        let list = processors(random);
        let stream = stream(random);

        let mut system = StreamSystem::batch();
        let mut oracle = empty_streams();
        for id in POINT_INPUTS.iter().chain(&TEXT_INPUTS).chain(&STATE_INPUTS) {
            let sequence = oracle.get(id).expect("filled above").clone();
            system.insert_stream(*id, sequence).unwrap();
        }
        for processor in &list {
            system.add_processor(processor.clone()).unwrap();
        }

        for (update, for_oracle) in updates(random, &stream) {
            let previous = system.clone();
            oracle.update(for_oracle).unwrap();
            let report = system.update(update).unwrap();

            // From scratch: every processor added to the streams as they are.
            let expected = update::run(&oracle, &list).unwrap();
            let derived: Vec<&str> = system.derived().map(|id| id.as_str()).collect();
            let wanted: Vec<&str> = expected.derived().map(|id| id.as_str()).collect();
            assert_eq!(derived, wanted);
            for id in expected.derived() {
                assert_eq!(system.get(id.as_str()), expected.get(id.as_str()), "{id}");
                let moved = previous.get(id.as_str()) != expected.get(id.as_str());
                assert_eq!(report.changed().contains(id), moved, "{id}");
            }
        }

        // Narrowing every stream to the window the stream was observed over
        // evaluates every processor again, as a run from scratch would.
        if stream.from < stream.horizon {
            let window = ObservationTime::new(stream.from, stream.horizon).unwrap();
            let previous = system.clone();
            let report = system.observe(&window).unwrap();
            oracle.observe(&window).unwrap();
            // The report names exactly the derived streams the narrowing changed.
            for id in system.derived() {
                let moved = previous.get(id.as_str()) != system.get(id.as_str());
                assert_eq!(report.changed().contains(id), moved, "{id}");
            }
            // Narrowed again to the same window, every processor is evaluated
            // and nothing changes.
            let again = system.observe(&window).unwrap();
            assert!(again.changed().is_empty());
            assert!(again.evaluated().iter().eq(system.derived()));
            let expected = update::run(&oracle, &list).unwrap();
            for id in expected.derived() {
                assert_eq!(system.get(id.as_str()), expected.get(id.as_str()), "{id}");
            }
        }
    });
}

/// The timestamps of the points of `id`.
fn instants(system: &StreamSystem, id: &str) -> Vec<i64> {
    system
        .points::<String>(id)
        .unwrap()
        .iter()
        .map(|event| event.timestamp())
        .collect()
}

#[test]
fn a_processor_reading_its_own_output_is_a_cycle_and_changes_nothing() {
    let mut room = room();
    let untouched = room.clone();
    let cycle = |id: &str| UpdateError::Process {
        processor: id.into(),
        error: ProcessError::Cycle {
            streams: vec![id.into()],
        },
    };

    // Over a recorded stream, over a derived stream, and over an id nothing
    // holds: a stream is never rewritten in place.
    let motion = Processor::new(
        "motion",
        "motion",
        Events::Matching(Pattern::new(
            "motion",
            Condition::NotEquals("noise".to_owned()),
        )),
    );
    assert_eq!(room.add_processor(motion.clone()), Err(cycle("motion")));
    assert_eq!(
        room.add_processor(Processor::new(
            "presence",
            "presence",
            !Formula::state("presence")
        )),
        Err(cycle("presence"))
    );
    assert_eq!(
        room.add_processor(Processor::new("fresh", "fresh", !Formula::state("fresh"))),
        Err(cycle("fresh"))
    );
    assert_eq!(room, untouched);

    // Without a system, it is a cycle too.
    assert_eq!(
        motion.check(),
        Err(ProcessError::Cycle {
            streams: vec!["motion".into()]
        })
    );
    assert_eq!(
        motion.evaluate(&room),
        Err(ProcessError::Cycle {
            streams: vec!["motion".into()]
        })
    );
}

#[test]
fn cleaning_writes_a_new_derived_stream_and_leaves_the_recorded_one_untouched() {
    let mut room = StreamSystem::batch();
    room.insert_stream("motion", TimePointSequence::<String>::new("motion"))
        .unwrap();
    room.add_processor(Processor::new(
        "motion.clean",
        "motion.clean",
        Events::Matching(Pattern::new(
            "motion",
            Condition::NotEquals("noise".to_owned()),
        )),
    ))
    .unwrap();
    room.add_processor(Processor::new(
        "presence",
        "presence",
        Formula::between(
            Pattern::new("motion.clean", Condition::Equals("start".to_owned())),
            Pattern::new("motion.clean", Condition::Equals("end".to_owned())),
        ),
    ))
    .unwrap();

    let report = room
        .update(motion(&[
            (10, "start"),
            (12, "noise"),
            (25, "end"),
            (30, "noise"),
        ]))
        .unwrap();
    assert!(report.changed().contains("motion.clean") && report.changed().contains("presence"));
    assert_eq!(instants(&room, "motion"), [10, 12, 25, 30]);
    assert_eq!(instants(&room, "motion.clean"), [10, 25]);
    assert!(!room.is_derived("motion") && room.is_derived("motion.clean"));
    assert_eq!(room.intervals("presence").unwrap()[0].bounds(), (10, 25));

    // Only noise: the clean stream, and so presence, do not change.
    let report = room.update(motion(&[(40, "noise")])).unwrap();
    assert!(report.changed().is_empty());
    assert_eq!(instants(&room, "motion").len(), 5);

    // More motion: the reader of the clean stream follows.
    room.update(motion(&[(50, "start"), (60, "end")])).unwrap();
    assert_eq!(instants(&room, "motion.clean"), [10, 25, 50, 60]);
    assert_eq!(room.intervals("presence").unwrap().len(), 2);

    // The cleaning processor cannot write into the recorded stream.
    assert!(matches!(
        room.add_processor(Processor::new(
            "motion",
            "motion",
            Formula::state("presence")
        )),
        Err(UpdateError::Taken { .. })
    ));

    // Replacing the stream brings the clean stream and its reader up to date.
    room.insert_stream(
        "motion",
        TimePointSequence::from_events(
            "motion",
            vec![
                TimePointEvent::new(5, "noise".to_owned()),
                TimePointEvent::new(7, "start".to_owned()),
                TimePointEvent::new(9, "end".to_owned()),
            ],
        ),
    )
    .unwrap();
    assert_eq!(instants(&room, "motion"), [5, 7, 9]);
    assert_eq!(instants(&room, "motion.clean"), [7, 9]);
    let spans: Vec<(i64, i64)> = room
        .intervals("presence")
        .unwrap()
        .iter()
        .map(|span| span.bounds())
        .collect();
    assert_eq!(spans, [(7, 9)]);
}

#[test]
fn a_cleaning_processor_goes_only_once_nothing_reads_it() {
    let mut room = StreamSystem::batch();
    room.insert_stream("motion", TimePointSequence::<String>::new("motion"))
        .unwrap();
    room.add_processor(Processor::new(
        "motion.clean",
        "motion.clean",
        Events::Matching(Pattern::new(
            "motion",
            Condition::NotEquals("noise".to_owned()),
        )),
    ))
    .unwrap();
    room.add_processor(Processor::new(
        "presence",
        "presence",
        Formula::between(
            Pattern::new("motion.clean", Condition::Equals("start".to_owned())),
            Pattern::new("motion.clean", Condition::Equals("end".to_owned())),
        ),
    ))
    .unwrap();
    room.update(motion(&[(10, "start"), (12, "noise"), (25, "end")]))
        .unwrap();
    let recorded = room.get("motion").cloned();

    // Its reader holds it in place, and nothing changes.
    let before = room.clone();
    assert_eq!(
        room.remove_processor("motion.clean"),
        Err(UpdateError::Read {
            stream: "motion.clean".into(),
            by: "presence".into(),
        })
    );
    assert_eq!(room, before);

    // Reader first, then the cleaner: the derived streams go, the recorded
    // stream stays as it was recorded.
    room.remove_processor("presence").unwrap();
    room.remove_processor("motion.clean").unwrap();
    assert!(!room.contains("motion.clean") && !room.contains("presence"));
    assert_eq!(room.processors().len(), 0);
    assert_eq!(room.get("motion").cloned(), recorded);
    assert_eq!(instants(&room, "motion"), [10, 12, 25]);
}

// Starts and ends

/// A system holding one empty timeline, `up`.
/// What the `up` timeline of [`up_system`] is observed over: one span holding
/// every input, so that a start is known up to its end, and starting then
/// ending gives the observation time inserting the span gives.
fn up_observation_time() -> ObservationTime {
    ObservationTime::new(i64::MIN, 100).unwrap()
}

fn up_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::new("up").with_observation_time(up_observation_time()),
        )
        .unwrap();
    system
}

#[test]
fn a_processor_follows_a_timeline_fed_by_starts_and_ends() {
    // Observed over one span, a start is known up to its end.
    let mut room = room();
    room.observe(&up_observation_time()).unwrap();
    room.insert_stream(
        "lamp",
        TimeIntervalSequence::new("lamp").with_observation_time(up_observation_time()),
    )
    .unwrap();
    room.add_processor(Processor::new(
        "lit door",
        "lit door",
        Formula::state("lamp").and(Formula::state("door")),
    ))
    .unwrap();

    let mut on = Update::new();
    on.starts("door", [60]).starts("lamp", [45]);
    room.update(on).unwrap();
    let occupied = room.intervals("occupied").unwrap();
    assert_eq!(bounds(occupied), [(40, 50), (60, 100)]);
    // Ongoing while `door` is: open from its start.
    assert!(room.intervals("door").unwrap().is_open());
    assert_eq!(occupied.open_start(), Some(60));
    let lit_door = room.intervals("lit door").unwrap();
    assert_eq!(bounds(lit_door), [(45, 50), (60, 100)]);
    // Both open, so ongoing from the later start.
    assert_eq!(lit_door.open_start(), Some(60));

    let mut off = Update::new();
    off.ends("door", [70]);
    room.update(off).unwrap();
    assert_eq!(
        bounds(room.intervals("occupied").unwrap()),
        [(40, 50), (60, 70)]
    );
    assert_eq!(
        bounds(room.intervals("lit door").unwrap()),
        [(45, 50), (60, 70)]
    );
    // `door` ended, so nothing derived from it is ongoing; `lamp` alone keeps
    // nothing ongoing in an intersection.
    assert!(!room.intervals("occupied").unwrap().is_open());
    assert!(!room.intervals("lit door").unwrap().is_open());
}

/// One input for a timeline, as the test pushes and replays it.
#[derive(Debug, Clone, Copy)]
enum Input {
    Span(i64, i64),
    Start(i64),
    End(i64),
}

impl Input {
    /// The time order recording applies: by instant, an end before a span
    /// before a start at one instant.
    fn order(self) -> (i64, u8) {
        match self {
            Self::End(at) => (at, 0),
            Self::Span(start, _) => (start, 1),
            Self::Start(at) => (at, 2),
        }
    }

    /// The order the inputs become known in: a start or an end at its
    /// instant, a span at its end, and at one instant a span before an end
    /// before a start.
    fn arrival(self) -> (i64, u8) {
        match self {
            Self::Span(_, end) => (end, 0),
            Self::End(at) => (at, 1),
            Self::Start(at) => (at, 2),
        }
    }

    fn apply(self, timeline: &mut TimeIntervalSequence) -> Result<(), IntervalError> {
        match self {
            Self::Span(start, end) => timeline.insert(span(start, end)),
            Self::Start(at) => timeline.start_at(at),
            Self::End(at) => timeline.end_at(at),
        }
    }
}

#[test]
fn set_mode_changes_the_mode_and_nothing_else() {
    let mut room = room();
    room.update(motion(&[(10, "start"), (25, "end")])).unwrap();
    let before = room.clone();

    room.set_mode(DatasetMode::Live);
    assert_eq!(room.mode(), DatasetMode::Live);
    assert_ne!(room, before);
    assert!(room.stream_ids().eq(before.stream_ids()));
    for id in before.stream_ids() {
        assert_eq!(room.get(id.as_str()), before.get(id.as_str()), "{id}");
    }
    assert!(room.processors().eq(before.processors()));

    room.set_mode(DatasetMode::Batch);
    assert_eq!(room, before);

    // The mode is kept by a slice.
    room.set_mode(DatasetMode::Live);
    assert_eq!(room.slice(0..20).mode(), DatasetMode::Live);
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
fn a_live_system_answers_every_operation_as_a_batch_one() {
    for_each_seed(property_cases(), |random, _| {
        let list = processors(random);
        let stream = stream(random);
        let (mut live, mut batch) = (StreamSystem::live(), StreamSystem::batch());

        let inputs = empty_streams();
        let ids: Vec<&str> = inputs.stream_ids().map(|id| id.as_str()).collect();
        for id in &ids {
            let sequence = inputs.get(id).unwrap();
            alike(&mut live, &mut batch, |system| {
                system.insert_stream(*id, sequence.clone())
            });
        }
        for processor in &list {
            alike(&mut live, &mut batch, |system| {
                system.add_processor(processor.clone())
            });
            // Added twice: refused alike.
            alike(&mut live, &mut batch, |system| {
                system.add_processor(processor.clone())
            });
        }
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(live.update(for_live), batch.update(for_batch));
            agree(&live, &batch);
        }
        // A refused update, into a derived stream.
        let into_derived = || {
            let mut update = Update::new();
            update.spans(list[0].output().as_str(), [span(0, 5)]);
            update
        };
        assert_eq!(live.update(into_derived()), batch.update(into_derived()));
        agree(&live, &batch);

        alike(&mut live, &mut batch, |system| {
            system.relabel(ids[0], "renamed")
        });
        alike(&mut live, &mut batch, |system| {
            system.relabel(list[0].output().as_str(), "renamed")
        });
        if stream.from < stream.horizon {
            let window = ObservationTime::new(stream.from, stream.horizon).unwrap();
            alike(&mut live, &mut batch, |system| system.observe(&window));
        }
        // Refused while read, then taken out once nothing reads them.
        for id in &ids {
            alike(&mut live, &mut batch, |system| system.remove_stream(id));
        }
        for processor in list.iter().rev() {
            alike(&mut live, &mut batch, |system| {
                system.remove_processor(processor.id().as_str())
            });
        }
        alike(&mut live, &mut batch, |system| {
            system.remove_processor("nothing")
        });
        for id in &ids {
            alike(&mut live, &mut batch, |system| system.remove_stream(id));
        }
        assert!(live.is_empty() && batch.is_empty());
    });
}
