//! One system of streams and the processors that derive new streams from them.
//!
//! [`StreamSystem`] is the main abstraction; see its documentation.

mod errors;
mod mode;
mod order;
mod report;
mod streams;
mod system;
pub(crate) mod update;

pub use crate::store::{AnyPointSequence, AnyValue, PointValue, RecordError, Sequence, StreamId};
pub use errors::UpdateError;
pub use mode::DatasetMode;
pub use report::Report;
pub use system::StreamSystem;
pub use update::Update;
