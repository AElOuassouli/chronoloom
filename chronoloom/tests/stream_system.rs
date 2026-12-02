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
    Condition, Events, Extent, Formula, IntervalError, Pattern, ProcessError, TimeIntervalSequence,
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
            let window = Extent::from_spans(vec![span(stream.from, stream.horizon)]);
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
/// What the `up` timeline of [`up_system`] is observed over: one run holding
/// every input, so that a start is known up to its end, and starting then
/// ending gives the extent inserting the span gives.
fn up_extent() -> Extent {
    Extent::from_spans(vec![span(i64::MIN, 100)])
}

fn up_system() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::new("up").with_observed(up_extent()),
        )
        .unwrap();
    system
}

#[test]
fn starts_and_ends_give_the_timeline_of_the_same_spans_however_the_updates_are_cut() {
    for_each_seed(property_cases(), |random, _| {
        // In time order, some starting where the span before ends: that start
        // re-opens it.
        let pieces = spans_in_time_order(random, 8);
        let leave_open = !pieces.is_empty() && random.chance(1, 2);
        let closed = if leave_open {
            &pieces[..pieces.len() - 1]
        } else {
            &pieces[..]
        };
        let open = leave_open.then(|| pieces[pieces.len() - 1].0);

        // By starts and ends: the flat list of every start and end in time
        // order, cut at random positions, so an update may end between a start
        // and its end, leaving the span open until a later one. While a span is
        // open, sometimes a whole span arrives late, inside the gap before it.
        let mut inputs = Vec::new();
        let mut late = Vec::new();
        let mut previous_end = DOMAIN_START - 4;
        for (index, &(start, end)) in pieces.iter().enumerate() {
            inputs.push(Input::Start(start));
            if previous_end < start && random.chance(1, 3) {
                let late_start = random.between(previous_end, start);
                let late_end = random.between(late_start + 1, start + 1);
                inputs.push(Input::Span(late_start, late_end));
                late.push((late_start, late_end));
            }
            if !(leave_open && index + 1 == pieces.len()) {
                inputs.push(Input::End(end));
            }
            previous_end = end;
        }
        let recorded: Vec<_> = closed
            .iter()
            .chain(&late)
            .map(|&(start, end)| span(start, end))
            .collect();

        let mut expected =
            TimeIntervalSequence::from_spans("up", recorded.clone()).with_observed(up_extent());
        if let Some(start) = open {
            expected.start_at(start).unwrap();
        }

        // By spans, in one update, then the open span's start.
        let mut by_spans = up_system();
        let mut update = Update::new();
        update.spans("up", recorded);
        update.starts("up", open);
        by_spans.update(update).unwrap();
        let edges = |inputs: &[Input]| {
            // Within an update, ends are pushed before starts: recording puts
            // them back in time order.
            let mut update = Update::new();
            for input in inputs {
                if let Input::End(at) = *input {
                    update.ends("up", [at]);
                }
            }
            for input in inputs {
                match *input {
                    Input::Start(at) => {
                        update.starts("up", [at]);
                    }
                    Input::Span(start, end) => {
                        update.spans("up", [span(start, end)]);
                    }
                    Input::End(_) => {}
                }
            }
            update
        };
        let mut by_edges = up_system();
        let mut sequence = TimeIntervalSequence::new("up").with_observed(up_extent());
        let mut rest = inputs.as_slice();
        while !rest.is_empty() {
            let cut = 1 + random.below(rest.len() as u64) as usize;
            let (piece, after) = rest.split_at(cut);
            rest = after;
            by_edges.update(edges(piece)).unwrap();
            for input in piece {
                input.apply(&mut sequence).unwrap();
            }
            // Between updates, the timeline is what the inputs so far make.
            assert_eq!(by_edges.intervals("up"), Some(&sequence));
        }

        // Not cut at all.
        let mut by_one_update = up_system();
        by_one_update.update(edges(&inputs)).unwrap();

        assert_eq!(by_edges.intervals("up"), Some(&expected));
        assert_eq!(by_spans.intervals("up"), Some(&expected));
        assert_eq!(by_one_update.intervals("up"), Some(&expected));
        assert_eq!(sequence, expected);

        // One end more, at or before the last start or end: the update holding
        // every input refuses it, and so does an update of its own after them,
        // even inside a span a start re-opened.
        let last = open.or(pieces.last().map(|&(_, end)| end)).unwrap_or(0);
        let early = random.between(-4, last + 1);
        let mut with_early = inputs.clone();
        with_early.push(Input::End(early));
        let mut refusing = up_system();
        assert!(refusing.update(edges(&with_early)).is_err());
        assert_eq!(refusing, up_system());

        let before = by_edges.clone();
        assert!(by_edges.update(edges(&[Input::End(early)])).is_err());
        assert_eq!(by_edges, before);
        assert_eq!(
            sequence.end_at(early),
            Err(IntervalError::NoOpenSpan { end: early })
        );
    });
}

#[test]
fn a_span_reaching_across_a_start_is_refused_however_the_updates_are_cut() {
    for (start, end) in [(5, 15), (10, 15)] {
        let refusal = UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::StartBeforeLastEnd { end, start: 10 },
        });

        // The start in an earlier update.
        let mut cut = up_system();
        let mut update = Update::new();
        update.starts("up", [10]);
        cut.update(update).unwrap();
        let before = cut.clone();
        let mut update = Update::new();
        update.spans("up", [span(start, end)]);
        assert_eq!(cut.update(update).unwrap_err(), refusal);
        assert_eq!(cut, before);

        // In one update with the start.
        let mut whole = up_system();
        let mut update = Update::new();
        update.starts("up", [10]).spans("up", [span(start, end)]);
        assert_eq!(whole.update(update).unwrap_err(), refusal);
        assert_eq!(whole, up_system());
    }
}

/// Pins a known difference: a span starting inside a span that a start and an
/// end closed is refused in the update holding them, where it comes while the
/// span is open, but accepted in a later update.
#[test]
fn a_span_inside_a_closed_span_is_accepted_only_after_its_end() {
    let mut cut = up_system();
    let mut update = Update::new();
    update.starts("up", [0]).ends("up", [10]);
    cut.update(update).unwrap();
    let mut update = Update::new();
    update.spans("up", [span(5, 15)]);
    cut.update(update).unwrap();
    assert_eq!(bounds(cut.intervals("up").unwrap()), [(0, 15)]);

    let mut whole = up_system();
    let mut update = Update::new();
    update
        .starts("up", [0])
        .ends("up", [10])
        .spans("up", [span(5, 15)]);
    assert_eq!(
        whole.update(update).unwrap_err(),
        UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::AfterOpenSpan { open: 0, start: 5 },
        })
    );
    assert_eq!(whole, up_system());
}

#[test]
fn spans_around_a_start_give_the_same_result_however_the_update_is_cut() {
    for_each_seed(property_cases(), |random, _| {
        // Starts and ends in time order, the last start left open two times in
        // three.
        let pieces = spans_in_time_order(random, 6);
        let leave_open = !pieces.is_empty() && random.chance(2, 3);
        let closed = if leave_open {
            &pieces[..pieces.len() - 1]
        } else {
            &pieces[..]
        };
        let open = leave_open.then(|| pieces[pieces.len() - 1].0);
        let mut inputs = Vec::new();
        for &(start, end) in closed {
            inputs.push(Input::Start(start));
            inputs.push(Input::End(end));
        }
        inputs.extend(open.map(Input::Start));

        // Whole spans after the last closed one, ending before the open
        // instant, at it, across it or starting at or after it.
        let last_end = closed.last().map_or(DOMAIN_START - 4, |&(_, end)| end);
        let horizon = open.unwrap_or(last_end + 10) + 10;
        let count = random.below(4);
        let mut refused = 0;
        for _ in 0..count {
            let start = random.between(last_end, horizon);
            let end = random.between(start + 1, horizon + 10);
            inputs.push(Input::Span(start, end));
            if open.is_some_and(|open| end > open) {
                refused += 1;
            }
        }

        // In the order they become known, cut at random positions.
        inputs.sort_by_key(|input| input.arrival());
        let update_of = |inputs: &[Input]| {
            let mut update = Update::new();
            for input in inputs {
                match *input {
                    Input::Span(start, end) => update.spans("up", [span(start, end)]),
                    Input::Start(at) => update.starts("up", [at]),
                    Input::End(at) => update.ends("up", [at]),
                };
            }
            update
        };
        let mut whole = up_system();
        let whole_result = whole.update(update_of(&inputs)).map(|_| ());

        let mut cut = up_system();
        let mut cut_result = Ok(());
        let mut rest = inputs.as_slice();
        while cut_result.is_ok() && !rest.is_empty() {
            let at = 1 + random.below(rest.len() as u64) as usize;
            let (piece, after) = rest.split_at(at);
            rest = after;
            cut_result = cut.update(update_of(piece)).map(|_| ());
        }

        match whole_result {
            Ok(()) => {
                assert_eq!(cut_result, Ok(()), "{inputs:?}");
                assert_eq!(cut, whole, "{inputs:?}");
            }
            Err(error) => {
                assert_eq!(whole, up_system());
                let cut_error = cut_result.expect_err("the cut updates should be refused too");
                // One span refused: both cuts name it alike.
                if refused == 1 {
                    assert_eq!(cut_error, error, "{inputs:?}");
                }
            }
        }
    });
}

#[test]
fn an_end_before_the_instant_a_span_was_re_opened_is_refused_however_the_updates_are_cut() {
    let refusal = IntervalError::NoOpenSpan { end: 15 };
    let refused = |error: UpdateError| match error {
        UpdateError::Record(RecordError::Timeline { error, .. }) => error,
        other => panic!("not a refusal of the timeline: {other:?}"),
    };

    // In one update.
    let mut system = up_system();
    let mut update = Update::new();
    update
        .spans("up", [span(10, 20)])
        .starts("up", [20])
        .ends("up", [15]);
    assert_eq!(refused(system.update(update).unwrap_err()), refusal);
    assert_eq!(system, up_system());

    // Cut after the start: `[10, 20)` was recorded before the span re-opened.
    let mut update = Update::new();
    update.spans("up", [span(10, 20)]).starts("up", [20]);
    system.update(update).unwrap();
    let before = system.clone();
    for end in [15, 20] {
        let mut update = Update::new();
        update.ends("up", [end]);
        assert_eq!(
            refused(system.update(update).unwrap_err()),
            IntervalError::NoOpenSpan { end }
        );
        assert_eq!(system, before);
    }

    // An end after it closes the re-opened span.
    let mut update = Update::new();
    update.ends("up", [25]);
    system.update(update).unwrap();
    assert_eq!(bounds(system.intervals("up").unwrap()), [(10, 25)]);
}

#[test]
fn an_update_mixing_spans_starts_and_ends_records_them_in_time_order() {
    let mut system = up_system();
    let mut update = Update::new();
    update
        .starts("up", [50, 10])
        .ends("up", [30, 10])
        .spans("up", [span(35, 40)])
        .starts("up", [0]);
    assert_eq!(update.len(), 6);
    system.update(update).unwrap();

    // An end and a start at 10 re-open the span, so it runs from 0 to 30.
    let up = system.intervals("up").unwrap();
    assert_eq!(bounds(up), [(0, 30), (35, 40), (50, 100)]);
    assert_eq!(up.open_start(), Some(50));

    // A later update ends the open span, and a span starting where it ends
    // follows it.
    let mut update = Update::new();
    update.spans("up", [span(60, 70)]).ends("up", [60]);
    system.update(update).unwrap();
    assert_eq!(
        bounds(system.intervals("up").unwrap()),
        [(0, 30), (35, 40), (50, 70)]
    );
}

#[test]
fn a_refused_start_or_end_records_nothing() {
    let mut system = up_system();
    system
        .insert_stream("count", TimePointSequence::<i64>::new("count"))
        .unwrap();
    let mut opened = Update::new();
    opened.spans("up", [span(0, 5)]).starts("up", [10]);
    system.update(opened).unwrap();
    let before = system.clone();

    let refused = |fill: &dyn Fn(&mut Update)| {
        let mut system = before.clone();
        let mut update = Update::new();
        update.points("count", [TimePointEvent::new(1, 3_i64)]);
        fill(&mut update);
        let error = system.update(update).unwrap_err();
        assert_eq!(system, before);
        match error {
            UpdateError::Record(RecordError::Timeline { stream: id, error }) => {
                assert_eq!(id, "up");
                error
            }
            other => panic!("not a refusal of the timeline: {other:?}"),
        }
    };

    assert_eq!(
        refused(&|update| {
            update.starts("up", [12]);
        }),
        IntervalError::AfterOpenSpan {
            open: 10,
            start: 12
        }
    );
    assert_eq!(
        refused(&|update| {
            update.ends("up", [10]);
        }),
        IntervalError::NoOpenSpan { end: 10 }
    );
    assert_eq!(
        refused(&|update| {
            update.ends("up", [20, 30]);
        }),
        IntervalError::NoOpenSpan { end: 30 }
    );
    assert_eq!(
        refused(&|update| {
            update
                .starts("up", [28])
                .ends("up", [20])
                .spans("up", [span(25, 30)]);
        }),
        IntervalError::StartBeforeLastEnd { end: 30, start: 28 }
    );
    assert_eq!(
        refused(&|update| {
            update.spans("up", [span(12, 14)]);
        }),
        IntervalError::AfterOpenSpan {
            open: 10,
            start: 12
        }
    );
    // Inputs reaching back before the open span are checked in time order
    // too: the end at 3 comes before the start of the open span, when no span
    // is open yet.
    assert_eq!(
        refused(&|update| {
            update
                .ends("up", [20])
                .spans("up", [span(1, 2)])
                .ends("up", [3]);
        }),
        IntervalError::NoOpenSpan { end: 3 }
    );
}

#[test]
fn a_refused_start_or_end_names_the_timeline_and_the_instant() {
    let error = RecordError::Timeline {
        stream: "up".to_owned(),
        error: IntervalError::NoOpenSpan { end: 3 },
    };
    assert_eq!(
        error.to_string(),
        "the timeline for `up` refused: no span is open to end at (3)"
    );
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn a_processor_follows_a_timeline_fed_by_starts_and_ends() {
    // Observed over one run, a start is known up to its end.
    let mut room = room();
    room.observe(&up_extent()).unwrap();
    room.insert_stream(
        "lamp",
        TimeIntervalSequence::new("lamp").with_observed(up_extent()),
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

#[test]
fn a_span_between_a_start_and_its_end_in_one_update_is_refused() {
    let mut system = up_system();
    let before = system.clone();

    let mut update = Update::new();
    update
        .starts("up", [0])
        .ends("up", [20])
        .spans("up", [span(5, 8)]);
    assert_eq!(
        system.update(update),
        Err(UpdateError::Record(RecordError::Timeline {
            stream: "up".into(),
            error: IntervalError::AfterOpenSpan { open: 0, start: 5 },
        }))
    );
    assert_eq!(system, before);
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
fn an_update_of_a_timeline_is_accepted_exactly_when_its_inputs_apply_in_time_order() {
    for_each_seed(property_cases(), |random, _| {
        let mut up = TimeIntervalSequence::from_spans("up", spans(random, 6))
            .with_observed(common::extent(random));
        if random.chance(1, 3) {
            let after = up.last().map_or(0, |last| last.end());
            up.start_at(after + random.between(0, 4)).unwrap();
        }
        let mut system = StreamSystem::batch();
        system.insert_stream("up", up.clone()).unwrap();
        let before = system.clone();

        let instant = |random: &mut Random| random.between(-2, 66);
        let inputs: Vec<Input> = (0..random.below(6))
            .map(|_| match random.below(3) {
                0 => {
                    let start = instant(random);
                    Input::Span(start, start + random.between(1, 10))
                }
                1 => Input::Start(instant(random)),
                _ => Input::End(instant(random)),
            })
            .collect();

        let mut update = Update::new();
        for input in &inputs {
            match *input {
                Input::Span(start, end) => update.spans("up", [span(start, end)]),
                Input::Start(at) => update.starts("up", [at]),
                Input::End(at) => update.ends("up", [at]),
            };
        }

        let mut ordered = inputs.clone();
        ordered.sort_by_key(|input| input.order());
        let mut oracle = up;
        let expected = ordered
            .iter()
            .try_for_each(|input| input.apply(&mut oracle));

        match (system.update(update), expected) {
            (Ok(_), Ok(())) => assert_eq!(system.intervals("up"), Some(&oracle)),
            (Err(error), Err(first)) => {
                assert_eq!(
                    error,
                    UpdateError::Record(RecordError::Timeline {
                        stream: "up".into(),
                        error: first,
                    })
                );
                assert_eq!(system, before);
            }
            (got, expected) => panic!("{inputs:?}: recorded {got:?}, expected {expected:?}"),
        }
    });
}

#[test]
fn a_system_starts_in_the_mode_it_is_made_in() {
    assert_eq!(StreamSystem::batch().mode(), DatasetMode::Batch);
    assert_eq!(StreamSystem::live().mode(), DatasetMode::Live);
    assert_eq!(StreamSystem::new(), StreamSystem::batch());
    assert_eq!(StreamSystem::default(), StreamSystem::batch());
    assert_eq!(DatasetMode::default(), DatasetMode::Batch);
    assert_ne!(StreamSystem::live(), StreamSystem::batch());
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
            let window = Extent::from_spans(vec![span(stream.from, stream.horizon)]);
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

#[test]
fn an_end_in_a_later_update_is_checked_on_a_copy_of_the_open_span() {
    let mut system = up_system();
    let mut direct = TimeIntervalSequence::new("up").with_observed(up_extent());

    let mut start = Update::new();
    start.starts("up", [10]);
    system.update(start).unwrap();
    direct.start_at(10).unwrap();
    assert_eq!(bounds(system.intervals("up").unwrap()), [(10, 100)]);
    assert_eq!(system.intervals("up"), Some(&direct));

    let mut early = Update::new();
    early.spans("up", [span(2, 4)]);
    system.update(early).unwrap();
    direct.insert(span(2, 4)).unwrap();

    // An end alone is checked on a copy of the spans ending at or after 50:
    // only the open span, with its open start 10 copied onto it.
    let mut end = Update::new();
    end.ends("up", [50]);
    system.update(end).unwrap();
    direct.end_at(50).unwrap();
    assert_eq!(system.intervals("up"), Some(&direct));
    assert_eq!(bounds(&direct), [(2, 4), (10, 50)]);
    assert!(!direct.is_open());
}

#[test]
fn a_start_past_a_bounded_extent_is_accepted_and_grows_it_by_its_instant() {
    let bounded = Extent::from_spans(vec![span(0, 20)]);
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "up",
            TimeIntervalSequence::new("up").with_observed(bounded.clone()),
        )
        .unwrap();
    let mut direct = TimeIntervalSequence::new("up").with_observed(bounded);

    let mut update = Update::new();
    update.spans("up", [span(5, 8)]).starts("up", [100]);
    system.update(update).unwrap();
    direct.insert(span(5, 8)).unwrap();
    direct.start_at(100).unwrap();

    let up = system.intervals("up").unwrap();
    assert_eq!(up, &direct);
    assert_eq!(bounds(up), [(5, 8), (100, 101)]);
    assert_eq!(
        up.observed(),
        &Extent::from_spans(vec![span(0, 20), span(100, 101)])
    );
    assert!(up.is_open() && !up.is_observed(101));
}
