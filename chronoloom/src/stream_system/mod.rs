//! One system of streams: a mode and the streams of a subject by id.
//!
//! [`StreamSystem`] is the main abstraction; see its documentation.

mod errors;
mod mode;
mod record_error;
mod stream_id;
pub(crate) mod streams;
mod system;
pub(crate) mod update;

pub use crate::sequences::{AnyPointSequence, PointValue, Sequence};
pub use errors::UpdateError;
pub use mode::DatasetMode;
pub use record_error::RecordError;
pub use stream_id::StreamId;
pub use system::StreamSystem;
pub use update::Update;
