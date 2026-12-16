//! `SeveralValuesError`: an instant where a set operator on points finds
//! more than one value.

use core::fmt;

use crate::primitives::Timestamp;

/// Why [`and`](super::and) or [`or`](super::or) over points has no result:
/// at `timestamp`, an instant of the result, the values present across the
/// arguments are two or more different values.
///
/// A set operator gives at each instant of its result the set of the values
/// present there; a point carries one value, so a set of two or more (two
/// sequences that differ at a shared instant, or one holding `3` and `7` at
/// one instant) has no point to be. Set-valued points are not implemented,
/// and such a result is refused rather than one of its values dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeveralValuesError {
    /// The first instant, in time order, with two or more values.
    pub timestamp: Timestamp,
}

impl fmt::Display for SeveralValuesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "two or more values are present at {}: points holding a set of values are not implemented",
            self.timestamp
        )
    }
}

impl core::error::Error for SeveralValuesError {}
