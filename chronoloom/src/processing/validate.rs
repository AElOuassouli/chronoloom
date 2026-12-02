//! Checking a processor against the inputs it declares, without a system.

use crate::stream_system::StreamId;

use super::condition::Pattern;
use super::errors::ProcessError;
use super::events::Events;
use super::formula::Formula;
use super::input::Input;
use super::processor::Recipe;
use crate::processor::Processor;

/// What one leaf of an output reads.
enum Read<'a> {
    Timeline(&'a StreamId),
    Points {
        stream: &'a StreamId,
        value_type: Option<&'static str>,
    },
}

impl Read<'_> {
    const fn stream(&self) -> &StreamId {
        match self {
            Self::Timeline(stream) | Self::Points { stream, .. } => stream,
        }
    }
}

fn pattern_read(pattern: &Pattern) -> Read<'_> {
    Read::Points {
        stream: &pattern.stream,
        value_type: Some(pattern.condition.value_type_name()),
    }
}

/// The reads of a formula, in the order the tree is walked.
fn formula_reads<'a>(formula: &'a Formula, reads: &mut Vec<Read<'a>>) {
    match formula {
        Formula::State(stream) => reads.push(Read::Timeline(stream)),
        Formula::Between { start, end, .. } => {
            reads.push(pattern_read(start));
            reads.push(pattern_read(end));
        }
        Formula::While { pattern, .. } | Formula::Occurs(pattern) => {
            reads.push(pattern_read(pattern));
        }
        Formula::Not(inner) => formula_reads(inner, reads),
        Formula::And(formulas) | Formula::Or(formulas) => {
            for formula in formulas {
                formula_reads(formula, reads);
            }
        }
        Formula::Shift { formula, .. } => formula_reads(formula, reads),
    }
}

fn events_reads<'a>(events: &'a Events, reads: &mut Vec<Read<'a>>) {
    match events {
        Events::Matching(pattern) => reads.push(pattern_read(pattern)),
        Events::Changes { stream } => reads.push(Read::Points {
            stream,
            value_type: None,
        }),
    }
}

fn output_reads(output: &Recipe) -> Vec<Read<'_>> {
    let mut reads = Vec::new();
    match output {
        Recipe::Timeline(formula) => formula_reads(formula, &mut reads),
        Recipe::Points(events) => events_reads(events, &mut reads),
    }
    reads
}

/// The first thing wrong with `read` of the declared `input`.
fn check_read(read: &Read<'_>, input: &Input) -> Option<ProcessError> {
    let stream = read.stream().clone();
    match read {
        Read::Timeline(_) => {
            (*input != Input::Timeline).then_some(ProcessError::NotATimeline { stream })
        }
        Read::Points { value_type, .. } => {
            let Some(expected) = input.value_type_name() else {
                return Some(ProcessError::NotPoints { stream });
            };
            value_type.filter(|found| *found != expected).map(|found| {
                ProcessError::ValueTypeMismatch {
                    stream,
                    expected,
                    found,
                }
            })
        }
    }
}

/// Every problem `processor` has on its own, without a system, in a stable
/// order (see [`Processor`] for what is checked and in what order), or only the
/// first when `stop_at_first` is set.
///
/// # Errors
///
/// The problems found, never an empty list.
pub(crate) fn problems(
    processor: &Processor,
    stop_at_first: bool,
) -> Result<(), Vec<ProcessError>> {
    let output = processor.output();
    let recipe = processor.recipe();
    let mut problems = Vec::new();

    let mut read = Vec::new();
    recipe.read_streams(&mut read);
    if read.contains(&output) {
        problems.push(ProcessError::Cycle {
            streams: vec![output.clone()],
        });
        if stop_at_first {
            return Err(problems);
        }
    }
    for stream in processor.declared_inputs().keys() {
        if stream == output {
            problems.push(ProcessError::InputIsOutput {
                stream: stream.clone(),
            });
            if stop_at_first {
                return Err(problems);
            }
        }
    }

    for read in output_reads(recipe) {
        let stream = read.stream();
        if output == stream {
            continue;
        }
        let declared = processor.declared_inputs();
        let problem = match declared.get(stream) {
            Some(input) => check_read(&read, input),
            None if declared.is_empty() => None,
            None => Some(ProcessError::UnknownStream {
                stream: stream.clone(),
            }),
        };
        let found = problem.is_some();
        problems.extend(problem.map(|error| ProcessError::InOutput {
            output: output.clone(),
            error: Box::new(error),
        }));
        if stop_at_first && found {
            return Err(problems);
        }
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}
