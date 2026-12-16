//! Every public path the crate exposes still resolves.
//!
//! The modules were split into directories, which moves items between files.
//! This fails to compile if any of those moves changed a path a dependent could
//! be importing — including the deep `module::item` paths, not only the
//! re-exports at the crate root.
#![allow(unused_imports)]

#[cfg(feature = "serde")]
use chronoloom::configuration;
use chronoloom::expression::OperatorError as ExpressionOperatorError;
use chronoloom::primitives::interval::operators::{and, not, or, shift, transform};
use chronoloom::primitives::interval::{IntervalError, TimeIntervalEvent};
use chronoloom::primitives::time_point::operators::{
    and as and_points, or as or_points, shift as shift_points, SameValue, SeveralValuesError,
};
use chronoloom::primitives::time_point::TimePointEvent;
use chronoloom::primitives::{
    DType as PrimitivesDType, Event, PointValue as PrimitivesPointValue, Temporal, Timestamp,
    Value, ValueTypeError,
};
use chronoloom::sequences::interval::operators::{
    and as and_timelines, not as not_timeline, or as or_timelines, shift as shift_timeline,
    transform as transform_timeline,
};
use chronoloom::sequences::interval::TimeIntervalSequence;
use chronoloom::sequences::time_point::operators::{
    and as and_point_sequences, or as or_point_sequences, shift as shift_point_sequence,
};
use chronoloom::sequences::time_point::TimePointSequence;
use chronoloom::sequences::OperatorError as SequencesOperatorError;
use chronoloom::sequences::{
    DType as SequencesDType, PointValue as SequencesPointValue, Sequence as SequencesSequence,
    SequenceError as SequencesSequenceError, Unit as SequencesUnit,
};
use chronoloom::stream_system::{DatasetMode, DeriveError, PointValue, RecordError, Sequence};
use chronoloom::{
    DType as RootDType, DatasetMode as RootDatasetMode, StreamSystem as RootStreamSystem,
};
use chronoloom::{
    DeriveError as RootDeriveError, IntervalError as RootError, PointValue as RootPointValue,
    RecordError as RootRecordError, Sequence as RootSequence, SequenceError as RootSequenceError,
    TimeIntervalEvent as RootIntervalEvent, TimeIntervalSequence as RootIntervalSequence,
    TimePointEvent as RootPointEvent, TimePointSequence as RootPointSequence,
    Timestamp as RootTimestamp, Unit as RootUnit,
};
use chronoloom::{
    Event as RootEvent, Temporal as RootTemporal, Value as RootValue,
    ValueTypeError as RootValueTypeError,
};

/// Compiling the imports above is the real assertion; this only gives the
/// harness something to run.
#[test]
fn every_public_path_resolves() {
    let _: Timestamp = 0;
}

/// The `sequences` paths are the canonical ones; the `stream_system` and
/// crate-root paths name the same items.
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
    fn back_to_root<T: RootPointValue>() {
        back_to_primitives::<T>();
    }
    fn back_to_primitives<T: PrimitivesPointValue>() {
        back_to_sequences::<T>();
    }

    same(
        core::marker::PhantomData::<SequencesSequence>,
        core::marker::PhantomData::<Sequence>,
    );
    same(
        core::marker::PhantomData::<SequencesSequence>,
        core::marker::PhantomData::<RootSequence>,
    );
    via_sequences::<f64>();

    let dtype: SequencesDType = SequencesDType::Float;
    let root: RootDType = dtype;
    let primitives: PrimitivesDType = root;
    assert_eq!(primitives, SequencesDType::Float);

    same(
        core::marker::PhantomData::<SequencesOperatorError>,
        core::marker::PhantomData::<ExpressionOperatorError>,
    );
    same(
        core::marker::PhantomData::<DeriveError>,
        core::marker::PhantomData::<RootDeriveError>,
    );
    same(
        core::marker::PhantomData::<Value>,
        core::marker::PhantomData::<RootValue>,
    );
    same(
        core::marker::PhantomData::<Event>,
        core::marker::PhantomData::<RootEvent>,
    );
    same(
        core::marker::PhantomData::<ValueTypeError>,
        core::marker::PhantomData::<RootValueTypeError>,
    );
    fn via_temporal<T: Temporal>(event: &T) -> Timestamp {
        via_root_temporal(event)
    }
    fn via_root_temporal<T: RootTemporal>(event: &T) -> Timestamp {
        event.start()
    }
    assert_eq!(
        via_temporal(&Event::Interval {
            start: 3,
            end: None
        }),
        3
    );
}
