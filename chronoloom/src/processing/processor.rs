//! What a processor computes: a timeline or points.

use core::fmt;
use std::collections::BTreeMap;

use crate::sequences::Sequence;
use crate::stream_system::StreamId;

use super::errors::ProcessError;
use super::events::Events;
use super::formula::Formula;
use super::input::Input;
use crate::operator::compile_recipe;

/// What a processor computes: a timeline from a [`Formula`] or points from
/// [`Events`]. In a serialised document they are named `state` and `events`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Recipe {
    /// A timeline, as the formula describes it.
    #[cfg_attr(feature = "serde", serde(rename = "state"))]
    Timeline(Formula),
    /// A point sequence.
    #[cfg_attr(feature = "serde", serde(rename = "events"))]
    Points(Events),
}

impl Recipe {
    /// The sequence the output denotes over the streams of `system`.
    ///
    /// # Errors
    ///
    /// As the formula and the events.
    pub(crate) fn evaluate(
        &self,
        system: &BTreeMap<StreamId, Sequence>,
    ) -> Result<Sequence, ProcessError> {
        compile_recipe(self).batch(system)
    }

    /// Every stream the output reads, with repeats.
    pub(crate) fn read_streams<'a>(&'a self, streams: &mut Vec<&'a StreamId>) {
        match self {
            Self::Timeline(formula) => formula.read_streams(streams),
            Self::Points(events) => events.read_streams(streams),
        }
    }
}

impl From<Formula> for Recipe {
    fn from(formula: Formula) -> Self {
        Self::Timeline(formula)
    }
}

impl From<Events> for Recipe {
    fn from(events: Events) -> Self {
        Self::Points(events)
    }
}

impl fmt::Display for Recipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeline(formula) => fmt::Display::fmt(formula, f),
            Self::Points(events) => fmt::Display::fmt(events, f),
        }
    }
}

/// The streams of `system` are what the declared `inputs` say, none being an
/// output.
pub(crate) fn check_declared(
    inputs: &BTreeMap<StreamId, Input>,
    is_output: impl Fn(&StreamId) -> bool,
    system: &BTreeMap<StreamId, Sequence>,
) -> Result<(), ProcessError> {
    for (stream, input) in inputs {
        if is_output(stream) {
            return Err(ProcessError::InputIsOutput {
                stream: stream.clone(),
            });
        }
        let sequence = system
            .get(stream.as_str())
            .ok_or_else(|| ProcessError::UnknownStream {
                stream: stream.clone(),
            })?;
        input.check(stream, sequence)?;
    }

    Ok(())
}
