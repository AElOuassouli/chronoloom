//! A system shaped like a real sensor dataset: one building, sensors filed under
//! their labels. Each test checks one way such a dataset is built or used.
//!
//! The clock is in seconds from the start of the recording, which spans
//! `[0, 600)`.

use chronoloom::{
    ObservationTime, StreamSystem, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent,
    TimePointSequence,
};

const MOTION: &str = "motion events";
const OCCUPANCY: &str = "people counted";
const CROSSINGS: &str = "door crossings";
const FIRST_AGENT: &str = "agent 1 present";
const SECOND_AGENT: &str = "agent 2 present";

fn span(start: i64, end: i64) -> TimeIntervalEvent<()> {
    TimeIntervalEvent::span(start, end).unwrap()
}

fn recording() -> ObservationTime {
    ObservationTime::new(0, 600).unwrap()
}

fn bounds(timeline: &TimeIntervalSequence) -> Vec<(i64, i64)> {
    timeline.iter().map(|span| span.bounds()).collect()
}

fn observed_bounds(observation_time: Option<ObservationTime>) -> Vec<(i64, i64)> {
    observation_time
        .map(|observed| (observed.start(), observed.end()))
        .into_iter()
        .collect()
}

fn text(pairs: &[(i64, &str)]) -> Vec<TimePointEvent<String>> {
    pairs
        .iter()
        .map(|(timestamp, value)| TimePointEvent::new(*timestamp, String::from(*value)))
        .collect()
}

fn timestamps<T>(sequence: &TimePointSequence<T>) -> Vec<i64> {
    sequence.iter().map(|event| event.timestamp()).collect()
}

/// Motion starts and ends are stated outright.
fn motion_points() -> TimePointSequence<String> {
    TimePointSequence::from_events(
        MOTION,
        text(&[
            (100, "motion_start"),
            (250, "motion_end"),
            (400, "motion_start"),
            (460, "motion_end"),
        ]),
    )
    .with_observation_time(recording())
}

/// People counted in a room every minute.
fn occupancy_points() -> TimePointSequence<i64> {
    let counts = [2, 4, 6, 8, 7, 5, 3, 6, 9];
    let events = counts
        .iter()
        .enumerate()
        .map(|(index, count)| TimePointEvent::new(60 * index as i64, *count))
        .collect();
    TimePointSequence::from_events(OCCUPANCY, events).with_observation_time(recording())
}

fn crossing_points() -> TimePointSequence<String> {
    TimePointSequence::from_events(
        CROSSINGS,
        text(&[
            (50, "in"),
            (50, "out"),
            (50, "in"),
            (120, "out"),
            (30, "in"),
        ]),
    )
    .with_observation_time(recording())
}

fn agent_timeline(label: &str, start: i64, end: i64) -> TimeIntervalSequence {
    TimeIntervalSequence::from_spans(label, vec![span(start, end)])
        .with_observation_time(recording())
}

/// One building, every sensor of a dataset at once.
fn building() -> StreamSystem {
    let mut system = StreamSystem::batch();
    system.insert_stream(motion_points()).unwrap();
    system.insert_stream(occupancy_points()).unwrap();
    system.insert_stream(crossing_points()).unwrap();
    system
        .insert_stream(agent_timeline(FIRST_AGENT, 0, 300))
        .unwrap();
    system
        .insert_stream(agent_timeline(SECOND_AGENT, 200, 500))
        .unwrap();
    system
}

#[test]
fn crossings_keep_their_timing_and_the_insertion_order_of_ties() {
    let system = building();
    let crossings = system.points::<String>(CROSSINGS).unwrap();

    // Added out of time order; stored in time order.
    assert_eq!(timestamps(crossings), [30, 50, 50, 50, 120]);
    // The three events at one instant keep the order they were added in.
    let tied: Vec<&str> = crossings
        .get(50)
        .iter()
        .map(|event| event.value().as_str())
        .collect();
    assert_eq!(tied, ["in", "out", "in"]);
}

#[test]
fn a_dataset_stopped_early_is_not_observed_after_the_stop() {
    let mut system = building();
    let stopped_at = 450;
    system
        .observe(&ObservationTime::new(i64::MIN, stopped_at).unwrap())
        .unwrap();

    // Every stream ends at the stop, whatever it observed before.
    for id in system.labels() {
        let observed = system.get(id).unwrap().observation_time().unwrap();
        assert!(observed.contains(stopped_at - 1), "{id} stops too early");
        assert!(!observed.contains(stopped_at), "{id} outlives the stop");
        assert_eq!(observed.end(), stopped_at, "{id}");
    }

    // The data is cut at the stop: the second agent leaves there.
    let second = system.intervals(SECOND_AGENT).unwrap();
    assert_eq!(bounds(second), [(200, 450)]);
    assert!(!second.contains(460) && !second.is_observed(460));

    // Points after the stop are dropped, those before it stay.
    let counts = system.points::<i64>(OCCUPANCY).unwrap();
    assert_eq!(counts.len(), 8);
    assert!(counts.is_observed(420) && !counts.is_observed(480));
    assert_eq!(
        timestamps(system.points::<String>(MOTION).unwrap()),
        [100, 250, 400]
    );
}

#[test]
fn a_relabel_moves_the_stream_and_keeps_its_data() {
    let mut system = building();

    let data = timestamps(system.points::<String>(CROSSINGS).unwrap());
    system.relabel(CROSSINGS, "entrance traffic").unwrap();

    // The data stays; the stream is now under its new label.
    assert!(system.get(CROSSINGS).is_none());
    assert_eq!(
        system.get("entrance traffic").unwrap().label(),
        "entrance traffic"
    );
    assert_eq!(
        timestamps(system.points::<String>("entrance traffic").unwrap()),
        data
    );

    // A clone carries it all, and equality sees it.
    let copy = system.clone();
    assert_eq!(copy, system);
    system.relabel("entrance traffic", "door traffic").unwrap();
    assert_ne!(copy, system);
}

#[test]
fn a_playback_window_slices_every_stream_and_keeps_what_describes_them() {
    let mut system = building();
    system.relabel(MOTION, "movement events").unwrap();

    let window = system.slice(100..400);

    assert!(window.labels().eq(system.labels()));
    for id in system.labels() {
        assert_eq!(
            window.get(id).unwrap().label(),
            system.get(id).unwrap().label(),
            "{id}"
        );
        // Every stream is observed over the window and nowhere else.
        let observed = window.get(id).unwrap().observation_time();
        assert_eq!(observed_bounds(observed), [(100, 400)], "{id}");
    }

    assert_eq!(
        timestamps(window.points::<String>("movement events").unwrap()),
        [100, 250]
    );
    assert_eq!(
        timestamps(window.points::<String>(CROSSINGS).unwrap()),
        [120]
    );
    assert_eq!(
        timestamps(window.points::<i64>(OCCUPANCY).unwrap()),
        [120, 180, 240, 300, 360]
    );
    assert_eq!(bounds(window.intervals(FIRST_AGENT).unwrap()), [(100, 300)]);
    assert_eq!(
        bounds(window.intervals(SECOND_AGENT).unwrap()),
        [(200, 400)]
    );

    // The original is untouched.
    assert_eq!(
        bounds(system.intervals(SECOND_AGENT).unwrap()),
        [(200, 500)]
    );
}
