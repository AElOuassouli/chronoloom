//! Random sequences of every dtype and shape, and random batches of events to
//! record into them: mostly ones the sequence accepts, sometimes a point of
//! another dtype, an event of the other shape, or an interval that breaks the
//! rules of a timeline, so that both outcomes of recording are frequent. And
//! the oracles that compare values, events and chunks bit for bit, from
//! [`same_value`] up.

#![allow(dead_code, reason = "each test file uses some of these")]

use chronoloom::io::Chunk;
use chronoloom::{
    DType, Event, Sequence, TimeIntervalSequence, TimePointEvent, TimePointSequence, Unit, Value,
};

use super::common::{Random, DOMAIN_END, DOMAIN_START};

/// The dtypes of point sequences, in the order [`shape`] draws them.
pub const DTYPES: [DType; 4] = [DType::Bool, DType::Integer, DType::Float, DType::Text];

/// A dtype for a point sequence, or `None` for a timeline, each one time in five.
pub fn shape(random: &mut Random) -> Option<DType> {
    let drawn = random.below(5) as usize;
    DTYPES.get(drawn).copied()
}

/// A random value of `dtype`. Floats are quarters, never `NaN`, so equal
/// sequences compare equal.
pub fn value(random: &mut Random, dtype: DType) -> Value {
    match dtype {
        DType::Bool => Value::from(random.chance(1, 2)),
        DType::Integer => Value::from(random.between(-3, 4)),
        DType::Float => Value::from(random.between(-8, 9) as f64 / 4.0),
        DType::Text => Value::from(["idle", "open", "shut"][random.below(3) as usize]),
        other => panic!("no values are drawn for {other:?} yet"),
    }
}

/// An empty sequence labelled `label`, of `shape` (see [`shape`]), with a
/// unit one time in two.
pub fn empty_sequence(random: &mut Random, label: &str, shape: Option<DType>) -> Sequence {
    let mut sequence: Sequence = match shape {
        Some(DType::Bool) => TimePointSequence::<bool>::new(label).into(),
        Some(DType::Integer) => TimePointSequence::<i64>::new(label).into(),
        Some(DType::Float) => TimePointSequence::<f64>::new(label).into(),
        Some(DType::Text) => TimePointSequence::<String>::new(label).into(),
        None => TimeIntervalSequence::new(label).into(),
        Some(other) => panic!("no sequences are drawn for {other:?} yet"),
    };
    let unit = match random.below(4) {
        0 => Some(Unit::Seconds),
        1 => Some(Unit::Milliseconds),
        _ => None,
    };
    sequence.set_unit(unit);
    sequence
}

/// A sequence of a random shape labelled `label`, holding events inside the
/// domain; a timeline's last span is left open one time in four.
pub fn sequence(random: &mut Random, label: &str) -> Sequence {
    let shape = shape(random);
    let mut sequence = empty_sequence(random, label, shape);
    let events = accepted(random, shape, DOMAIN_START, DOMAIN_END);
    sequence
        .record_batch(events)
        .expect("events drawn for the sequence's shape and dtype are accepted");
    sequence
}

/// Events a fresh sequence of `shape` accepts, from `from` on, in no
/// particular order: points of its dtype, or intervals that neither overlap
/// nor touch, the last one not closed one time in four.
pub fn accepted(random: &mut Random, shape: Option<DType>, from: i64, until: i64) -> Vec<Event> {
    let mut events = match shape {
        Some(dtype) => (0..random.below(8))
            .map(|_| {
                let at = random.between(from, until);
                Event::Point(TimePointEvent::new(at, value(random, dtype)))
            })
            .collect(),
        None => {
            let mut intervals = Vec::new();
            let mut cursor = from;
            for _ in 0..random.below(5) {
                let start = cursor + random.between(1, 5);
                let end = start + random.between(1, 6);
                if end >= until {
                    break;
                }
                intervals.push(Event::Interval {
                    start,
                    end: Some(end),
                });
                cursor = end;
            }
            if random.chance(1, 4) {
                intervals.push(Event::Interval {
                    start: cursor + random.between(1, 5),
                    end: None,
                });
            }
            intervals
        }
    };
    shuffle(random, &mut events);
    events
}

/// An event that may not suit a sequence of `shape`: a point of any dtype, or
/// an interval anywhere in the domain, closed or not, its end sometimes at or
/// before its start.
pub fn any_event(random: &mut Random) -> Event {
    let start = random.between(DOMAIN_START, 2 * DOMAIN_END);
    match shape(random) {
        Some(dtype) => Event::Point(TimePointEvent::new(start, value(random, dtype))),
        None => Event::Interval {
            start,
            end: random.chance(3, 4).then(|| start + random.between(-2, 9)),
        },
    }
}

/// A batch for `sequence`: mostly events of its shape and dtype, drawn after
/// the domain two times in three, inside it otherwise (so points arrive out of
/// order and spans meet the ones it holds); for a timeline with an open span,
/// one time in two the interval closing it; and one time in three a few
/// arbitrary events mixed in.
pub fn batch(random: &mut Random, sequence: &Sequence) -> Vec<Event> {
    let from = if random.chance(1, 3) {
        DOMAIN_START
    } else {
        DOMAIN_END
    };
    let mut events = accepted(random, sequence.dtype(), from, from + DOMAIN_END);
    let open = sequence
        .as_time_interval()
        .and_then(TimeIntervalSequence::open_start);
    if let Some(start) = open
        && random.chance(1, 2)
    {
        events.push(Event::Interval {
            start,
            end: Some(start + random.between(1, 9)),
        });
    }
    if random.chance(1, 3) {
        for _ in 0..random.between(1, 3) {
            events.push(any_event(random));
        }
    }
    shuffle(random, &mut events);
    events
}

/// Whether two values are the same, a float by its bits, so that `NaN` is
/// the same as itself where equality says it is not, and `-0.0` is not the
/// same as `0.0`.
pub fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Float(left), Value::Float(right)) => left.to_bits() == right.to_bits(),
        _ => left == right,
    }
}

/// Whether two lists of events are the same, values compared by
/// [`same_value`].
pub fn same_events(left: &[Event], right: &[Event]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|pair| match pair {
            (Event::Point(left), Event::Point(right)) => {
                left.timestamp() == right.timestamp() && same_value(left.value(), right.value())
            }
            (left, right) => left == right,
        })
}

/// Asserts that `back` holds the chunks of `written`, floats by their bits.
pub fn assert_same_chunks(back: &[Chunk], written: &[Chunk], context: &str) {
    assert_eq!(back.len(), written.len(), "{context}");
    for (back, written) in back.iter().zip(written) {
        assert!(
            back.keys().eq(written.keys())
                && back
                    .values()
                    .zip(written.values())
                    .all(|(back, written)| same_events(back, written)),
            "{context}: {back:?} is not {written:?}"
        );
    }
}

fn shuffle<T>(random: &mut Random, items: &mut [T]) {
    for last in (1..items.len()).rev() {
        let other = random.below(last as u64 + 1) as usize;
        items.swap(last, other);
    }
}
