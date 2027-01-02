//! Chunks held in memory: [`MemorySource`] gives them and [`MemorySink`] keeps
//! them.

mod sink;
mod source;

pub use sink::MemorySink;
pub use source::MemorySource;
