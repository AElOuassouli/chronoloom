//! One system of streams: a mode and the sequences of a subject by label.
//!
//! [`StreamSystem`] is the main abstraction; see its documentation.

mod derive_error;
mod description;
mod mode;
mod record_error;
pub(crate) mod streams;
mod system;

pub use crate::sequences::{PointValue, Sequence};
pub use derive_error::DeriveError;
pub use description::SystemDescription;
pub use mode::DatasetMode;
pub use record_error::RecordError;
pub use system::StreamSystem;
