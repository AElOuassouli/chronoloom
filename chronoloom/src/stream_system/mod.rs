//! One system of streams: a mode and the streams of a subject by id.
//!
//! [`StreamSystem`] is the main abstraction; see its documentation.

mod errors;
mod mode;
pub(crate) mod streams;
mod system;
pub(crate) mod update;

pub use crate::store::{AnyPointSequence, AnyValue, PointValue, RecordError, Sequence, StreamId};
pub use errors::UpdateError;
pub use mode::DatasetMode;
pub use system::StreamSystem;
pub use update::Update;
