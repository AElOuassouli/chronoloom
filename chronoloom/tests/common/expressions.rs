//! Random expressions over intervals, and the brute-force oracle they are
//! checked against: each node's truth instant by instant, by the definition
//! of its operator (for `transform`, either of two, see
//! [`TransformDefinition`]).
//!
//! The leaves are bound to spans inside the domain, and every offset is at
//! most [`LARGEST_OFFSET`], so a node at most `depth` levels above its leaves
//! holds the same at every instant more than `LARGEST_OFFSET * depth` outside
//! the domain. The oracle checks a window wider than that, and reads an
//! instant outside it as the nearest edge of the window: a run touching an
//! edge stands for one without end, as `¬` gives, up to `i64::MIN` or
//! `i64::MAX`.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::collections::BTreeMap;

use chronoloom::expression::{Expression, Operator};
use chronoloom::TimeIntervalEvent;

use super::common::{span, Random, DOMAIN_END, DOMAIN_START};

/// The largest offset of a random `shift` or `transform`, either way.
pub const LARGEST_OFFSET: i64 = 5;

/// The names of the leaves of random trees.
pub const INTERVAL_NAMES: [&str; 3] = ["a", "b", "c"];

/// A random tree of intervals over `names`, of at most `depth` levels of
/// operators: `¬`, `∧` and `∨` of two or three arguments, `shift` and
/// `transform` by offsets of at most [`LARGEST_OFFSET`].
pub fn interval_tree(random: &mut Random, depth: u64, names: &[&str]) -> Expression {
    if depth == 0 || random.chance(1, 4) {
        return Expression::leaf(names[random.below(names.len() as u64) as usize]);
    }
    match random.below(5) {
        0 => !interval_tree(random, depth - 1, names),
        1 | 2 => {
            let operator = if random.chance(1, 2) {
                Operator::And
            } else {
                Operator::Or
            };
            let count = 2 + random.below(2);
            let arguments = (0..count)
                .map(|_| interval_tree(random, depth - 1, names))
                .collect();
            Expression::apply(operator, arguments)
        }
        3 => interval_tree(random, depth - 1, names).shift(offset(random)),
        _ => {
            let alpha = offset(random);
            let beta = offset(random);
            interval_tree(random, depth - 1, names).transform(alpha, beta)
        }
    }
}

fn offset(random: &mut Random) -> i64 {
    random.between(-LARGEST_OFFSET, LARGEST_OFFSET + 1)
}

/// How the oracle decides `transform(α, β)`: two definitions, so a test can
/// check the engines against both.
#[derive(Clone, Copy, Debug)]
pub enum TransformDefinition {
    /// Each maximal run `[s, e)` of the argument covers `[s + α, e + β)`.
    Runs,
    /// Instant by instant: for `α ≤ β`, `t` holds iff some instant of
    /// `[t − β, t − α]` does (a dilation); for `α > β`, iff every instant of
    /// `[t − α, t − β]` does (an erosion).
    Pointwise,
}

/// The oracle: whether each instant of a window holds, for trees of at most
/// a given depth over spans inside the domain.
pub struct Oracle {
    start: i64,
    end: i64,
    transform: TransformDefinition,
}

impl Oracle {
    /// The oracle for trees of at most `depth` levels of operators, deciding
    /// `transform` by its maximal runs.
    pub fn for_depth(depth: u64) -> Self {
        let margin = LARGEST_OFFSET * (depth as i64 + 1) + 2;
        Self {
            start: DOMAIN_START - margin,
            end: DOMAIN_END + margin,
            transform: TransformDefinition::Runs,
        }
    }

    /// The same oracle, deciding `transform` by `definition`.
    pub fn with_transform(self, definition: TransformDefinition) -> Self {
        Self {
            transform: definition,
            ..self
        }
    }

    /// Whether each instant of the window holds for `expression`, its leaves
    /// bound by `leaves`.
    ///
    /// # Panics
    ///
    /// Panics on a leaf `leaves` does not bind, or an operator the oracle
    /// does not know.
    pub fn truth(
        &self,
        expression: &Expression,
        leaves: &BTreeMap<String, Vec<TimeIntervalEvent<()>>>,
    ) -> Vec<bool> {
        match expression {
            Expression::Leaf(name) => {
                let spans = &leaves[name];
                self.instants()
                    .map(|instant| {
                        spans
                            .iter()
                            .any(|span| span.start() <= instant && instant < span.end())
                    })
                    .collect()
            }
            Expression::Apply {
                operator,
                arguments,
            } => {
                let arguments: Vec<Vec<bool>> = arguments
                    .iter()
                    .map(|argument| self.truth(argument, leaves))
                    .collect();
                let width = self.instants().count();
                match operator {
                    Operator::Not => arguments[0].iter().map(|holds| !holds).collect(),
                    Operator::And => (0..width)
                        .map(|index| arguments.iter().all(|argument| argument[index]))
                        .collect(),
                    Operator::Or => (0..width)
                        .map(|index| arguments.iter().any(|argument| argument[index]))
                        .collect(),
                    Operator::Shift { alpha } => self
                        .instants()
                        .map(|instant| self.at(&arguments[0], instant - alpha))
                        .collect(),
                    Operator::Transform { alpha, beta } => match self.transform {
                        TransformDefinition::Runs => {
                            let runs = self.runs(&arguments[0]);
                            self.instants()
                                .map(|instant| {
                                    runs.iter().any(|(start, end)| {
                                        start.is_none_or(|start| start + alpha <= instant)
                                            && end.is_none_or(|end| instant < end + beta)
                                    })
                                })
                                .collect()
                        }
                        TransformDefinition::Pointwise => self
                            .instants()
                            .map(|instant| {
                                // Instants outside the window read as its
                                // nearest edge, as for `shift`.
                                let mut window = (instant - alpha.max(beta)
                                    ..=instant - alpha.min(beta))
                                    .map(|earlier| self.at(&arguments[0], earlier));
                                if alpha <= beta {
                                    window.any(|holds| holds)
                                } else {
                                    window.all(|holds| holds)
                                }
                            })
                            .collect(),
                    },
                    other => panic!("the oracle does not know {other:?}"),
                }
            }
            other => panic!("the oracle does not know {other:?}"),
        }
    }

    /// The normalized spans of `truth`, a run touching an edge of the window
    /// going on to `i64::MIN` or `i64::MAX`.
    pub fn spans(&self, truth: &[bool]) -> Vec<TimeIntervalEvent<()>> {
        self.runs(truth)
            .into_iter()
            .map(|(start, end)| span(start.unwrap_or(i64::MIN), end.unwrap_or(i64::MAX)))
            .collect()
    }

    fn instants(&self) -> std::ops::Range<i64> {
        self.start..self.end
    }

    /// `truth` at `instant`, the nearest edge outside the window.
    fn at(&self, truth: &[bool], instant: i64) -> bool {
        let index = instant.clamp(self.start, self.end - 1) - self.start;
        truth[index as usize]
    }

    /// The maximal runs of `truth`, as `(start, end)`, `None` for a bound at
    /// an edge of the window, read as without end.
    fn runs(&self, truth: &[bool]) -> Vec<(Option<i64>, Option<i64>)> {
        let mut runs = Vec::new();
        let mut run_start = None;
        for (index, holds) in truth.iter().enumerate() {
            let instant = self.start + index as i64;
            match (holds, run_start) {
                (true, None) => run_start = Some(instant),
                (false, Some(start)) => {
                    runs.push((start, Some(instant)));
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(start) = run_start {
            runs.push((start, None));
        }
        runs.into_iter()
            .map(|(start, end)| ((start != self.start).then_some(start), end))
            .collect()
    }
}
