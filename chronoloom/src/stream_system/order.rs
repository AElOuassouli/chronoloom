//! Who reads what among the processors of a stream system, and the one order
//! they are evaluated in, found from the processor map.

use std::collections::{BTreeMap, BTreeSet};

use crate::processor::{Processor, ProcessorId};
use crate::store::Key;

/// The processors of a system, by id.
pub(super) type Processors = BTreeMap<ProcessorId, Processor>;

/// The ids of `processors` in a topological order of the read graph: every
/// processor after the producers of what it reads, ties broken by id.
///
/// # Errors
///
/// The outputs of the processors left out when the reads form a cycle, in id
/// order.
pub(super) fn evaluation_order(processors: &Processors) -> Result<Vec<ProcessorId>, Vec<Key>> {
    let producers: BTreeMap<&Key, &ProcessorId> = processors
        .iter()
        .map(|(id, processor)| (processor.output(), id))
        .collect();

    let mut waiting: BTreeMap<&ProcessorId, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&ProcessorId, Vec<&ProcessorId>> = BTreeMap::new();
    for (id, processor) in processors {
        let producers: BTreeSet<&ProcessorId> = processor
            .inputs()
            .into_iter()
            .filter_map(|key| producers.get(key).copied())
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

/// The processor whose output is `key`, if one is.
pub(super) fn producer<'a>(processors: &'a Processors, key: &str) -> Option<&'a Processor> {
    processors
        .values()
        .find(|processor| processor.output().as_str() == key)
}

/// The processors that read `key`, in id order.
pub(super) fn readers<'a>(
    processors: &'a Processors,
    key: &'a str,
) -> impl Iterator<Item = &'a Processor> + 'a {
    processors
        .values()
        .filter(move |processor| processor.inputs().iter().any(|read| read.as_str() == key))
}

/// The ids, in `order`, of the processors that read a key of `changed`,
/// directly or through the output of another affected processor.
pub(super) fn affected(
    processors: &Processors,
    order: &[ProcessorId],
    changed: &BTreeSet<Key>,
) -> Vec<ProcessorId> {
    // A processor comes after what it reads, so one pass in order reaches
    // every reader of an affected output.
    let mut moved: BTreeSet<&Key> = changed.iter().collect();
    let mut affected = Vec::new();
    for id in order {
        let processor = &processors[id];
        if processor.inputs().iter().any(|key| moved.contains(key)) {
            moved.insert(processor.output());
            affected.push(id.clone());
        }
    }
    affected
}
