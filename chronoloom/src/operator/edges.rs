//! `Edges`: the starts and ends of the spans of a timeline.

use crate::primitives::TimePointEvent;
use crate::processing::{Edge, ProcessError};
use crate::sequences::attribute::Attribute;
use crate::sequences::{TimeIntervalSequence, TimePointSequence};
use crate::store::{AnyPointSequence, Store};

use super::plan::Node;

#[derive(Debug, Clone)]
pub(super) struct Edges {
    inner: Node,
    label: String,
}

impl Edges {
    pub(super) const fn new(inner: Node, label: String) -> Self {
        Self { inner, label }
    }

    pub(super) fn batch(&self, inputs: &Store) -> Result<AnyPointSequence, ProcessError> {
        let timeline = self.inner.batch(inputs)?;
        Ok(edges_of(&timeline, &self.label))
    }
}

/// The starts and ends of the spans of `timeline`, over its extent.
fn edges_of(timeline: &TimeIntervalSequence, label: &str) -> AnyPointSequence {
    let edges = timeline
        .iter()
        .flat_map(|span| {
            [
                TimePointEvent::new(span.start(), Edge::Start),
                TimePointEvent::new(span.end_or_max(), Edge::End),
            ]
        })
        .collect();

    AnyPointSequence::from(TimePointSequence::from_parts(
        Attribute::name(label.to_owned()),
        edges,
        timeline.observed().clone(),
    ))
}
