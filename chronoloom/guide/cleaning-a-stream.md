# Cleaning a stream

A recorded stream always stays as it was recorded: no processor rewrites it,
and a processor reading its own output is `ProcessError::Cycle`. Cleaning or
filtering a stream is a processor writing a new stream, such as
`motion.clean`, evaluated over the system and inserted under its own label.

```rust
use std::collections::BTreeMap;

use chronoloom::{Condition, Event, Events, Pattern, Processor, StreamSystem};
use chronoloom::{TimePointEvent, TimePointSequence, Value};

let mut room = StreamSystem::batch();
room.insert_stream(TimePointSequence::<String>::new("motion")).unwrap();

room.record_batch(BTreeMap::from([("motion".to_owned(), vec![
    Event::Point(TimePointEvent::new(1, Value::from("noise"))),
    Event::Point(TimePointEvent::new(2, Value::from("start"))),
])])).unwrap();

let clean = Processor::new(
    "motion.clean",
    "motion.clean",
    Events::Matching(Pattern::new("motion", Condition::NotEquals("noise".to_owned()))),
);
let mut output = clean.evaluate(&room).unwrap();
output.set_label(clean.output());
room.insert_stream(output).unwrap();

assert_eq!(room.points::<String>("motion").unwrap().len(), 2);
assert_eq!(room.points::<String>("motion.clean").unwrap().len(), 1);
```
