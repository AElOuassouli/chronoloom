//! What a change to a stream system did.

use std::collections::BTreeSet;

use crate::store::StreamId;

/// What a change to a [`StreamSystem`] did to its derived streams.
///
/// An [`update`](super::StreamSystem::update), `insert_stream` or
/// `add_processor` evaluates again only the processors that
/// read what changed: a processor runs only if one of its inputs was updated or
/// is the output of a processor that changed.
/// `changed` names the derived streams whose content differs afterwards, and
/// `evaluated` the outputs of every processor that ran, whether or not its
/// output differs (a processor that reads only unchanged outputs does not run), so a host can tell "unchanged" from "not looked at".
///
/// [`StreamSystem`]: super::StreamSystem
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub(super) changed: BTreeSet<StreamId>,
    pub(super) evaluated: BTreeSet<StreamId>,
}

impl Report {
    /// The derived streams whose content changed, appeared or disappeared.
    #[must_use]
    pub const fn changed(&self) -> &BTreeSet<StreamId> {
        &self.changed
    }

    /// The outputs of the processors that were evaluated again, whether or
    /// not their content changed. A processor whose inputs all came out
    /// unchanged is not among them.
    #[must_use]
    pub const fn evaluated(&self) -> &BTreeSet<StreamId> {
        &self.evaluated
    }

    /// Whether no derived stream changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }
}
