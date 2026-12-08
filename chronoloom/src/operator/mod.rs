//! Operators: the crate-private form a formula compiles into.
//!
//! A [`TimelinePlan`] or [`PointsPlan`] is a tree of nodes, one per node of the formula or events, each
//! owning the algorithm that evaluates it over a whole system.

mod and;
mod between;
mod changes;
mod matching;
mod not;
mod occurs;
mod or;
#[expect(dead_code, reason = "parked until the operator rework uses it again")]
mod parked;
mod plan;
mod reading;
mod shift;
mod state;

pub(crate) use plan::compile_recipe;
