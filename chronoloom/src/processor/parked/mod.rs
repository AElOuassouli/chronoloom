//! Parked: the processor orchestration that a stream system used to run, its
//! processors, their evaluation order, the derived streams they keep up to
//! date and the report of a change.
//!
//! It is kept here, as it was, for the processing rework to start from, and is
//! not used: nothing in the crate calls it.

mod errors;
mod orchestration;
mod order;
mod report;

pub(crate) use errors::UpdateError;
pub(crate) use report::Report;
