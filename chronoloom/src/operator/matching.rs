//! `Matching`: the points of a stream whose value matches.

use std::collections::BTreeMap;

use crate::processing::{Pattern, ProcessError};
use crate::sequences::{AnyPointSequence, Sequence};
use crate::stream_system::StreamId;

use super::reading::{mismatch, points};

#[derive(Debug, Clone)]
pub(super) struct Matching {
    pattern: Pattern,
    label: String,
}

impl Matching {
    pub(super) const fn new(pattern: Pattern, label: String) -> Self {
        Self { pattern, label }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<AnyPointSequence, ProcessError> {
        let points = points(&self.pattern.stream, inputs)?;
        let mut matching = self
            .pattern
            .condition
            .matching(points)
            .ok_or_else(|| mismatch(&self.pattern, points))?;
        matching.set_attribute(self.label.clone());

        Ok(matching)
    }
}
