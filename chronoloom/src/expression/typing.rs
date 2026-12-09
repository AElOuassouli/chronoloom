//! Shape checking: the shape of an expression, or every reason it has none.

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
    /// ([`ShapeError::UnknownStream`], once for each leaf that reads the
    /// name), an operator given a number
    /// of arguments it does not take, or shapes it does not take. A node
    /// whose argument has an error is not checked itself, so one mistake is
    /// one error.
    pub fn shape(
        &self,
        leaf_shape: impl Fn(&str) -> Option<Shape>,
    ) -> Result<Shape, Vec<ShapeError>> {
        let mut errors = Vec::new();
        match self.check(&leaf_shape, &mut errors) {
            Some(shape) if errors.is_empty() => Ok(shape),
            _ => Err(errors),
        }
    }

    /// The shape of `self`, or `None` after pushing its errors to `errors`.
    fn check(
        &self,
        leaf_shape: &impl Fn(&str) -> Option<Shape>,
        errors: &mut Vec<ShapeError>,
    ) -> Option<Shape> {
        match self {
            Self::Leaf(name) => {
                let shape = leaf_shape(name);
                if shape.is_none() {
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
                    .map(|argument| argument.check(leaf_shape, errors))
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
