//! What a change to a stream system did.

use std::collections::BTreeSet;

use crate::stream_system::StreamId;

/// What a change to a stream system did to its derived streams.
///
/// An `update`, `insert_stream` or `add_processor` evaluates again only the processors that
/// read what changed: a processor runs only if one of its inputs was updated or
/// is the output of a processor that changed.
/// `changed` names the derived streams whose content differs afterwards, and
/// `evaluated` the outputs of every processor that ran, whether or not its
/// output differs (a processor that reads only unchanged outputs does not run), so a host can tell "unchanged" from "not looked at".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(super) changed: BTreeSet<StreamId>,
    pub(super) evaluated: BTreeSet<StreamId>,
}

impl Report {
    /// The derived streams whose content changed, appeared or disappeared.
    #[must_use]
    pub(crate) const fn changed(&self) -> &BTreeSet<StreamId> {
        &self.changed
    }

    /// The outputs of the processors that were evaluated again, whether or
    /// not their content changed. A processor whose inputs all came out
    /// unchanged is not among them.
    #[must_use]
    pub(crate) const fn evaluated(&self) -> &BTreeSet<StreamId> {
        &self.evaluated
    }

    /// Whether no derived stream changed.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }
}
