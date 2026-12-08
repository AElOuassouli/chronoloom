//! Formulas and processors: states described as data, and the sets of them
//! that turn the streams of a system into new ones.
//!
//! A [`Formula`] says what a state is: active between one kind of event and
//! the next, held for a duration after an event, or wherever other states are.
//! It is a tree whose leaves read a [`StreamSystem`] through [`Pattern`]s
//! (a stream's label and a [`Condition`] on the points' values) and whose inner nodes are
//! the set algebra of [`TimeIntervalSequence`]. [`Events`] are the formulas
//! whose result is points, such as the points of a stream that match. A
//! [`Processor`](crate::processor::Processor) is one recipe built on one.
//!
//! [`StreamSystem`]: crate::StreamSystem
//! [`TimeIntervalSequence`]: crate::sequences::TimeIntervalSequence

mod condition;
mod errors;
mod events;
mod formula;
mod input;
mod processor;
#[cfg(feature = "serde")]
mod serialisation;
mod validate;

pub use crate::primitives::DType;
pub use condition::{Condition, Pattern};
pub use errors::ProcessError;
pub use events::Events;
pub use formula::Formula;
pub(crate) use input::value_type_name;
pub use input::Input;
pub(crate) use processor::check_declared;
pub use processor::Recipe;
pub(crate) use validate::problems;
