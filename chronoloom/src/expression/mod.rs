//! Expressions: operators over named leaves, patterns over time that are
//! values of their own.
//!
//! [`Expression`] is the tree, [`Operator`] what its nodes do, [`Shape`] what
//! a node gives, [`Category`] and [`Causality`] what an operator declares
//! besides its signature, and [`ShapeError`] why a tree has no shape.

mod errors;
#[allow(
    clippy::module_inception,
    reason = "the module is named after its main type, in a file of its own"
)]
mod expression;
mod operator;
mod properties;
mod shape;
mod typing;

pub use errors::ShapeError;
pub use expression::Expression;
pub use operator::Operator;
pub use properties::{Category, Causality};
pub use shape::Shape;
