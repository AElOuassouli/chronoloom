//! The determinism generator of the stream system tests: random streams of
//! events, recorded in time order a few at a time, over a set of empty
//! streams.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::collections::BTreeMap;

use chronoloom::stream_system::StreamSystem;
use chronoloom::{
    Event, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence, Value,
};

use super::common::{observation_time, spans, Random, DOMAIN_END, DOMAIN_START};

/// Events to record into a system, by the label of the stream they go to.
pub type Batch = BTreeMap<String, Vec<Event>>;

const STEPS: u64 = 36;

/// The streams of the generator, by what they hold.
pub const POINT_INPUTS: [&str; 2] = ["p", "q"];
pub const STATE_INPUTS: [&str; 2] = ["s", "t"];
pub const TEXT_INPUTS: [&str; 1] = ["r"];

/// A text value the way a sensor message looks: one of a few words.
fn word(random: &mut Random) -> String {
    ["idle", "open", "shut"][random.below(3) as usize].to_owned()
}

// Random streams

#[derive(Debug, Clone)]
pub enum Op {
    Point(&'static str, i64, i64),
    Text(&'static str, i64, String),
    Span(&'static str, i64, i64),
}

enum Pending {
    Points(Vec<(i64, i64)>),
    Texts(Vec<(i64, String)>),
    Spans(Vec<(i64, i64)>),
}

/// The inputs of one run, as a schedule of operations from `from` on.
pub struct Stream {
    pub from: i64,
    pub ops: Vec<Op>,
    pub horizon: i64,
}

pub fn stream(random: &mut Random) -> Stream {
    let from = random.between(DOMAIN_START, 10);

    let mut pending: BTreeMap<&'static str, Pending> = BTreeMap::new();
    for id in POINT_INPUTS {
        let mut points: Vec<(i64, i64)> = (0..random.below(14))
            .map(|_| {
                (
                    random.between(DOMAIN_START, DOMAIN_END),
                    random.between(0, 4),
                )
            })
            .filter(|point| point.0 >= from)
            .collect();
        points.sort_by_key(|point| point.0);
        pending.insert(id, Pending::Points(points));
    }
    for id in TEXT_INPUTS {
        let mut texts: Vec<(i64, String)> = (0..random.below(14))
            .map(|_| (random.between(DOMAIN_START, DOMAIN_END), word(random)))
            .filter(|point| point.0 >= from)
            .collect();
        texts.sort_by_key(|point| point.0);
        pending.insert(id, Pending::Texts(texts));
    }
    let drawn = [
        observation_time(random)
            .map(|observed| (observed.start(), observed.end()))
            .into_iter()
            .collect::<Vec<_>>(),
        spans(random, 5)
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect(),
    ];
    for (id, mut timeline) in STATE_INPUTS.into_iter().zip(drawn) {
        timeline.retain(|bounds| bounds.0 >= from);
        timeline.sort_by_key(|bounds| bounds.0);
        pending.insert(id, Pending::Spans(timeline));
    }

    let ids: Vec<&'static str> = pending.keys().copied().collect();
    let mut marks: BTreeMap<&'static str, i64> = ids.iter().map(|&id| (id, from)).collect();
    let mut ops = Vec::new();
    for _ in 0..STEPS {
        let id = ids[random.below(ids.len() as u64) as usize];
        let to = marks[id] + random.between(1, 9);
        let ahead = if random.chance(1, 3) { to + 4 } else { to };
        let batch = pending.get_mut(id).expect("every id has a stream");
        match batch {
            Pending::Points(points) => {
                while points.first().is_some_and(|point| point.0 < ahead) {
                    let (at, value) = points.remove(0);
                    ops.push(Op::Point(id, at, value));
                }
            }
            Pending::Texts(texts) => {
                while texts.first().is_some_and(|point| point.0 < ahead) {
                    let (at, value) = texts.remove(0);
                    ops.push(Op::Text(id, at, value));
                }
            }
            Pending::Spans(timeline) => {
                while timeline.first().is_some_and(|bounds| bounds.0 < ahead) {
                    let (start, end) = timeline.remove(0);
                    ops.push(Op::Span(id, start, end));
                }
            }
        }
        marks.insert(id, to);
    }

    let horizon = marks.values().copied().max().unwrap_or(from) + random.between(0, 6);
    Stream { from, ops, horizon }
}

/// The streams of the generator, empty.
pub fn empty_streams() -> StreamSystem {
    let mut streams = StreamSystem::batch();
    for id in POINT_INPUTS {
        streams
            .insert_stream(TimePointSequence::<i64>::new(id))
            .unwrap();
    }
    for id in TEXT_INPUTS {
        streams
            .insert_stream(TimePointSequence::<String>::new(id))
            .unwrap();
    }
    for id in STATE_INPUTS {
        streams
            .insert_stream(TimeIntervalSequence::new(id))
            .unwrap();
    }
    streams
}

/// The stream's operations cut into batches of a few operations each, each
/// built twice: one for the system, one for the oracle.
pub fn updates(random: &mut Random, stream: &Stream) -> Vec<(Batch, Batch)> {
    let fill = |batch: &mut Batch, op: &Op| {
        let (id, event) = match op {
            Op::Point(id, timestamp, value) => (
                *id,
                Event::Point(TimePointEvent::new(*timestamp, Value::from(*value))),
            ),
            Op::Text(id, timestamp, value) => (
                *id,
                Event::Point(TimePointEvent::new(*timestamp, Value::from(value.clone()))),
            ),
            Op::Span(id, start, end) => (
                *id,
                Event::Interval {
                    start: *start,
                    end: Some(*end),
                },
            ),
        };
        batch.entry(id.to_owned()).or_default().push(event);
    };

    let mut updates = Vec::new();
    let mut ops = stream.ops.iter().peekable();
    while ops.peek().is_some() {
        let (mut for_system, mut for_oracle) = (Batch::new(), Batch::new());
        for op in ops.by_ref().take(1 + random.below(4) as usize) {
            fill(&mut for_system, op);
            fill(&mut for_oracle, op);
        }
        updates.push((for_system, for_oracle));
    }
    updates
}
