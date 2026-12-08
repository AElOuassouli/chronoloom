//! The JSON Schema of the processor document, behind the `json-schema` feature:
//! a fixture that fails on any change, and refusals that show the schema is not
//! vacuous. That the schema accepts every document the round-trip tests write is
//! checked in `serialisation.rs`, next to the generators.
#![cfg(feature = "json-schema")]

#[path = "common/schema_validator.rs"]
mod validator;

use serde_json::{json, Value as Json};

use chronoloom::serialisation::processor_json_schema;
use chronoloom::{Condition, DType, Formula, Input, Pattern, Processor};

const FIXTURE: &str = "tests/fixtures/processor.schema.json";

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

#[test]
fn the_schema_matches_its_fixture() {
    let schema = without_prose(&processor_json_schema());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);

    if std::env::var_os("CHRONOLOOM_UPDATE_SCHEMA").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }

    let stored = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{FIXTURE} is missing; see the serialisation module"));
    let stored: Json = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        schema, stored,
        "the processor schema changed. Decide whether the format version must change, then \
         run the tests again with CHRONOLOOM_UPDATE_SCHEMA=1 to rewrite {FIXTURE}"
    );
}

#[test]
fn the_schema_is_the_same_every_time() {
    assert_eq!(processor_json_schema(), processor_json_schema());
}

fn problems(document: &Json) -> Vec<String> {
    validator::validate(&processor_json_schema(), document)
}

fn written(processor: &Processor) -> Json {
    serde_json::to_value(processor).unwrap()
}

#[test]
fn the_schema_accepts_a_document_with_declared_inputs() {
    let presence = Processor::new("presence", "presence", Formula::state("timeline"))
        .with_input("timeline", Input::Timeline)
        .with_input("log", Input::Points(DType::Text));
    let busy = Processor::new(
        "busy",
        "busy",
        Formula::while_matching(Pattern::new("floats", Condition::Greater(5.0))),
    )
    .with_input("floats", Input::Points(DType::Float));

    for processor in [presence, busy] {
        let document = written(&processor);
        assert!(document["inputs"].is_array());
        assert_eq!(problems(&document), Vec::<String>::new());
    }

    let empty = written(&Processor::new("a", "a", Formula::state("b")));
    assert!(empty.get("inputs").is_none());
    assert_eq!(problems(&empty), Vec::<String>::new());
}

#[test]
fn the_schema_accepts_a_pattern_of_every_value_type() {
    let patterns = [
        Pattern::new("a", Condition::Equals(1.5_f64)),
        Pattern::new("a", Condition::Equals(1_i64)),
        Pattern::new("a", Condition::Equals(true)),
        Pattern::new("a", Condition::Equals(String::from("text"))),
    ];
    for pattern in patterns {
        let processor = Processor::new("b", "b", Formula::occurs(pattern));
        assert_eq!(problems(&written(&processor)), Vec::<String>::new());
    }
}

#[test]
fn the_schema_refuses_what_a_reader_refuses() {
    let output = |formula: Json| json!({"format": 3, "id": "a", "output": "a", "formula": formula});
    let pattern = |extra: Json| {
        let mut base = json!({"stream": "k", "type": "integer", "condition": {"equals": 1}});
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        output(json!({"state": {"occurs": base}}))
    };

    assert_eq!(problems(&pattern(json!({}))), Vec::<String>::new());

    let refused = [
        json!({"format": 1, "id": "a", "output": "a", "formula": {"state": {"state": "b"}}}),
        json!({"format": 3, "output": "a", "formula": {"state": {"state": "b"}}}),
        json!({"id": "a", "output": "a", "formula": {"state": {"state": "b"}}}),
        json!({"format": 3, "id": "a", "output": "a"}),
        json!({"format": 3, "id": "a", "formula": {"state": {"state": "b"}}}),
        json!({"format": 3, "id": "a", "output": 5, "formula": {"state": {"state": "a"}}}),
        json!({"format": 3, "id": "a", "output": "a", "inputs": [{"stream": "b", "input": "points"}],
               "formula": {"state": {"state": "b"}}}),
        json!({"format": 3, "id": "a", "output": "a", "inputs": [{"stream": "b", "input": {"points": "edge"}}],
               "formula": {"state": {"state": "b"}}}),
        output(json!({"state": {"nonsense": 1}})),
        pattern(json!({"type": "char"})),
        pattern(json!({"type": "value"})),
        pattern(json!({"type": "edge", "condition": {"equals": "start"}})),
        json!({"format": 3, "id": "a", "output": "a", "inputs": [{"stream": "b", "input": "edges"}],
               "formula": {"state": {"state": "b"}}}),
        json!({"format": 3, "id": "a", "output": "a", "formula": {"events": {"edges": {"state": "b"}}}}),
        pattern(json!({"condition": {"equals": "one"}})),
        pattern(json!({"condition": {"sideways": 1}})),
        pattern(json!({"stream": 7})),
        output(json!({"state": {"while": {
            "pattern": {"stream": "k", "type": "integer", "condition": "any"},
            "timeout": "soon"
        }}})),
        output(json!({"events": {"project": {"stream": "a", "path": "p", "into": "integer"}}})),
        output(json!({"events": {"changes": {"stream": 7}}})),
        output(
            json!({"per_entity": {"by": {"stream": "r", "path": "id"}, "formula": {"state": "b"}}}),
        ),
    ];
    for document in &refused {
        assert!(
            !problems(document).is_empty(),
            "the schema accepts {document}"
        );
    }

    // And the same document that is valid but for the one change.
    let valid_changes = output(json!({"events": {"changes": {"stream": "a"}}}));
    assert_eq!(problems(&valid_changes), Vec::<String>::new());
}

/// The lines of the first code block after `heading`, without the fences.
fn first_block(lines: impl Iterator<Item = String>, heading: &str, fence: &str) -> Vec<String> {
    lines
        .skip_while(|line| line != heading)
        .skip_while(|line| line != fence)
        .skip(1)
        .take_while(|line| line != "```")
        .collect()
}

#[test]
fn the_guide_example_is_the_doctest_of_the_serialisation_module() {
    let guide = include_str!("../guide/saving-and-loading.md")
        .lines()
        .map(str::to_owned);
    let module = include_str!("../src/serialisation/mod.rs")
        .lines()
        .map(|line| line.strip_prefix("//!").unwrap_or(line))
        .map(|line| line.strip_prefix(' ').unwrap_or(line).to_owned());

    let documented = first_block(guide, "## A JSON Schema", "```rust,ignore");
    // The lines of the doctest that only gate it on the feature are hidden.
    let tested: Vec<String> = first_block(module, "# JSON Schema", "```")
        .into_iter()
        .filter(|line| !line.starts_with("# "))
        .collect();

    assert!(!documented.is_empty());
    assert_eq!(documented, tested);
}
