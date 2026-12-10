//! The minimal core as a whole: a system of streams in either mode, and
//! their saved descriptions.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;

use serde_json::json;

use chronoloom::stream_system::{DatasetMode, StreamSystem, SystemDescription};
use chronoloom::{ObservationTime, TimeIntervalSequence};

use common::{bounds, for_each_seed, property_cases, span};
use streams::{empty_streams, stream, updates};

const MODES: [DatasetMode; 2] = [DatasetMode::Batch, DatasetMode::Live];

/// The system built back from the description of `system`, saved and loaded.
fn round_trip(system: &StreamSystem) -> StreamSystem {
    let text = serde_json::to_string(&system.description()).expect("a description serialises");
    let description: SystemDescription =
        serde_json::from_str(&text).expect("a saved description loads");
    StreamSystem::from_description(&description).expect("a description builds a system")
}

/// The empty input streams of the generator, in `mode`.
fn inputs_in(mode: DatasetMode) -> StreamSystem {
    let mut system = empty_streams();
    system.set_mode(mode);
    system
}

// ----------------------------------------------------------------- modes

#[test]
fn both_modes_save_the_same_description_but_for_the_mode_and_load_it_back() {
    for_each_seed(property_cases(), |random, _| {
        let stream = stream(random);
        let (mut live, mut batch) = (inputs_in(DatasetMode::Live), inputs_in(DatasetMode::Batch));
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(live.record_batch(for_live), batch.record_batch(for_batch));
        }
        if stream.from < stream.horizon {
            let window = ObservationTime::new(stream.from, stream.horizon).unwrap();
            assert_eq!(live.observe(&window), batch.observe(&window));
        }

        let saved_live = serde_json::to_value(live.description()).unwrap();
        let mut saved_batch = serde_json::to_value(batch.description()).unwrap();
        assert!(saved_live.get("format").is_none(), "{saved_live}");
        assert_eq!(saved_live["mode"], "live");
        assert_eq!(saved_batch["mode"], "batch");
        saved_batch["mode"] = json!("live");
        assert_eq!(saved_live, saved_batch);

        for system in [&live, &batch] {
            let loaded = round_trip(system);
            assert_eq!(loaded.description(), system.description());
            assert_eq!(loaded.mode(), system.mode());
        }
    });
}

#[test]
fn a_system_description_loads_back_in_both_modes() {
    for mode in MODES {
        let mut system = StreamSystem::batch();
        system.set_mode(mode);
        system
            .insert_stream(TimeIntervalSequence::from_spans("door", vec![span(0, 5)]))
            .unwrap();
        let loaded = round_trip(&system);
        assert_eq!(loaded.description(), system.description());
        assert_eq!(loaded.mode(), mode);
        assert!(bounds(loaded.intervals("door").unwrap()).is_empty());
    }
}
