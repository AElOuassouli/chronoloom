//! A [`SequenceDescription`] as a document: its `label`, its `type`, its
//! `unit` and its `observation_time`, the last two left out when `None`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::primitives::DType;
use crate::sequences::{ObservationTime, SequenceDescription, Unit};

use super::type_tag::TextTagged;

/// The fields of a description read beside its tag.
#[derive(Deserialize)]
pub(super) struct Fields {
    pub(super) label: String,
    /// Missing when the sequence has no unit.
    #[serde(default)]
    pub(super) unit: Option<Unit>,
    /// Missing when the sequence is observed over no instant, or, as a stream
    /// of a system, over the system's observation time.
    #[serde(default)]
    pub(super) observation_time: Option<ObservationTime>,
}

/// The fields of a description borrowed for writing beside its tag.
#[derive(Serialize)]
pub(super) struct FieldsRef<'a> {
    label: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<Unit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_time: Option<ObservationTime>,
}

/// Declare `TaggedRef` and `Tagged`, a description written and read tagged
/// with its `type`, one variant per listed dtype and `intervals` for a
/// interval sequence.
macro_rules! tagged_with {
    ([] $($variant:ident($type:ty),)*) => {
        /// A description borrowed for writing, tagged with its `type`: the
        /// variants are named as the [`DType`] variants and renamed as
        /// `DType` is, or `intervals` for an interval sequence.
        #[derive(Serialize)]
        #[serde(tag = "type", rename_all = "snake_case", rename = "SequenceDescription")]
        pub(super) enum TaggedRef<'a> {
            $($variant(FieldsRef<'a>),)*
            Intervals(FieldsRef<'a>),
        }

        impl<'a> TaggedRef<'a> {
            /// `description` tagged with its dtype, observed over
            /// `observation_time` as written.
            pub(super) fn new(
                description: &'a SequenceDescription,
                observation_time: Option<ObservationTime>,
            ) -> Self {
                let fields = FieldsRef {
                    label: description.label(),
                    unit: description.unit(),
                    observation_time,
                };
                match description.dtype() {
                    $(Some(DType::$variant) => Self::$variant(fields),)*
                    None => Self::Intervals(fields),
                }
            }
        }

        /// A description read by its tag, the tags [`TaggedRef`] writes. It is
        /// read through [`TextTagged`], so a tag that is not text is refused
        /// naming the field; any other text is refused by `serde`, naming the
        /// tag and the tags it reads.
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case")]
        pub(super) enum Tagged {
            $($variant(Fields),)*
            Intervals(Fields),
        }

        impl Tagged {
            /// The dtype the tag names, `None` for an interval sequence, and the fields.
            pub(super) fn into_parts(self) -> (Option<DType>, Fields) {
                match self {
                    $(Self::$variant(fields) => (Some(DType::$variant), fields),)*
                    Self::Intervals(fields) => (None, fields),
                }
            }
        }
    };
}

crate::sequences::dtypes!(tagged_with,);

impl Tagged {
    /// The description read, observed over `observation_time` when it left
    /// its own out.
    pub(super) fn into_description(
        self,
        observation_time: Option<ObservationTime>,
    ) -> SequenceDescription {
        let (dtype, fields) = self.into_parts();
        SequenceDescription::new(
            fields.label,
            dtype,
            fields.unit,
            fields.observation_time.or(observation_time),
        )
    }
}

impl Serialize for SequenceDescription {
    /// Writes the label, the `type` (the dtype, or `intervals` for a
    /// interval sequence), and the unit and the observation time when they are not
    /// `None`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        TaggedRef::new(self, self.observation_time()).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SequenceDescription {
    /// Refuses a `type` that is not text or names no dtype, an unknown unit
    /// and an observation time that ends before it starts.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        TextTagged::<Tagged>::deserialize(deserializer)
            .map(|TextTagged(tagged)| tagged.into_description(None))
    }
}
