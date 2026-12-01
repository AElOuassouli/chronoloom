//! The identity of a processor.

use core::borrow::Borrow;
use core::fmt;

/// What identifies a [`Processor`] inside a [`StreamSystem`].
///
/// A processor is an entity of its own, apart from the stream it writes: the
/// system holds its processors in a map under their ids, and finds, removes
/// and reports them by id. An id is unique within a system and never changes.
///
/// An id is a string with a name of its own, so it is never mistaken for the
/// [`StreamId`] of a stream. Anything that is a `&str` or a `String` converts into
/// one, and a system's methods look processors up by `&str`.
///
/// ```
/// use chronoloom::ProcessorId;
///
/// let id = ProcessorId::from("presence-detector");
/// assert_eq!(id.as_str(), "presence-detector");
/// assert_eq!(id.to_string(), "presence-detector");
/// ```
///
/// [`StreamId`]: crate::StreamId
/// [`Processor`]: crate::Processor
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct ProcessorId(String);

impl ProcessorId {
    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ProcessorId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl From<String> for ProcessorId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl fmt::Display for ProcessorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ProcessorId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for ProcessorId {
    /// Lets a map keyed by `ProcessorId` be searched with a `&str`, without
    /// allocating. Sound because `ProcessorId` orders and hashes exactly as its
    /// string does.
    fn borrow(&self) -> &str {
        &self.0
    }
}
