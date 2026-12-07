//! The default labels the set operations, the complement and the transform
//! give their results.

use crate::primitives::Timestamp;

/// `left symbol right`, each operand grouped if it needs it.
pub(super) fn combined(left: &str, symbol: &str, right: &str) -> String {
    format!("{} {symbol} {}", operand(left), operand(right))
}

/// `¬label`, grouped if it needs it.
pub(super) fn complement(label: &str) -> String {
    format!("¬{}", operand(label))
}

/// `label[alpha, beta]`, or `label` unchanged for a zero transform.
///
/// Grouped if it needs it, and also when it is a complement: the shift binds
/// tighter, so `¬A[1, 2]` is the complement of `A[1, 2]`, and the transform of
/// `¬A` is `(¬A)[1, 2]`.
pub(super) fn transformed(label: &str, alpha: Timestamp, beta: Timestamp) -> String {
    if (alpha, beta) == (0, 0) {
        return label.to_owned();
    }

    if label.starts_with('¬') && reads_as_one_unit(label) {
        format!("({label})[{alpha}, {beta}]")
    } else {
        format!("{}[{alpha}, {beta}]", operand(label))
    }
}

/// `label` as an operand: in parentheses unless it reads as one unit, so
/// `A ∪ B` is grouped while `A`, `A[1, 2]` and `¬(A ∪ B)` are not.
fn operand(label: &str) -> String {
    if reads_as_one_unit(label) {
        label.to_owned()
    } else {
        format!("({label})")
    }
}

/// Whether `label` holds no space outside parentheses and square brackets,
/// and its brackets are balanced: never closed before they are opened, and
/// all closed at the end. A label with an unbalanced bracket, such as `(x y`,
/// is grouped whatever its spaces.
fn reads_as_one_unit(label: &str) -> bool {
    let mut depth = 0usize;
    for character in label.chars() {
        match character {
            '(' | '[' => depth += 1,
            ')' | ']' => match depth.checked_sub(1) {
                Some(lower) => depth = lower,
                None => return false,
            },
            ' ' if depth == 0 => return false,
            _ => {}
        }
    }
    depth == 0
}
