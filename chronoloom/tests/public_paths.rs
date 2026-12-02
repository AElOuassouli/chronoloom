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
use chronoloom::processing::{Condition, Events, Formula, Kind, Pattern, ProcessError, Recipe};
use chronoloom::sequences::attribute::{Attribute, SetOperation};
use chronoloom::sequences::interval::TimeIntervalSequence;
use chronoloom::sequences::time_point::TimePointSequence;
use chronoloom::sequences::{
    AnyPointSequence as SequencesAnyPointSequence, Kind as SequencesKind,
    PointValue as SequencesPointValue, Sequence as SequencesSequence,
};
use chronoloom::stream_system::{
    AnyPointSequence, DatasetMode, PointValue, RecordError, Sequence, StreamId, Update, UpdateError,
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
    Formula as RootFormula, Kind as RootKind, Pattern as RootPattern,
    ProcessError as RootProcessError, Processor as RootProcessor, Recipe as RootRecipe,
    StreamSystem as RootStreamSystem, Update as RootUpdate, UpdateError as RootUpdateError,
};

/// Compiling the imports above is the real assertion; this only gives the
/// harness something to run.
#[test]
fn every_public_path_resolves() {
    let _: Timestamp = 0;
}

/// The `sequences` paths are the canonical ones; the `stream_system`,
/// `processing` and crate-root paths name the same items.
#[test]
fn the_sequences_paths_name_the_same_items_as_the_old_ones() {
    fn same<T>(_: core::marker::PhantomData<T>, _: core::marker::PhantomData<T>) {}
    // Each bound implies the others only when the three paths name one trait.
    fn via_sequences<T: SequencesPointValue>() {
        via_root::<T>();
        via_stream_system::<T>();
    }
    fn via_root<T: RootPointValue>() {
        via_stream_system::<T>();
    }
    fn via_stream_system<T: PointValue>() {
        back_to_sequences::<T>();
        back_to_root::<T>();
    }
    fn back_to_sequences<T: SequencesPointValue>() {}
    fn back_to_root<T: RootPointValue>() {}

    same(
        core::marker::PhantomData::<SequencesAnyPointSequence>,
        core::marker::PhantomData::<AnyPointSequence>,
    );
    same(
        core::marker::PhantomData::<SequencesAnyPointSequence>,
        core::marker::PhantomData::<RootAnyPointSequence>,
    );
    same(
        core::marker::PhantomData::<SequencesSequence>,
        core::marker::PhantomData::<Sequence>,
    );
    same(
        core::marker::PhantomData::<SequencesSequence>,
        core::marker::PhantomData::<RootSequence>,
    );
    via_sequences::<f64>();

    let kind: SequencesKind = Kind::Float;
    let root: RootKind = kind;
    assert_eq!(root, SequencesKind::Float);
}
