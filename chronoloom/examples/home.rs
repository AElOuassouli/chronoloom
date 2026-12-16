//! A room: a temperature and two interval sequences recorded in one batch, then read
//! back at one instant.
//!
//! The home page of the project site shows the lines between the `home` snippet markers, and its figure
//! (site/overrides/home.html) draws these values: change them together.

use std::collections::BTreeMap;

use chronoloom::{
    Event, StreamSystem, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent,
    TimePointSequence, Value,
};

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

const fn interval(start: i64, end: i64) -> Event {
    Event::Interval {
        start,
        end: Some(end),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The ticks are seconds here: the caller's choice, chronoloom never interprets them.
    let mut room = StreamSystem::batch();
    room.insert_stream(TimePointSequence::<f64>::new("temperature"))?;
    room.insert_stream(TimeIntervalSequence::new("running"))?;
    room.insert_stream(TimeIntervalSequence::new("door_open"))?;

    // --8<-- [start:home]
    let temperatures = vec![point(0, 20.0), point(5, 22.0), point(10, 21.0)];
    let running = vec![interval(2, 10), interval(12, 24)];
    let door_open = vec![interval(4, 6), interval(14, 17)];
    room.record_batch(BTreeMap::from([
        ("temperature".to_owned(), temperatures),
        ("running".to_owned(), running),
        ("door_open".to_owned(), door_open),
    ]))?;

    let temperature = room.points::<f64>("temperature").ok_or("no temperature")?;
    let running = room.intervals("running").ok_or("no running timeline")?;
    let door_open = room.intervals("door_open").ok_or("no door_open timeline")?;

    // At 5 s: 22.0 degrees, running, and the door open from 4 to 6.
    let reading = temperature.get(5).first().map(TimePointEvent::value);
    assert_eq!(reading, Some(&22.0));
    assert!(running.contains(5));
    assert_eq!(door_open.at(5).map(TimeIntervalEvent::bounds), Some((4, 6)));
    // --8<-- [end:home]
    // A span covers its start but not its end.
    assert!(door_open.contains(4) && !door_open.contains(6));
    assert!(!running.contains(10) && !running.contains(11));
    assert_eq!(temperature.len(), 3);
    assert_eq!(running.len(), 2);
    assert_eq!(door_open.len(), 2);
    Ok(())
}
