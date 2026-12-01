//! The crate-private store of a stream system: erased sequences filed under
//! keys, with their extent.
//!
//! A [`Store`] files one sequence per [`Key`], of either shape, and point
//! sequences of any [`PointValue`] type. It records events into a sequence by key and
//! cuts every member to an extent or a window of time. What a stream system
//! adds on top (processors) lives in `stream_system`; the
//! types a caller sees ([`Key`], [`Sequence`], [`AnyPointSequence`],
//! [`PointValue`], [`RecordError`]) are re-exported there.

use std::collections::BTreeMap;

mod accessors;
mod erased;
mod errors;
mod key;
mod mutation;
mod sequence;
mod slice;

pub(crate) use erased::ErasedPoints;
pub use erased::{AnyPointSequence, AnyValue, PointValue};
pub use errors::RecordError;
pub use key::Key;
pub use sequence::Sequence;

/// One member of a system: its sequence, and whether a processor wrote it.
#[derive(Debug, Clone, PartialEq)]
struct Member {
    sequence: Sequence,
    /// Whether a processor wrote the member and nothing has been recorded into it since.
    derived: bool,
}

/// A set of sequences, each filed under a [`Key`].
///
/// Members may be of either shape, and point sequences may each carry their
/// own value type. Every member is filed under a [`Key`], its identity: the key
/// is what a member is found, recorded into and removed by, and it never
/// changes while the member is in the store. Inserting a sequence under a key
/// already recorded replaces the old one and hands it back, as `HashMap::insert`
/// does. Members are kept sorted by key, and two stores are equal when they
/// hold equal members under equal keys.
///
/// A member written by a processor is marked as derived until something is
/// recorded into it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Store {
    members: BTreeMap<Key, Member>,
}

impl Store {
    /// Create a system with no sequences.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            members: BTreeMap::new(),
        }
    }
}
