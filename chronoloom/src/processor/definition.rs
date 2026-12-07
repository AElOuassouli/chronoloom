//! The definition of a processor.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use crate::operator::compile_recipe;
use crate::processing::{self, Input, ProcessError, Recipe};
use crate::sequences::Sequence;
use crate::stream_system::StreamSystem;

use super::ProcessorId;

/// One recipe over a [`StreamSystem`]: its id, the inputs it reads, a formula
/// over them, and the id of the one output it produces.
///
/// A processor is an entity of its own, named by its [`ProcessorId`], and is
/// evaluated over a system with [`evaluate`](Processor::evaluate), which
/// changes nothing. The id names the processor, the output id names the
/// stream its output is meant to be filed under, and the two are independent.
///
/// The recipe is a [`Recipe`]: a state [`Formula`] gives a timeline, an
/// [`Events`] formula gives points: either is one stream, under the output
/// id.
///
/// The inputs are the streams the formula reads, found from the formula itself:
/// [`Processor::new`] needs nothing else. [`with_input`](Processor::with_input)
/// declares what one of them must be (a timeline or points of a value type,
/// as [`Input`] says), which is checked every
/// time the processor is evaluated; a declared stream the formula does not read
/// is an input all the same, and must be present.
///
/// # Declared inputs and validation
///
/// Declarations are optional, and a processor without any behaves as if every
/// stream its formula reads were declared as what the formula reads it as. They
/// serve two purposes.
///
/// - [`validate`](Processor::validate) checks the processor against its own
///   declarations without a system, and lists every problem rather than the
///   first, in the order the formula reads them (the tree from left to right), each wrapped
///   in [`ProcessError::InOutput`] naming the output. Once any input is
///   declared, a read of a stream that is not declared is
///   [`ProcessError::UnknownStream`]. A read that contradicts its declaration is
///   [`ProcessError::NotATimeline`], [`ProcessError::NotPoints`] or
///   [`ProcessError::ValueTypeMismatch`].
///   [`check`](Processor::check) reports the first of them.
/// - Wherever the processor is evaluated, the streams it reads are held to the
///   declarations first: a declared input that is missing is
///   [`ProcessError::UnknownStream`], and one of another shape or value type is as
///   above.
///
/// With the `serde` feature a processor is a document of its own: its `id`,
/// its `output`, its declared `inputs` (left out when there are none) and its
/// `formula` (the wire name of the recipe).
///
/// [`StreamSystem`]: crate::stream_system::StreamSystem
/// [`Formula`]: crate::processing::Formula
/// [`Events`]: crate::processing::Events
#[derive(Debug, Clone, PartialEq)]
pub struct Processor {
    id: ProcessorId,
    output: String,
    recipe: Recipe,
    declared: BTreeMap<String, Input>,
}

impl Processor {
    /// A processor, identified by `id`, producing `output` from `recipe`.
    pub fn new(
        id: impl Into<ProcessorId>,
        output: impl Into<String>,
        recipe: impl Into<Recipe>,
    ) -> Self {
        Self {
            id: id.into(),
            output: output.into(),
            recipe: recipe.into(),
            declared: BTreeMap::new(),
        }
    }

    /// Declare what the input `stream` must be.
    #[must_use]
    pub fn with_input(mut self, stream: impl Into<String>, input: Input) -> Self {
        self.declared.insert(stream.into(), input);
        self
    }

    /// The id of the processor.
    #[must_use]
    pub const fn id(&self) -> &ProcessorId {
        &self.id
    }

    /// The name of the output.
    #[must_use]
    pub fn output(&self) -> &str {
        &self.output
    }

    /// The recipe of the output.
    #[must_use]
    pub const fn recipe(&self) -> &Recipe {
        &self.recipe
    }

    /// Every stream the processor reads: the streams of its formula and the declared
    /// inputs.
    #[must_use]
    pub fn inputs(&self) -> BTreeSet<&str> {
        let mut read = Vec::new();
        self.recipe.read_streams(&mut read);
        read.into_iter()
            .chain(self.declared.keys())
            .map(String::as_str)
            .collect()
    }

    /// What the input `stream` was declared to be, if it was.
    #[must_use]
    pub fn declared(&self, stream: &str) -> Option<&Input> {
        self.declared.get(stream)
    }

    /// Every problem the processor has on its own, without a system: a
    /// formula reading its own output, a read that contradicts a declared
    /// input (another shape or value type), in the order the formula reads
    /// them.
    ///
    /// # Errors
    ///
    /// Every problem found, never an empty list.
    pub fn validate(&self) -> Result<(), Vec<ProcessError>> {
        processing::problems(self, false)
    }

    /// The first problem [`validate`](Processor::validate) would report, if
    /// any; cheaper, as it stops there.
    ///
    /// # Errors
    ///
    /// That problem.
    pub fn check(&self) -> Result<(), ProcessError> {
        processing::problems(self, true).map_err(|mut problems| problems.swap_remove(0))
    }

    /// The sequence the recipe denotes over the streams of `system`, once:
    /// nothing is stored, and the system is not changed.
    ///
    /// # Errors
    ///
    /// The first declared input the system does not satisfy, in id order;
    /// [`ProcessError::Cycle`] for a processor reading its own output;
    /// otherwise the first
    /// [`ProcessError`] the recipe meets.
    pub fn evaluate(&self, system: &StreamSystem) -> Result<Sequence, ProcessError> {
        processing::check_declared(
            &self.declared,
            |stream| stream == &self.output,
            system.stream_map(),
        )?;
        if self.inputs().contains(self.output.as_str()) {
            return Err(ProcessError::Cycle {
                streams: vec![self.output.clone()],
            });
        }
        self.recipe.evaluate(system.stream_map())
    }

    /// The inputs whose shape was declared.
    pub(crate) const fn declared_inputs(&self) -> &BTreeMap<String, Input> {
        &self.declared
    }

    /// The sequence of the output, evaluated through the operators.
    ///
    /// # Errors
    ///
    /// The first declared input the system does not satisfy, in id order,
    /// otherwise the first [`ProcessError`] the recipe meets.
    pub(crate) fn run(
        &self,
        system: &BTreeMap<String, Sequence>,
    ) -> Result<Sequence, ProcessError> {
        processing::check_declared(&self.declared, |stream| stream == &self.output, system)?;
        compile_recipe(&self.recipe).batch(system)
    }
}

impl fmt::Display for Processor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.output, self.recipe)
    }
}
