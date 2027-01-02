//! Saving and loading: a room saved to a folder of Parquet files and loaded
//! back, as a system and as a set of sequences, and one of its streams saved
//! to a file of its own.
//!
//! Run with `cargo run --features parquet --example files`. It leaves the
//! files in the temporary folder, at the paths it prints, to be opened with
//! other tools. The ticks are seconds here: the caller's choice, chronoloom
//! never interprets them.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chronoloom::{
    io, Event, Sequence, StreamSystem, TimeIntervalSequence, TimePointEvent, TimePointSequence,
    Value,
};

/// The bits of the NaN the temperature sensor gives when it fails: not those
/// of `f64::NAN`, to show that the files keep them.
const SENSOR_FAILURE: u64 = 0x7ff8_0000_0000_0bad;

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

const fn interval(start: i64, end: Option<i64>) -> Event {
    Event::Interval { start, end }
}

/// A room of four streams, one of them without events.
fn room() -> Result<StreamSystem, Box<dyn Error>> {
    let mut room = StreamSystem::batch();
    room.insert_stream(TimePointSequence::<String>::new("motion"))?;
    room.insert_stream(TimePointSequence::<f64>::new("temperature"))?;
    room.insert_stream(TimeIntervalSequence::new("door/open"))?;
    room.insert_stream(TimePointSequence::<bool>::new("alarm"))?;

    let motion = vec![point(2, "start"), point(8, "end"), point(15, "start")];
    let failure = f64::from_bits(SENSOR_FAILURE);
    let temperature = vec![point(0, 20.0), point(5, failure), point(10, 21.5)];
    // The door opened at 14 and has not closed yet.
    let door_open = vec![interval(4, Some(6)), interval(14, None)];
    room.record_batch(BTreeMap::from([
        ("motion".to_owned(), motion),
        ("temperature".to_owned(), temperature),
        ("door/open".to_owned(), door_open),
    ]))?;
    Ok(room)
}

/// Whether two events are the same, a float by its bits: a NaN is not equal
/// even to itself.
fn same_event(left: &Event, right: &Event) -> bool {
    if let (Event::Point(left), Event::Point(right)) = (left, right)
        && let (Value::Float(left_value), Value::Float(right_value)) = (left.value(), right.value())
    {
        return left.timestamp() == right.timestamp()
            && left_value.to_bits() == right_value.to_bits();
    }
    left == right
}

/// Asserts that `back` is `sequence`: its description and its events.
fn assert_same(back: &Sequence, sequence: &Sequence) {
    assert_eq!(back.description(), sequence.description());
    let (back, events) = (back.events(), sequence.events());
    assert!(
        back.len() == events.len()
            && back
                .iter()
                .zip(&events)
                .all(|(left, right)| same_event(left, right)),
        "{back:?} is not {events:?}"
    );
}

/// A new folder in the temporary folder.
fn fresh_folder() -> Result<PathBuf, Box<dyn Error>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let name = format!("chronoloom-files-{}-{now}", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::create_dir(&path)?;
    Ok(path)
}

/// The names of the files in `folder`, sorted.
fn listing(folder: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, std::io::Error>>()?;
    names.sort();
    Ok(names)
}

fn main() -> Result<(), Box<dyn Error>> {
    let room = room()?;
    let parent = fresh_folder()?;

    let folder = parent.join("room");
    io::parquet::save_system(&room, &folder)?;
    let names = listing(&folder)?;
    println!("the room is saved in {}", folder.display());
    for name in &names {
        println!("  {name}");
    }
    // A file per stream, the empty one included, and the system's description.
    assert_eq!(
        names,
        [
            "alarm.parquet",
            "description.json",
            "door%2Fopen.parquet",
            "motion.parquet",
            "temperature.parquet",
        ]
    );

    let system = io::parquet::load_system(&folder)?;
    assert_eq!(system.description(), room.description());
    for label in room.labels() {
        let (back, sequence) = system.get(label).zip(room.get(label)).ok_or("no stream")?;
        assert_same(back, sequence);
    }
    println!("loaded as a system: equal");

    // The sequences come in label order, as the labels of the room do.
    let sequences = io::parquet::load_sequences(&folder)?;
    assert!(sequences.iter().map(Sequence::label).eq(room.labels()));
    for back in &sequences {
        assert_same(back, room.get(back.label()).ok_or("no stream")?);
    }
    println!("loaded as a set of sequences: equal");

    let temperature = room.get("temperature").ok_or("no temperature")?;
    let file = parent.join("temperature.parquet");
    io::parquet::save_sequence(temperature, &file)?;
    let back = io::parquet::load_sequence(&file)?;
    assert_same(&back, temperature);
    println!("temperature alone, in {}: equal", file.display());

    let reading = back.events().into_iter().find_map(|event| match event {
        Event::Point(point) if point.timestamp() == 5 => f64::try_from(point.value().clone()).ok(),
        _ => None,
    });
    let bits = reading.ok_or("no reading at 5")?.to_bits();
    assert_eq!(bits, SENSOR_FAILURE);
    println!("its NaN has the same bits: {bits:#x}");
    Ok(())
}
