//! Shape checking: the shape of an expression, or every reason it has none.

use std::collections::HashSet;

use super::errors::ShapeError;
use super::expression::Expression;
use super::shape::Shape;

impl Expression {
    /// The shape of the expression's result, given the shape of each leaf by
    /// `leaf_shape` (`None` for a name it does not know).
    ///
    /// # Errors
    ///
    /// Every [`ShapeError`] of the tree, left to right, the errors of a node's
    /// arguments before its own: a leaf `leaf_shape` does not know
    /// ([`ShapeError::UnknownStream`], each name once, where it is first
    /// read), an operator given a number
    /// of arguments it does not take, or shapes it does not take. A node
    /// whose argument has an error is not checked itself, so one mistake is
    /// one error.
    pub fn shape(
        &self,
        leaf_shape: impl Fn(&str) -> Option<Shape>,
    ) -> Result<Shape, Vec<ShapeError>> {
        let mut errors = Vec::new();
        let mut unknown = HashSet::new();
        match self.check(&leaf_shape, &mut unknown, &mut errors) {
            Some(shape) if errors.is_empty() => Ok(shape),
            _ => Err(errors),
        }
    }

    /// The shape of `self`, or `None` after pushing its errors to `errors`;
    /// an unknown leaf is reported only if `unknown` does not hold its name
    /// yet.
    fn check<'e>(
        &'e self,
        leaf_shape: &impl Fn(&str) -> Option<Shape>,
        unknown: &mut HashSet<&'e str>,
        errors: &mut Vec<ShapeError>,
    ) -> Option<Shape> {
        match self {
            Self::Leaf(name) => {
                let shape = leaf_shape(name);
                if shape.is_none() && unknown.insert(name) {
                    errors.push(ShapeError::UnknownStream { name: name.clone() });
                }
                shape
            }
            Self::Apply {
                operator,
                arguments,
            } => {
                let shapes: Vec<Option<Shape>> = arguments
                    .iter()
                    .map(|argument| argument.check(leaf_shape, unknown, errors))
                    .collect();
                let shapes: Option<Vec<Shape>> = shapes.into_iter().collect();
                match operator.signature(&shapes?) {
                    Ok(shape) => Some(shape),
                    Err(error) => {
                        errors.push(error.at(self.to_string()));
                        None
                    }
                }
            }
        }
    }
}
