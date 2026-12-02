//! Declared inputs and `Processor::validate`: every problem of a processor
//! listed in a stable order, and a stream system, in either mode, held to
//! the declarations.

#[path = "common/update.rs"]
mod update;

use chronoloom::{
    Condition, Events, Formula, Input, Kind, Pattern, ProcessError, Processor, Recipe,
    StreamSystem, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence,
};

fn in_output(output: &str, error: ProcessError) -> ProcessError {
    ProcessError::InOutput {
        output: output.into(),
        error: Box::new(error),
    }
}

/// A processor of `output` that declares the three inputs of the world.
fn declared(output: &str, formula: impl Into<Recipe>) -> Processor {
    Processor::new(output, output, formula)
        .with_input("temperature", Input::Points(Kind::Float))
        .with_input("door", Input::Timeline)
        .with_input("log", Input::Points(Kind::Text))
}

#[test]
fn a_valid_processor_validates_with_and_without_declarations() {
    let processors = [
        declared(
            "hot",
            Formula::while_matching(Pattern::new("temperature", Condition::Greater(5.0))),
        ),
        // Reading another processor's output: declared like any other input.
        declared("open", Formula::state("door").or(Formula::state("hot")))
            .with_input("hot", Input::Timeline),
        declared(
            "busy",
            Formula::while_matching(Pattern::new("log", Condition::Equals(String::from("gate")))),
        ),
        declared("lines", Events::changes("log")),
    ];
    for processor in &processors {
        assert_eq!(processor.validate(), Ok(()), "{processor}");
    }

    // Without declarations, nothing is known about the streams that are read.
    let bare = Processor::new("later", "later", Formula::state("elsewhere"));
    assert_eq!(bare.validate(), Ok(()));
}

#[test]
fn validate_lists_every_problem_of_a_processor_in_formula_order() {
    let float = std::any::type_name::<f64>();
    let integer = std::any::type_name::<i64>();
    let cases = [
        (
            declared("shadowed", Formula::state("door")).with_input("shadowed", Input::Timeline),
            vec![ProcessError::InputIsOutput {
                stream: "shadowed".into(),
            }],
        ),
        (
            declared(
                "a",
                Formula::while_matching(Pattern::new("door", Condition::Equals(1_i64))).or(
                    Formula::occurs(Pattern::new("temperature", Condition::Any::<i64>)),
                ),
            ),
            vec![
                in_output(
                    "a",
                    ProcessError::NotPoints {
                        stream: "door".into(),
                    },
                ),
                in_output(
                    "a",
                    ProcessError::ValueTypeMismatch {
                        stream: "temperature".into(),
                        expected: float,
                        found: integer,
                    },
                ),
            ],
        ),
        (
            // Two problems in one formula, left to right.
            declared(
                "b",
                Formula::state("temperature").and(Formula::state("missing")),
            ),
            vec![
                in_output(
                    "b",
                    ProcessError::NotATimeline {
                        stream: "temperature".into(),
                    },
                ),
                in_output(
                    "b",
                    ProcessError::UnknownStream {
                        stream: "missing".into(),
                    },
                ),
            ],
        ),
        (
            declared(
                "c",
                Formula::while_matching(Pattern::new("log", Condition::Equals(3_i64))),
            ),
            vec![in_output(
                "c",
                ProcessError::ValueTypeMismatch {
                    stream: "log".into(),
                    expected: std::any::type_name::<String>(),
                    found: integer,
                },
            )],
        ),
    ];

    for (processor, problems) in cases {
        assert_eq!(processor.validate(), Err(problems), "{processor}");
    }
}

#[test]
fn reading_its_own_output_is_a_cycle_declared_or_not() {
    let cycle = || ProcessError::Cycle {
        streams: vec!["a".into()],
    };
    let plain = Processor::new("a", "a", Formula::state("a"));
    assert_eq!(plain.validate(), Err(vec![cycle()]));
    assert_eq!(plain.check(), Err(cycle()));

    // Declaring the output as an input is a dead declaration on top.
    let with_declaration = declared("a", Formula::state("a")).with_input("a", Input::Timeline);
    assert_eq!(
        with_declaration.validate(),
        Err(vec![
            cycle(),
            ProcessError::InputIsOutput { stream: "a".into() }
        ])
    );
    assert_eq!(with_declaration.check(), Err(cycle()));

    // Its other reads are still checked, after the cycle.
    let processor = declared("a", Formula::state("a").or(Formula::state("nowhere")));
    let problems = processor.validate().unwrap_err();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(problems[0], cycle());
    assert_eq!(Err(problems[0].clone()), processor.check());
}

#[test]
fn check_reports_the_first_problem_validate_lists() {
    let processors = [
        declared("a", Formula::state("nowhere").or(Formula::state("missing"))),
        declared("door", Formula::state("nowhere")),
    ];
    for processor in processors {
        let problems = processor.validate().unwrap_err();
        assert!(problems.len() > 1, "{problems:?}");
        assert_eq!(Err(problems[0].clone()), processor.check(), "{problems:?}");
    }
}

fn world() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(
            "temperature",
            TimePointSequence::from_events("temperature", vec![TimePointEvent::new(1, 2.0_f64)]),
        )
        .unwrap();
    system
        .insert_stream(
            "door",
            TimeIntervalSequence::from_spans("door", vec![TimeIntervalEvent::span(0, 5).unwrap()]),
        )
        .unwrap();
    system
        .insert_stream(
            "log",
            TimePointSequence::from_events(
                "log",
                vec![TimePointEvent::new(2, String::from("boot"))],
            ),
        )
        .unwrap();
    system
}

#[test]
fn a_stream_system_holds_its_streams_to_the_declarations() {
    let processor = [declared("open", Formula::state("door"))];
    assert!(update::run(&world(), &processor).is_ok());

    let mut missing = world();
    missing.remove_stream("door").unwrap();
    assert_eq!(
        update::run(&missing, &processor).err(),
        Some(ProcessError::UnknownStream {
            stream: "door".into()
        })
    );

    let mut flipped = world();
    flipped
        .insert_stream("door", TimePointSequence::<f64>::new("door"))
        .unwrap();
    assert_eq!(
        update::run(&flipped, &processor).err(),
        Some(ProcessError::NotATimeline {
            stream: "door".into()
        })
    );

    let mut flipped = world();
    flipped
        .insert_stream("temperature", TimeIntervalSequence::new("temperature"))
        .unwrap();
    assert_eq!(
        update::run(&flipped, &processor).err(),
        Some(ProcessError::NotPoints {
            stream: "temperature".into()
        })
    );

    let mut integers = world();
    integers
        .insert_stream("temperature", TimePointSequence::<i64>::new("temperature"))
        .unwrap();
    assert!(matches!(
        update::run(&integers, &processor),
        Err(ProcessError::ValueTypeMismatch { stream, .. }) if stream.as_str() == "temperature"
    ));

    let mut flags = world();
    flags
        .insert_stream("log", TimePointSequence::<bool>::new("log"))
        .unwrap();
    assert!(matches!(
        update::run(&flags, &processor),
        Err(ProcessError::ValueTypeMismatch { stream, .. }) if stream.as_str() == "log"
    ));

    // Nothing is added when the streams do not satisfy a declaration.
    let mut system = update::run(&missing, &[]).expect("streams alone");
    let before = system.clone();
    assert!(system.add_processor(processor[0].clone()).is_err());
    assert_eq!(system, before);
}

#[test]
fn a_processor_without_declarations_reads_what_its_formula_reads() {
    let processor = [Processor::new("open", "open", Formula::state("door"))];
    let mut system = StreamSystem::batch();
    system
        .insert_stream("door", TimeIntervalSequence::new("door"))
        .unwrap();

    assert!(update::run(&system, &processor).is_ok());
    assert_eq!(
        update::run(&StreamSystem::batch(), &processor).err(),
        Some(ProcessError::UnknownStream {
            stream: "door".into()
        })
    );
}

#[test]
fn evaluating_a_processor_once_holds_the_system_to_the_declarations_and_stores_nothing() {
    let processor = declared("open", Formula::state("door"));
    let system = world();

    let sequence = processor.evaluate(&system).expect("the door is a timeline");
    assert_eq!(
        sequence.as_time_interval().map(TimeIntervalSequence::len),
        Some(1)
    );
    assert!(!system.contains("open"));

    let mut flipped = world();
    flipped
        .insert_stream("door", TimePointSequence::<f64>::new("door"))
        .unwrap();
    assert_eq!(
        processor.evaluate(&flipped),
        Err(ProcessError::NotATimeline {
            stream: "door".into()
        })
    );
}

#[test]
fn evaluating_a_processor_once_names_a_missing_or_shadowed_input() {
    let system = world();

    let missing =
        Processor::new("open", "open", Formula::state("door")).with_input("ghost", Input::Timeline);
    assert_eq!(
        missing.evaluate(&system),
        Err(ProcessError::UnknownStream {
            stream: "ghost".into()
        })
    );

    let shadowed =
        Processor::new("door", "door", Formula::state("door")).with_input("door", Input::Timeline);
    assert_eq!(
        shadowed.evaluate(&system),
        Err(ProcessError::InputIsOutput {
            stream: "door".into()
        })
    );

    // Reading its own output is a cycle, even over a stream of that id.
    assert_eq!(
        Processor::new("door", "door", Formula::state("door")).evaluate(&system),
        Err(ProcessError::Cycle {
            streams: vec!["door".into()]
        })
    );

    // Without declarations the recipe alone is evaluated, and an unread stream is an error of the recipe.
    assert!(Processor::new("open", "open", Formula::state("door"))
        .evaluate(&system)
        .is_ok());
    assert!(Processor::new("open", "open", Formula::state("nothing"))
        .evaluate(&system)
        .is_err());
}
