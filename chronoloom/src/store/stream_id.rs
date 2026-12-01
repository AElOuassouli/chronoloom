//! The identity of a stream.

use core::borrow::Borrow;
use core::fmt;

/// What identifies a stream inside a [`StreamSystem`]: the key it is filed
/// under in the system's map of streams.
///
/// A stream id is the stream's identity and its attribute is its description.
/// The two are kept apart because they behave differently: an identity is
/// stable and unique within a system (a sensor's uuid, say), while a
/// description may change over time and be shared by several streams.
///
/// An id is a string with a name of its own, so the one is never mistaken for
/// the other. Anything that is a `&str` or a `String` converts into one, and a
/// system's methods look streams up by `&str`.
///
/// ```
/// use chronoloom::StreamId;
///
/// let id = StreamId::from("sensor-3");
/// assert_eq!(id.as_str(), "sensor-3");
/// assert_eq!(id.to_string(), "sensor-3");
/// ```
///
/// [`StreamSystem`]: crate::StreamSystem
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct StreamId(String);

impl StreamId {
    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for StreamId {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

impl From<String> for StreamId {
    fn from(key: String) -> Self {
        Self(key)
    }
}

impl fmt::Display for StreamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for StreamId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for StreamId {
    /// Lets a map keyed by `StreamId` be searched with a `&str`, without allocating.
    /// Sound because `StreamId` orders and hashes exactly as its string does.
    fn borrow(&self) -> &str {
        &self.0
    }
}
