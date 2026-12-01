//! The determinism generator of the stream system tests: random processors
//! (step values, text patterns and chains), and random streams of
//! events, recorded in time order a few at a time, over the empty streams the
//! processors read.

use std::collections::BTreeMap;

use chronoloom::stream_system::{StreamSystem, Update};
use chronoloom::{
    Condition, Events, Formula, OpenEnd, Pattern, Processor, Recipe, TimeIntervalEvent,
    TimeIntervalSequence, TimePointEvent, TimePointSequence,
};

use super::common::{extent, span, spans, Random, DOMAIN_END, DOMAIN_START};

const STEPS: u64 = 36;

/// The inputs a random processor may read.
pub const POINT_INPUTS: [&str; 2] = ["p", "q"];
pub const STATE_INPUTS: [&str; 2] = ["s", "t"];
pub const TEXT_INPUTS: [&str; 1] = ["r"];

/// The keys a formula may read, by what they hold.
struct Pools {
    states: Vec<String>,
    numbers: Vec<String>,
    texts: Vec<String>,
}

/// A text value the way a sensor message looks: one of a few words.
fn word(random: &mut Random) -> String {
    ["idle", "open", "shut"][random.below(3) as usize].to_owned()
}

fn text_condition(random: &mut Random) -> Condition<String> {
    match random.below(4) {
        0 => Condition::Equals(word(random)),
        1 => Condition::NotEquals(word(random)),
        2 => Condition::In(vec![word(random), word(random)]),
        _ => Condition::Any,
    }
}

fn number_condition(random: &mut Random) -> Condition<i64> {
    let bound = random.between(0, 4);
    match random.below(5) {
        0 => Condition::Equals(bound),
        1 => Condition::Less(bound),
        2 => Condition::GreaterOrEqual(bound),
        3 => Condition::Not(Box::new(Condition::Equals(bound))),
        _ => Condition::Any,
    }
}

fn pick(random: &mut Random, keys: &[String]) -> String {
    keys[random.below(keys.len() as u64) as usize].clone()
}

fn pattern(random: &mut Random, pools: &Pools) -> Pattern {
    if random.chance(1, 4) {
        Pattern::new(pick(random, &pools.texts), text_condition(random))
    } else {
        Pattern::new(pick(random, &pools.numbers), number_condition(random))
    }
}

fn leaf(random: &mut Random, pools: &Pools) -> Formula {
    match random.below(7) {
        0 => Formula::state(pick(random, &pools.states)),
        1 => Formula::occurs(pattern(random, pools)),
        2 => Formula::while_matching(pattern(random, pools)),
        3 => Formula::hold(pattern(random, pools), random.between(1, 5)),
        4 => Formula::while_within(pattern(random, pools), random.between(1, 9)),
        _ => {
            let open = if random.chance(1, 2) {
                OpenEnd::Head
            } else {
                OpenEnd::Extent
            };
            Formula::between_with(pattern(random, pools), pattern(random, pools), open)
        }
    }
}

fn formula(random: &mut Random, pools: &Pools, depth: u32) -> Formula {
    if depth == 0 || random.chance(1, 3) {
        return leaf(random, pools);
    }

    match random.below(4) {
        0 => !formula(random, pools, depth - 1),
        1 => {
            let (alpha, beta) = (random.between(-3, 4), random.between(-3, 4));
            formula(random, pools, depth - 1).shift(alpha, beta)
        }
        choice => {
            let parts = (0..random.between(2, 4))
                .map(|_| formula(random, pools, depth - 1))
                .collect();
            if choice == 2 {
                Formula::And(parts)
            } else {
                Formula::Or(parts)
            }
        }
    }
}

/// Up to four processors, each of which may read the outputs of the ones
/// before it, with no two of the same formula. Their ids run against the order
/// they read each other in: the first is `p4`, the last `p1`.
pub fn processors(random: &mut Random) -> Vec<Processor> {
    let mut pools = Pools {
        states: STATE_INPUTS.map(String::from).to_vec(),
        numbers: POINT_INPUTS.map(String::from).to_vec(),
        texts: TEXT_INPUTS.map(String::from).to_vec(),
    };
    let mut processors: Vec<Processor> = Vec::new();

    for index in 0..random.between(1, 5) {
        let key = format!("x{index}");
        let (recipe, pool): (Recipe, _) = match random.below(5) {
            0 | 1 => (formula(random, &pools, 3).into(), &mut pools.states),
            4 => {
                // The repeats of numbers or of texts, whatever reads them.
                let numbers = random.chance(1, 2);
                let pool = if numbers {
                    &mut pools.numbers
                } else {
                    &mut pools.texts
                };
                let from = pick(random, pool);
                (Events::changes(from).into(), pool)
            }
            3 => {
                let read = Pattern::new(pick(random, &pools.texts), text_condition(random));
                (Events::Matching(read).into(), &mut pools.texts)
            }
            _ => {
                let read = Pattern::new(pick(random, &pools.numbers), number_condition(random));
                (Events::Matching(read).into(), &mut pools.numbers)
            }
        };
        // Labels are unique among derived streams: a repeated formula is left out.
        let label = recipe.to_string();
        if processors
            .iter()
            .any(|other| other.recipe().to_string() == label)
        {
            continue;
        }
        processors.push(Processor::new(
            format!("p{}", 4 - index),
            key.as_str(),
            recipe,
        ));
        pool.push(key);
    }

    processors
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
    for key in POINT_INPUTS {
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
        pending.insert(key, Pending::Points(points));
    }
    for key in TEXT_INPUTS {
        let mut texts: Vec<(i64, String)> = (0..random.below(14))
            .map(|_| (random.between(DOMAIN_START, DOMAIN_END), word(random)))
            .filter(|point| point.0 >= from)
            .collect();
        texts.sort_by_key(|point| point.0);
        pending.insert(key, Pending::Texts(texts));
    }
    let drawn = [
        extent(random)
            .as_slice()
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect::<Vec<_>>(),
        spans(random, 5)
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect(),
    ];
    for (key, mut timeline) in STATE_INPUTS.into_iter().zip(drawn) {
        timeline.retain(|bounds| bounds.0 >= from);
        timeline.sort_by_key(|bounds| bounds.0);
        pending.insert(key, Pending::Spans(timeline));
    }

    let keys: Vec<&'static str> = pending.keys().copied().collect();
    let mut marks: BTreeMap<&'static str, i64> = keys.iter().map(|&key| (key, from)).collect();
    let mut ops = Vec::new();
    for _ in 0..STEPS {
        let key = keys[random.below(keys.len() as u64) as usize];
        let to = marks[key] + random.between(1, 9);
        let ahead = if random.chance(1, 3) { to + 4 } else { to };
        let batch = pending.get_mut(key).expect("every key has a stream");
        match batch {
            Pending::Points(points) => {
                while points.first().is_some_and(|point| point.0 < ahead) {
                    let (at, value) = points.remove(0);
                    ops.push(Op::Point(key, at, value));
                }
            }
            Pending::Texts(texts) => {
                while texts.first().is_some_and(|point| point.0 < ahead) {
                    let (at, value) = texts.remove(0);
                    ops.push(Op::Text(key, at, value));
                }
            }
            Pending::Spans(timeline) => {
                while timeline.first().is_some_and(|bounds| bounds.0 < ahead) {
                    let (start, end) = timeline.remove(0);
                    ops.push(Op::Span(key, start, end));
                }
            }
        }
        marks.insert(key, to);
    }

    let horizon = marks.values().copied().max().unwrap_or(from) + random.between(0, 6);
    Stream { from, ops, horizon }
}

/// The streams the generator's processors read, empty.
pub fn empty_streams() -> StreamSystem {
    let mut streams = StreamSystem::batch();
    for key in POINT_INPUTS {
        streams
            .insert_stream(key, TimePointSequence::<i64>::new(key))
            .unwrap();
    }
    for key in TEXT_INPUTS {
        streams
            .insert_stream(key, TimePointSequence::<String>::new(key))
            .unwrap();
    }
    for key in STATE_INPUTS {
        streams
            .insert_stream(key, TimeIntervalSequence::new(key))
            .unwrap();
    }
    streams
}

/// The stream's operations cut into updates of a few operations each, each
/// built twice: one for the system, one for the oracle.
pub fn updates(random: &mut Random, stream: &Stream) -> Vec<(Update, Update)> {
    let fill = |update: &mut Update, op: &Op| match op {
        Op::Point(key, timestamp, value) => {
            update.points(*key, [TimePointEvent::new(*timestamp, *value)]);
        }
        Op::Text(key, timestamp, value) => {
            update.points(*key, [TimePointEvent::new(*timestamp, value.clone())]);
        }
        Op::Span(key, start, end) => {
            update.spans(*key, [span(*start, *end)]);
        }
    };

    let mut updates = Vec::new();
    let mut ops = stream.ops.iter().peekable();
    while ops.peek().is_some() {
        let (mut for_system, mut for_oracle) = (Update::new(), Update::new());
        for op in ops.by_ref().take(1 + random.below(4) as usize) {
            fill(&mut for_system, op);
            fill(&mut for_oracle, op);
        }
        updates.push((for_system, for_oracle));
    }
    updates
}
