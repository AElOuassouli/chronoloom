//! `Changes`: the points of a stream with the repeats dropped.

use std::collections::BTreeMap;

use crate::processing::ProcessError;
use crate::store::{AnyPointSequence, Sequence, StreamId};

use super::reading::points;

#[derive(Debug, Clone)]
pub(super) struct Changes {
    key: StreamId,
    label: String,
}

impl Changes {
    pub(super) const fn new(key: StreamId, label: String) -> Self {
        Self { key, label }
    }

    pub(super) fn batch(
        &self,
        inputs: &BTreeMap<StreamId, Sequence>,
    ) -> Result<AnyPointSequence, ProcessError> {
        let mut changes = points(&self.key, inputs)?.changes();
        changes.set_attribute(self.label.clone());

        Ok(changes)
    }
}
