//! A [`Pattern`] as data: its key, the type of the values it reads, and its
//! condition. The types are the closed set of the
//! [`serialisation`](crate::serialisation) module.

use serde::{de, ser, Deserialize, Deserializer, Serialize, Serializer};

use crate::store::Key;

use super::condition::{Condition, Pattern};
use super::edge::Edge;

/// The condition of a pattern, tagged with the type of the values it reads.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case", rename = "Condition")]
enum ConditionRef<'a> {
    F64 { condition: &'a Condition<f64> },
    I64 { condition: &'a Condition<i64> },
    Bool { condition: &'a Condition<bool> },
    Text { condition: &'a Condition<String> },
    Edge { condition: &'a Condition<Edge> },
}

#[derive(Serialize)]
#[serde(rename = "Pattern")]
struct PatternRef<'a> {
    key: &'a Key,
    #[serde(flatten)]
    condition: ConditionRef<'a>,
}

impl Serialize for Pattern {
    /// # Errors
    ///
    /// Refuses a pattern on a value type outside the closed set.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let any = self.condition.as_any();
        let condition = any
            .downcast_ref::<Condition<f64>>()
            .map(|condition| ConditionRef::F64 { condition })
            .or_else(|| {
                any.downcast_ref()
                    .map(|condition| ConditionRef::I64 { condition })
            })
            .or_else(|| {
                any.downcast_ref()
                    .map(|condition| ConditionRef::Bool { condition })
            })
            .or_else(|| {
                any.downcast_ref()
                    .map(|condition| ConditionRef::Text { condition })
            })
            .or_else(|| {
                any.downcast_ref()
                    .map(|condition| ConditionRef::Edge { condition })
            });
        let condition = condition.ok_or_else(|| {
            ser::Error::custom(format_args!(
                "the pattern on `{}` reads `{}` values, which the format does not support: it \
                 supports f64, i64, bool, String and Edge",
                self.key,
                self.condition.value_type_name()
            ))
        })?;

        PatternRef {
            key: &self.key,
            condition,
        }
        .serialize(serializer)
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ConditionBody {
    F64 {
        condition: Condition<f64>,
    },
    I64 {
        condition: Condition<i64>,
    },
    Bool {
        condition: Condition<bool>,
    },
    Text {
        condition: Condition<String>,
    },
    Edge {
        condition: Condition<Edge>,
    },
    #[serde(other)]
    Unsupported,
}

#[derive(Deserialize)]
struct PatternBody {
    key: Key,
    #[serde(flatten)]
    condition: ConditionBody,
}

impl<'de> Deserialize<'de> for Pattern {
    /// # Errors
    ///
    /// Refuses a value type outside the closed set.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let PatternBody { key, condition } = PatternBody::deserialize(deserializer)?;

        match condition {
            ConditionBody::F64 { condition } => Ok(Self::new(key, condition)),
            ConditionBody::I64 { condition } => Ok(Self::new(key, condition)),
            ConditionBody::Bool { condition } => Ok(Self::new(key, condition)),
            ConditionBody::Text { condition } => Ok(Self::new(key, condition)),
            ConditionBody::Edge { condition } => Ok(Self::new(key, condition)),
            ConditionBody::Unsupported => Err(de::Error::custom(format_args!(
                "the pattern on `{key}` reads an unsupported value type: the format supports \
                 f64, i64, bool, text and edge"
            ))),
        }
    }
}
