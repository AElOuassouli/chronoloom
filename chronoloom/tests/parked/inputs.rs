// Parked with the processor orchestration of the stream system, until the processing rework.
// Not compiled: Cargo builds only the files directly in `tests/`.

//! Declared inputs and `Processor::validate`: every problem of a processor
//! listed in a stable order, and a stream system, in either mode, held to
//! the declarations.

#[path = "common/update.rs"]
mod update;

use chronoloom::{
    Condition, Events, Formula, Input, DType, Pattern, ProcessError, Processor, Recipe,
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
        .with_input("temperature", Input::Points(DType::Float))
        .with_input("door", Input::Timeline)
        .with_input("log", Input::Points(DType::Text))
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

    // Nothing is added when the streams do not satisfy a declaration.
    let mut system = update::run(&missing, &[]).expect("streams alone");
    let before = system.clone();
    assert!(system.add_processor(processor[0].clone()).is_err());
    assert_eq!(system, before);
}
