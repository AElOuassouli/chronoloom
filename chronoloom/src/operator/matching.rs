//! `Matching`: the points of a stream whose value matches.

use std::collections::BTreeMap;

use crate::processing::{Pattern, ProcessError};
use crate::sequences::Sequence;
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
    ) -> Result<Sequence, ProcessError> {
        let (points, dtype) = points(&self.pattern.stream, inputs)?;
        let mut matching = self
            .pattern
            .condition
            .matching(points)
            .ok_or_else(|| mismatch(&self.pattern, dtype))?;
        matching.set_label(self.label.clone());

        Ok(matching)
    }
}
