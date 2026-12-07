//! The minimal core as a whole: a system of streams in either mode, and
//! format 2 documents.
#![cfg(feature = "serde")]

#[path = "common/random.rs"]
mod common;
#[path = "common/streams.rs"]
mod streams;

use serde_json::json;

use chronoloom::stream_system::{DatasetMode, StreamSystem};
use chronoloom::{Extent, TimeIntervalSequence};

use common::{bounds, for_each_seed, property_cases, span};
use streams::{empty_streams, stream, updates};

const MODES: [DatasetMode; 2] = [DatasetMode::Batch, DatasetMode::Live];

fn round_trip(system: &StreamSystem) -> StreamSystem {
    let text = serde_json::to_string(system).expect("a system serialises");
    serde_json::from_str(&text).expect("a saved system loads")
}

/// The empty input streams of the generator, in `mode`.
fn inputs_in(mode: DatasetMode) -> StreamSystem {
    let mut system = empty_streams();
    system.set_mode(mode);
    system
}

// ----------------------------------------------------------------- modes

#[test]
fn both_modes_save_the_same_format_2_document_but_for_the_mode_and_load_it_back() {
    for_each_seed(property_cases(), |random, _| {
        let stream = stream(random);
        let (mut live, mut batch) = (inputs_in(DatasetMode::Live), inputs_in(DatasetMode::Batch));
        for (for_live, for_batch) in updates(random, &stream) {
            assert_eq!(live.update(for_live), batch.update(for_batch));
        }
        if stream.from < stream.horizon {
            let window = Extent::from_spans(vec![span(stream.from, stream.horizon)]);
            assert_eq!(live.observe(&window), batch.observe(&window));
        }

        let saved_live = serde_json::to_value(&live).unwrap();
        let mut saved_batch = serde_json::to_value(&batch).unwrap();
        assert_eq!(saved_live["format"], 3);
        assert_eq!(saved_live["mode"], "live");
        assert_eq!(saved_batch["mode"], "batch");
        saved_batch["mode"] = json!("live");
        assert_eq!(saved_live, saved_batch);

        for system in [&live, &batch] {
            let loaded = round_trip(system);
            assert_eq!(&loaded, system);
            assert_eq!(loaded.mode(), system.mode());
        }
    });
}

#[test]
fn a_format_1_document_is_refused_in_both_modes() {
    for mode in MODES {
        let mut system = StreamSystem::batch();
        system.set_mode(mode);
        system
            .insert_stream(
                "door",
                TimeIntervalSequence::from_spans("door", vec![span(0, 5)]),
            )
            .unwrap();
        let loaded = round_trip(&system);
        assert_eq!(loaded, system);
        assert_eq!(bounds(loaded.intervals("door").unwrap()), [(0, 5)]);

        let mut old = serde_json::to_value(&system).unwrap();
        old["format"] = json!(1);
        let message = serde_json::from_value::<StreamSystem>(old)
            .expect_err("a format 1 document is refused")
            .to_string();
        assert!(
            message.contains("unsupported format version 1"),
            "{mode:?}: {message}"
        );
    }
}
