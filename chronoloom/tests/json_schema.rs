//! The JSON Schemas of the description documents, behind the `json-schema`
//! feature: fixtures that fail on any change, the documents the descriptions
//! write accepted, and refusals that show the schemas are not vacuous.
#![cfg(feature = "json-schema")]

#[path = "common/random.rs"]
mod common;
#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::configuration::{sequence_description_json_schema, system_description_json_schema};
use chronoloom::stream_system::DatasetMode;
use chronoloom::{DType, ObservationTime, SequenceDescription, SystemDescription, Unit};

use common::{for_each_seed, observation_time, property_cases};

const SEQUENCE_FIXTURE: &str = "tests/fixtures/sequence_description.schema.json";
const SYSTEM_FIXTURE: &str = "tests/fixtures/system_description.schema.json";

/// The schema without its descriptions, which come from the documentation:
/// rewording a comment must not look like a change of the format.
fn without_prose(schema: &Json) -> Json {
    match schema {
        Json::Object(fields) => Json::Object(
            fields
                .iter()
                .filter(|(name, value)| {
                    !(matches!(name.as_str(), "description" | "title") && value.is_string())
                })
                .map(|(name, value)| (name.clone(), without_prose(value)))
                .collect(),
        ),
        Json::Array(items) => Json::Array(items.iter().map(without_prose).collect()),
        other => other.clone(),
    }
}

/// Check `schema` against the fixture at `fixture`, or rewrite the fixture
/// when `CHRONOLOOM_UPDATE_SCHEMA` is set.
fn assert_matches_fixture(schema: &Json, fixture: &str) {
    let schema = without_prose(schema);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);

    if std::env::var_os("CHRONOLOOM_UPDATE_SCHEMA").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }

    let stored = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("{fixture} is missing; run the tests with CHRONOLOOM_UPDATE_SCHEMA=1 to write it")
    });
    let stored: Json = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        schema, stored,
        "the schema changed. Check the change is meant, then run the tests again with \
         CHRONOLOOM_UPDATE_SCHEMA=1 to rewrite {fixture}"
    );
}

#[test]
fn the_schemas_match_their_fixtures() {
    assert_matches_fixture(&sequence_description_json_schema(), SEQUENCE_FIXTURE);
    assert_matches_fixture(&system_description_json_schema(), SYSTEM_FIXTURE);
}

#[test]
fn the_schemas_are_the_same_every_time() {
    assert_eq!(
        sequence_description_json_schema(),
        sequence_description_json_schema()
    );
    assert_eq!(
        system_description_json_schema(),
        system_description_json_schema()
    );
}

fn sequence_problems(document: &Json) -> Vec<String> {
    validator::validate(&sequence_description_json_schema(), document)
}

fn system_problems(document: &Json) -> Vec<String> {
    validator::validate(&system_description_json_schema(), document)
}

const DTYPES: [Option<DType>; 5] = [
    Some(DType::Bool),
    Some(DType::Integer),
    Some(DType::Float),
    Some(DType::Text),
    None,
];

const UNITS: [Option<Unit>; 3] = [None, Some(Unit::Seconds), Some(Unit::Milliseconds)];

#[test]
fn the_schemas_accept_every_description_written() {
    for_each_seed(property_cases(), |random, _| {
        let observed = observation_time(random);
        let streams: Vec<SequenceDescription> = (0..random.below(5))
            .map(|index| {
                SequenceDescription::new(
                    format!("stream {index}"),
                    DTYPES[random.below(5) as usize],
                    UNITS[random.below(3) as usize],
                    observed,
                )
            })
            .collect();
        for stream in &streams {
            let document = serde_json::to_value(stream).unwrap();
            assert_eq!(
                sequence_problems(&document),
                Vec::<String>::new(),
                "{document}"
            );
        }
        let mode = if random.chance(1, 2) {
            DatasetMode::Batch
        } else {
            DatasetMode::Live
        };
        let document =
            serde_json::to_value(SystemDescription::new(mode, observed, streams)).unwrap();
        assert_eq!(
            system_problems(&document),
            Vec::<String>::new(),
            "{document}"
        );
    });
}

#[test]
fn the_schemas_accept_what_a_reader_reads_beyond_what_is_written() {
    let null_fields =
        json!({"label": "p", "type": "integer", "unit": null, "observation_time": null});
    assert_eq!(sequence_problems(&null_fields), Vec::<String>::new());
    let everything = serde_json::to_value(ObservationTime::everything()).unwrap();
    let stream_observed = json!({"mode": "batch", "observation_time": everything,
        "streams": [{"label": "p", "type": "bool", "observation_time": everything}]});
    assert_eq!(system_problems(&stream_observed), Vec::<String>::new());
}

#[test]
fn the_sequence_schema_refuses_what_a_reader_refuses() {
    let refused = [
        json!({"type": "integer"}),
        json!({"label": "p"}),
        json!({"label": 5, "type": "integer"}),
        json!({"label": "p", "type": "complex"}),
        json!({"label": "p", "type": 1}),
        json!({"label": "p", "type": "f64"}),
        json!({"label": "p", "type": "intervals", "unit": "minutes"}),
        json!({"label": "p", "type": "intervals", "observation_time": [0]}),
        json!({"label": "p", "type": "intervals", "observation_time": [0, 1, 2]}),
        json!({"label": "p", "type": "intervals", "observation_time": [0, "end"]}),
        json!({"label": "p", "type": "intervals", "observation_time": {"start": 0, "end": 1}}),
        json!(["p", "integer"]),
    ];
    for document in &refused {
        assert!(
            !sequence_problems(document).is_empty(),
            "the schema accepts {document}"
        );
    }
}

#[test]
fn the_system_schema_refuses_what_a_reader_refuses() {
    let refused = [
        json!({"streams": []}),
        json!({"mode": "batch"}),
        json!({"mode": "streaming", "streams": []}),
        json!({"mode": "batch", "streams": {}}),
        json!({"mode": "batch", "observation_time": [3], "streams": []}),
        json!({"mode": "batch", "streams": [{"label": "p", "type": "complex"}]}),
        json!({"mode": "batch", "streams": [{"type": "integer"}]}),
    ];
    for document in &refused {
        assert!(
            !system_problems(document).is_empty(),
            "the schema accepts {document}"
        );
    }
}
