//! Processors run in batch, the way the tests before stream systems ran a set
//! of outputs: a stream system holding the streams of another and the outputs
//! of the processors, each evaluated after the outputs it reads.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::ops::Deref;

use chronoloom::stream_system::StreamSystem;
use chronoloom::{
    Events, Formula, ProcessError, Processor, Recipe, Sequence, TimeIntervalSequence,
};

/// A stream system with the outputs of processors inserted as streams, each
/// labelled with its processor's output.
pub struct Outputs {
    system: StreamSystem,
    outputs: Vec<String>,
}

impl Outputs {
    /// The labels of the outputs, in label order.
    pub fn derived(&self) -> impl Iterator<Item = &str> {
        self.system
            .labels()
            .filter(|label| self.outputs.iter().any(|output| output == label))
    }
}

impl Deref for Outputs {
    type Target = StreamSystem;

    fn deref(&self) -> &StreamSystem {
        &self.system
    }
}

/// `streams` with the outputs of `processors`, or the error of the first
/// processor that cannot be evaluated once every other that can has been.
pub fn run(streams: &StreamSystem, processors: &[Processor]) -> Result<Outputs, ProcessError> {
    let mut system = streams.clone();
    let mut outputs = Vec::new();

    let mut pending = processors.to_vec();
    while !pending.is_empty() {
        let mut first_error = None;
        let mut index = 0;
        while index < pending.len() {
            match pending[index].evaluate(&system) {
                Ok(mut sequence) => {
                    let processor = pending.remove(index);
                    let output = processor.output();
                    sequence.set_label(output);
                    system
                        .insert_stream(sequence)
                        .unwrap_or_else(|error| panic!("output {output}: {error}"));
                    outputs.push(output.to_owned());
                    first_error = None;
                    index = 0;
                }
                Err(error) => {
                    first_error.get_or_insert(error);
                    index += 1;
                }
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
    }
    Ok(Outputs { system, outputs })
}

/// A recipe evaluated once over a stream system, through
/// [`Processor::evaluate`].
pub trait Evaluate {
    /// What the recipe evaluates to.
    type Output;

    /// The output over `system`, nothing stored.
    fn evaluate_over(&self, system: &StreamSystem) -> Result<Self::Output, ProcessError>;
}

impl Evaluate for Recipe {
    type Output = Sequence;

    fn evaluate_over(&self, system: &StreamSystem) -> Result<Sequence, ProcessError> {
        Processor::new("output", "output", self.clone()).evaluate(system)
    }
}

impl Evaluate for Events {
    type Output = Sequence;

    fn evaluate_over(&self, system: &StreamSystem) -> Result<Sequence, ProcessError> {
        Recipe::Points(self.clone()).evaluate_over(system)
    }
}

impl Evaluate for Formula {
    type Output = TimeIntervalSequence;

    fn evaluate_over(&self, system: &StreamSystem) -> Result<TimeIntervalSequence, ProcessError> {
        let sequence = Recipe::Timeline(self.clone()).evaluate_over(system)?;
        Ok(sequence
            .as_time_interval()
            .expect("a formula is a timeline")
            .clone())
    }
}
