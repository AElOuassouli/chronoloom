//! The streams of a stream system, as values: the [`StreamId`] a stream is
//! filed under, and the [`Sequence`] it holds, of either shape, with point
//! sequences of any [`PointValue`] type erased behind [`AnyPointSequence`].
//!
//! The system's map of streams, and recording into it, live in
//! `stream_system`; these types are re-exported there and at the crate root.

mod erased;
mod errors;
mod sequence;
mod slice;
mod stream_id;

pub(crate) use erased::ErasedPoints;
pub use erased::{AnyPointSequence, AnyValue, PointValue};
pub use errors::RecordError;
pub use sequence::Sequence;
pub use stream_id::StreamId;
