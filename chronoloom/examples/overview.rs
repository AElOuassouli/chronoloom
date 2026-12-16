//! A room: two point sequences and two interval sequences recorded in one batch, then
//! the instants the room ran with its door shut.
//!
//! The crate README and the guide link this example on the project site, whose overview example
//! page includes this file whole; the site's home page shows examples/home.rs instead.

use std::collections::BTreeMap;

use chronoloom::{
    Event, ObservationTime, StreamSystem, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent,
    TimePointSequence, Value,
};

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The ticks are seconds here: the caller's choice, chronoloom never interprets them.
    let temperature = TimePointSequence::<f64>::new("temperature");

    let mut room = StreamSystem::batch();
    room.insert_stream(temperature)?;
    room.insert_stream(TimePointSequence::<String>::new("log"))?;
    room.insert_stream(TimeIntervalSequence::new("running"))?;
    room.insert_stream(TimeIntervalSequence::new("door_open"))?;

    let temperatures = vec![point(0, 20.0), point(5, 22.0), point(10, 21.0)];
    let log = vec![point(4, "door opened"), point(14, "door opened")];
    let running = vec![interval(2, Some(10)), interval(12, Some(24))];
    // The door opened at 14 and has not closed yet.
    let door_open = vec![interval(4, Some(6)), interval(14, None)];
    room.record_batch(BTreeMap::from([
        ("temperature".to_owned(), temperatures),
        ("log".to_owned(), log),
        ("running".to_owned(), running),
        ("door_open".to_owned(), door_open),
    ]))?;

    // The room was recording from its first event to its last, unless told
    // otherwise, and every stream shares that: from 0 to 24. The temperature
    // is known at 11, between its samples, and nothing is known at 24.
    assert_eq!(room.observation_time(), Some(ObservationTime::new(0, 24)?));
    let temperature = room
        .points::<f64>("temperature")
        .ok_or("no temperature sequence")?;
    assert!(temperature.is_observed(11) && !temperature.is_observed(24));

    let running = room.intervals("running").ok_or("no running timeline")?;
    let door_open = room.intervals("door_open").ok_or("no door_open timeline")?;
    assert_eq!(door_open.open_start(), Some(14));
    let shut_and_running = running.intersection(&door_open.complement());

    let spans: Vec<_> = shut_and_running
        .iter()
        .map(TimeIntervalEvent::bounds)
        .collect();
    assert_eq!(spans, [(2, 4), (6, 10), (12, 14)]);
    // Active at 3, inactive at 5 and 22 (the door is open, still open at 22),
    // unknown at 30 (the room was no longer recording).
    assert!(shut_and_running.contains(3) && shut_and_running.is_observed(3));
    assert!(!shut_and_running.contains(5) && shut_and_running.is_observed(5));
    assert!(!shut_and_running.contains(22) && shut_and_running.is_observed(22));
    assert!(!shut_and_running.contains(30) && !shut_and_running.is_observed(30));
    Ok(())
}
