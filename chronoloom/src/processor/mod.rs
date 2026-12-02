//! A processor: one recipe, the inputs it reads, a formula over them, and the
//! one output it produces.
//!
//! A [`Processor`] is a value of its own, evaluated once over the streams of a
//! [`StreamSystem`] by [`Processor::evaluate`].
//!
//! [`StreamSystem`]: crate::stream_system::StreamSystem

mod definition;
mod id;
#[expect(dead_code, reason = "parked until the processing rework uses it again")]
mod parked;

pub use definition::Processor;
pub use id::ProcessorId;
