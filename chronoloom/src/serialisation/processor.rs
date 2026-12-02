//! A [`Processor`] as a document: its id, its output id, its declared inputs in id
//! order, and its formula.

use std::collections::BTreeSet;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::processing::{Input, Recipe};
use crate::processor::{Processor, ProcessorId};
use crate::stream_system::StreamId;

use super::{Document, Format};

#[derive(Serialize)]
struct InputRef<'a> {
    stream: &'a StreamId,
    input: &'a Input,
}

#[derive(Serialize)]
pub(super) struct ProcessorBodyRef<'a> {
    id: &'a ProcessorId,
    output: &'a StreamId,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    inputs: Vec<InputRef<'a>>,
    formula: &'a Recipe,
}

#[derive(Deserialize)]
struct InputBody {
    stream: StreamId,
    input: Input,
}

#[derive(Deserialize)]
pub(super) struct ProcessorBody {
    id: ProcessorId,
    output: StreamId,
    #[serde(default)]
    inputs: Vec<InputBody>,
    formula: Recipe,
}

impl<'a> ProcessorBodyRef<'a> {
    pub(super) fn of(processor: &'a Processor) -> Self {
        Self {
            id: processor.id(),
            output: processor.output(),
            inputs: processor
                .declared_inputs()
                .iter()
                .map(|(stream, input)| InputRef { stream, input })
                .collect(),
            formula: processor.recipe(),
        }
    }
}

impl ProcessorBody {
    /// The processor, checked as [`Processor::check`] does.
    pub(super) fn build(self) -> Result<Processor, String> {
        let mut declared = BTreeSet::new();
        let mut processor = Processor::new(self.id, self.output, self.formula);
        for InputBody { stream, input } in self.inputs {
            if !declared.insert(stream.clone()) {
                return Err(format!(
                    "the input `{stream}` is declared twice in the processor"
                ));
            }
            processor = processor.with_input(stream, input);
        }
        processor.check().map_err(|error| error.to_string())?;

        Ok(processor)
    }
}

impl Serialize for Processor {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Document {
            format: Format,
            body: ProcessorBodyRef::of(self),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Processor {
    /// Checks the processor as [`Processor::check`] does.
    ///
    /// # Errors
    ///
    /// Refuses an input declared twice, and a processor that
    /// [`Processor::check`] refuses.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Document {
            format: Format,
            body,
        } = Document::<ProcessorBody>::deserialize(deserializer)?;

        body.build().map_err(de::Error::custom)
    }
}
