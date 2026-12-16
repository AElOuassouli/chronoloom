//! Processing end to end: a room records motion and temperature, then
//! derives four streams from them, each printed with its notation, its JSON
//! form and its points or spans.
//!
//! Run with `cargo run --features serde --example processing`. The ticks are
//! seconds here: the caller's choice, chronoloom never interprets them.

use std::collections::BTreeMap;
use std::error::Error;

use chronoloom::expression::Expression;
use chronoloom::{
    Event, ObservationTime, StreamSystem, TimeIntervalEvent, TimePointEvent, TimePointSequence,
    Value,
};

fn point(timestamp: i64, value: impl Into<Value>) -> Event {
    Event::Point(TimePointEvent::new(timestamp, value.into()))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut room = StreamSystem::batch();
    room.insert_stream(TimePointSequence::<String>::new("motion"))?;
    room.insert_stream(TimePointSequence::<f64>::new("temperature"))?;

    // The motion sensor reports when movement starts and ends. Look at 9, 30
    // and 53 (an end that closes nothing), at 15, 41, 58 and 59 (a start while
    // movement is already going on) and at 56 (a start never closed).
    let motion: [(i64, &str); 20] = [
        (2, "start"),
        (6, "end"),
        (9, "end"),
        (12, "start"),
        (15, "start"),
        (20, "end"),
        (24, "start"),
        (27, "end"),
        (30, "end"),
        (33, "start"),
        (36, "end"),
        (39, "start"),
        (41, "start"),
        (44, "end"),
        (47, "start"),
        (50, "end"),
        (53, "end"),
        (56, "start"),
        (58, "start"),
        (59, "start"),
    ];
    // One reading every 3 seconds: above 30 at 15, 18, 33, 39 and 57, below
    // 25 at 0 to 9, 27 and 45 to 54, in between elsewhere; 30.0 at 36 is not
    // above 30. The readings at 0, 3, 48 and 51 are in [5, 10); 10.0 at 54 is
    // not.
    let temperature: [(i64, f64); 20] = [
        (0, 7.0),
        (3, 8.5),
        (6, 12.0),
        (9, 20.0),
        (12, 26.0),
        (15, 31.0),
        (18, 33.5),
        (21, 29.0),
        (24, 27.0),
        (27, 24.0),
        (30, 28.0),
        (33, 32.0),
        (36, 30.0),
        (39, 35.0),
        (42, 26.0),
        (45, 22.0),
        (48, 9.5),
        (51, 5.0),
        (54, 10.0),
        (57, 31.5),
    ];
    room.record_batch(BTreeMap::from([
        (
            "motion".to_owned(),
            motion.iter().map(|&(at, value)| point(at, value)).collect(),
        ),
        (
            "temperature".to_owned(),
            temperature
                .iter()
                .map(|&(at, value)| point(at, value))
                .collect(),
        ),
    ]))?;
    room.set_observation_time(ObservationTime::new(0, 60)?)?;

    println!("Input");
    println!("{:>6}  {:<8}  {:>11}", "time", "motion", "temperature");
    let mut instants: Vec<i64> = motion
        .iter()
        .map(|&(at, _)| at)
        .chain(temperature.iter().map(|&(at, _)| at))
        .collect();
    instants.sort_unstable();
    instants.dedup();
    for at in instants {
        let motion_at = motion
            .iter()
            .find(|&&(instant, _)| instant == at)
            .map_or("", |&(_, value)| value);
        let temperature_at = temperature
            .iter()
            .find(|&&(instant, _)| instant == at)
            .map_or_else(String::new, |&(_, value)| format!("{value:.1}"));
        println!("{at:>6}  {motion_at:<8}  {temperature_at:>11}");
    }

    let motion = Expression::leaf("motion");
    let temperature = Expression::leaf("temperature");
    let moving =
        Expression::state_active_between(motion.clone().equals("start"), motion.equals("end"));
    let hot = Expression::state_active_between(
        temperature.clone().greater(30.0),
        temperature.clone().less(25.0),
    );
    let mild = temperature.within(5.0, 10.0);
    // Outputs do not read each other, so `moving and hot` is written with the
    // two expressions themselves rather than the names `moving` and `hot`.
    let moving_and_hot = moving.clone().and(hot.clone());
    let outputs = [
        ("moving", moving),
        ("hot", hot),
        ("mild", mild),
        ("moving and hot", moving_and_hot),
    ];
    for (name, expression) in &outputs {
        println!();
        println!("{name}");
        println!("  notation  {expression}");
        let json = serde_json::to_string(expression)?;
        println!("  JSON      {json}");
        let loaded: Expression = serde_json::from_str(&json)?;
        if &loaded != expression {
            return Err(format!("{name}: the JSON form does not load back equal").into());
        }
        println!("            loads back equal");
    }
    room.derive(
        outputs
            .iter()
            .map(|(name, expression)| ((*name).to_owned(), expression.clone())),
    )?;

    let spans = |label: &str| -> Result<Vec<(i64, i64)>, String> {
        let sequence = room
            .intervals(label)
            .ok_or_else(|| format!("no interval sequence {label}"))?;
        Ok(sequence.iter().map(TimeIntervalEvent::bounds).collect())
    };
    let print_spans = |label: &str, spans: &[(i64, i64)]| {
        let written: Vec<String> = spans
            .iter()
            .map(|(start, end)| format!("[{start}, {end})"))
            .collect();
        println!("{label:>16}  {}", written.join(" "));
    };
    println!();
    println!("Results");

    // A span from each start to the next end. The end at 9 closes nothing,
    // the start at 15 changes nothing ([12, 20) starts at 12), and the start
    // at 56 is never closed, so it gives no span.
    let moving = spans("moving")?;
    print_spans("moving", &moving);
    assert_eq!(
        moving,
        [(2, 6), (12, 20), (24, 27), (33, 36), (39, 44), (47, 50)]
    );

    // Hot from a reading above 30 to the next below 25: 31.0 at 15 to 24.0
    // at 27, 32.0 at 33 to 22.0 at 45. Above 30 at 57 opens a span never
    // closed, which gives none; the readings below 25 before 15 close
    // nothing.
    let hot = spans("hot")?;
    print_spans("hot", &hot);
    assert_eq!(hot, [(15, 27), (33, 45)]);

    // Points, not spans: the readings in [5, 10), 5.0 at 51 kept and 10.0 at
    // 54 left out.
    let mild: Vec<(i64, f64)> = room
        .points::<f64>("mild")
        .ok_or("no point sequence mild")?
        .iter()
        .map(|reading| (reading.timestamp(), *reading.value()))
        .collect();
    let written: Vec<String> = mild
        .iter()
        .map(|(at, value)| format!("{at}: {value:.1}"))
        .collect();
    println!("{:>16}  {}", "mild", written.join(", "));
    assert_eq!(mild, [(0, 7.0), (3, 8.5), (48, 9.5), (51, 5.0)]);

    // Where both hold: moving cut to the hot spans [15, 27) and [33, 45).
    let moving_and_hot = spans("moving and hot")?;
    print_spans("moving and hot", &moving_and_hot);
    assert_eq!(moving_and_hot, [(15, 20), (24, 27), (33, 36), (39, 44)]);
    Ok(())
}
