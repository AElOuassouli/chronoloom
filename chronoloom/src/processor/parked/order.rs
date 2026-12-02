//! Who reads what among the processors of a stream system, the one order
//! they are evaluated in, found from the processor map, and evaluating them
//! in that order.

use std::collections::{BTreeMap, BTreeSet};

use crate::processor::{Processor, ProcessorId};
use crate::stream_system::StreamId;

use super::{Report, UpdateError};
use crate::stream_system::streams::Streams;

/// The processors of a system, by id.
pub(crate) type Processors = BTreeMap<ProcessorId, Processor>;

/// The ids of `processors` in a topological order of the read graph: every
/// processor after the producers of what it reads, ties broken by id.
///
/// # Errors
///
/// The outputs of the processors left out when the reads form a cycle, in id
/// order.
pub(crate) fn evaluation_order(processors: &Processors) -> Result<Vec<ProcessorId>, Vec<StreamId>> {
    let producers: BTreeMap<&StreamId, &ProcessorId> = processors
        .iter()
        .map(|(id, processor)| (processor.output(), id))
        .collect();

    let mut waiting: BTreeMap<&ProcessorId, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&ProcessorId, Vec<&ProcessorId>> = BTreeMap::new();
    for (id, processor) in processors {
        let producers: BTreeSet<&ProcessorId> = processor
            .inputs()
            .into_iter()
            .filter_map(|stream| producers.get(stream).copied())
            .collect();
        waiting.insert(id, producers.len());
        for producer in producers {
            dependents.entry(producer).or_default().push(id);
        }
    }

    let mut ready: BTreeSet<&ProcessorId> = waiting
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut order = Vec::with_capacity(processors.len());
    while let Some(id) = ready.pop_first() {
        order.push(id.clone());
        for &dependent in dependents.get(id).into_iter().flatten() {
            let count = waiting
                .get_mut(dependent)
                .expect("every dependent is a processor");
            *count -= 1;
            if *count == 0 {
                ready.insert(dependent);
            }
        }
    }

    if order.len() == processors.len() {
        return Ok(order);
    }
    let placed: BTreeSet<&ProcessorId> = order.iter().collect();
    Err(processors
        .iter()
        .filter(|(id, _)| !placed.contains(id))
        .map(|(_, processor)| processor.output().clone())
        .collect())
}

/// The processor whose output is `stream`, if one is.
pub(crate) fn producer<'a>(processors: &'a Processors, stream: &str) -> Option<&'a Processor> {
    processors
        .values()
        .find(|processor| processor.output().as_str() == stream)
}

/// The processors that read `stream`, in id order.
pub(crate) fn readers<'a>(
    processors: &'a Processors,
    stream: &'a str,
) -> impl Iterator<Item = &'a Processor> + 'a {
    processors.values().filter(move |processor| {
        processor
            .inputs()
            .iter()
            .any(|read| read.as_str() == stream)
    })
}

/// The ids, in `order`, of the processors that read a stream of `changed`,
/// directly or through the output of another affected processor.
pub(crate) fn affected(
    processors: &Processors,
    order: &[ProcessorId],
    changed: &BTreeSet<StreamId>,
) -> Vec<ProcessorId> {
    // A processor comes after what it reads, so one pass in order reaches
    // every reader of an affected output.
    let mut moved: BTreeSet<&StreamId> = changed.iter().collect();
    let mut affected = Vec::new();
    for id in order {
        let processor = &processors[id];
        if processor
            .inputs()
            .iter()
            .any(|stream| moved.contains(stream))
        {
            moved.insert(processor.output());
            affected.push(id.clone());
        }
    }
    affected
}

/// Evaluate again the processors `ids` of `processors`, in that order, which
/// is the evaluation order. Each processor's output in `streams` replaces the
/// one it wrote before, labelled with its formula written out. Returns the
/// derived streams whose content changed.
///
/// With `updated`, the ids of the streams that were just changed, a processor
/// runs only if one of its inputs is among them or is a stream a processor
/// before it changed.
///
/// On an error, `streams` may be half updated: callers work on a copy.
pub(crate) fn evaluate(
    processors: &Processors,
    ids: &[ProcessorId],
    streams: &mut Streams,
    updated: Option<&BTreeSet<StreamId>>,
) -> Result<Report, UpdateError> {
    let mut report = Report::default();

    for id in ids {
        let processor = &processors[id];
        let output = processor.output();
        if let Some(updated) = updated {
            let moved =
                |stream: &StreamId| updated.contains(stream) || report.changed.contains(stream);
            if !processor.inputs().into_iter().any(moved) {
                continue;
            }
        }
        report.evaluated.insert(output.clone());
        let failed = |error| UpdateError::Process {
            processor: id.clone(),
            error,
        };

        let mut sequence = processor.run(streams).map_err(failed)?;
        sequence.set_label(processor.recipe().to_string());
        if streams.get(output.as_str()) != Some(&sequence) {
            report.changed.insert(output.clone());
        }

        streams.insert(output.clone(), sequence);
    }

    Ok(report)
}
