//! Every public path the crate exposes still resolves.
//!
//! The modules were split into directories, which moves items between files.
//! This fails to compile if any of those moves changed a path a dependent could
//! be importing — including the deep `module::item` paths, not only the
//! re-exports at the crate root.
#![allow(unused_imports)]

use chronoloom::primitives::interval::{IntervalError, TimeIntervalEvent};
use chronoloom::primitives::time_point::TimePointEvent;
use chronoloom::primitives::Timestamp;
use chronoloom::processing::{Condition, Events, Formula, OpenEnd, Pattern, ProcessError, Recipe};
use chronoloom::sequences::attribute::{Attribute, SetOperation};
use chronoloom::sequences::interval::TimeIntervalSequence;
use chronoloom::sequences::time_point::TimePointSequence;
use chronoloom::stream_system::{
    AnyPointSequence, DatasetMode, PointValue, RecordError, Report, Sequence, StreamId, Update,
    UpdateError,
};
use chronoloom::{
    AnyPointSequence as RootAnyPointSequence, Attribute as RootAttribute,
    IntervalError as RootError, PointValue as RootPointValue, RecordError as RootRecordError,
    Sequence as RootSequence, SetOperation as RootSetOperation, StreamId as RootStreamId,
    TimeIntervalEvent as RootIntervalEvent, TimeIntervalSequence as RootIntervalSequence,
    TimePointEvent as RootPointEvent, TimePointSequence as RootPointSequence,
    Timestamp as RootTimestamp,
};
use chronoloom::{
    Condition as RootCondition, DatasetMode as RootDatasetMode, Events as RootEvents,
    Formula as RootFormula, OpenEnd as RootOpenEnd, Pattern as RootPattern,
    ProcessError as RootProcessError, Processor as RootProcessor, Recipe as RootRecipe,
    Report as RootReport, StreamSystem as RootStreamSystem, Update as RootUpdate,
    UpdateError as RootUpdateError,
};

/// Compiling the imports above is the real assertion; this only gives the
/// harness something to run.
#[test]
fn every_public_path_resolves() {
    let _: Timestamp = 0;
}
