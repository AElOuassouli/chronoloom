//! `Changes`: the points of a stream with the repeats dropped.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::sequences::Sequence;

use super::reading::points;

#[derive(Debug, Clone)]
pub(super) struct Changes {
    stream: String,
    label: String,
}

impl Changes {
    pub(super) const fn new(stream: String, label: String) -> Self {
        Self { stream, label }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<String, Sequence>,
    ) -> Result<Sequence, ProcessError> {
        let (points, _) = points(&self.stream, inputs)?;
        let mut changes = points
            .changes()
            .expect("`points` reads only point sequences, which all have changes");
        changes.set_label(self.label.clone());

        Ok(changes)
    }
}
