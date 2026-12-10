//! Observation times and the events that carry a value.

use serde::{de, ser::SerializeStruct, Deserialize, Deserializer, Serialize, Serializer};

use crate::primitives::{TimeIntervalEvent, Timestamp};
use crate::sequences::ObservationTime;

impl Serialize for ObservationTime {
    /// Writes the pair `[start, end]`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (self.start(), self.end()).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ObservationTime {
    /// Reads the pair `[start, end]`, refusing `start >= end`.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (start, end) = <(Timestamp, Timestamp)>::deserialize(deserializer)?;
        Self::new(start, end).map_err(de::Error::custom)
    }
}

impl<T: Serialize> Serialize for TimeIntervalEvent<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut event = serializer.serialize_struct("TimeIntervalEvent", 3)?;
        event.serialize_field("start", &self.start())?;
        event.serialize_field("end", &self.end())?;
        event.serialize_field("value", self.value())?;
        event.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for TimeIntervalEvent<T> {
    /// Refuses an event whose `end` is not after its `start`.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "TimeIntervalEvent", deny_unknown_fields)]
        struct Fields<T> {
            start: Timestamp,
            end: Timestamp,
            value: T,
        }

        let Fields { start, end, value } = Fields::deserialize(deserializer)?;

        Self::new(start, end, value).map_err(de::Error::custom)
    }
}
