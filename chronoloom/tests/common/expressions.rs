//! Random expressions over intervals and points, and the brute-force oracle
//! they are checked against: each node's truth instant by instant, by the
//! definition of its operator (for `transform`, either of two, see
//! [`TransformDefinition`]), and the points of each node of points.
//!
//! The points are integers of one sequence, [`POINT_NAME`]. In the singleton
//! case ([`singleton_points`] and [`PointShifts::OutsideSetOperators`]), it
//! holds one value per instant and no `∧` or `∨` of points is over arguments
//! shifted by different amounts (the builders `≤`, `≥`, `≠` and `within`
//! repeat one shifted argument), so every instant of a set operator over
//! points has one value;
//! outside it, the oracle reports [`SeveralValues`] where the engines report
//! `EvaluationError::SeveralValues`, at the same instant.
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

use chronoloom::expression::{EventBindings, EventList, Expression, Operator};
use chronoloom::{
    DType, Sequence, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence,
    Value,
};

use super::common::{span, spans, Random, DOMAIN_END, DOMAIN_START};

/// The oracle of `state_active_between`, which a test file including this
/// one reads from here rather than including it again.
#[path = "state_active_between.rs"]
pub mod state_active_between;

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

/// The name of the point sequence of random trees over points.
pub const POINT_NAME: &str = "x";

/// The largest value of a random point, and of a random constant; the
/// smallest is 0.
pub const LARGEST_VALUE: i64 = 3;

/// Up to `count` random points of integers inside the domain, in no
/// particular order, with one value at each instant: a point drawn at an
/// instant already drawn repeats its value.
pub fn singleton_points(random: &mut Random, count: u64) -> Vec<TimePointEvent<i64>> {
    let mut values: BTreeMap<i64, i64> = BTreeMap::new();
    (0..random.below(count + 1))
        .map(|_| {
            let at = random.between(DOMAIN_START, DOMAIN_END);
            let value = *values
                .entry(at)
                .or_insert_with(|| random.between(0, LARGEST_VALUE + 1));
            TimePointEvent::new(at, value)
        })
        .collect()
}

/// Up to `count` random points of integers inside the domain, in no
/// particular order, any value at any instant: two points at one instant may
/// differ.
pub fn any_points(random: &mut Random, count: u64) -> Vec<TimePointEvent<i64>> {
    (0..random.below(count + 1))
        .map(|_| {
            TimePointEvent::new(
                random.between(DOMAIN_START, DOMAIN_END),
                random.between(0, LARGEST_VALUE + 1),
            )
        })
        .collect()
}

/// Where a random tree of points may hold a `shift`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointShifts {
    /// So that no `∧` or `∨` of points is over arguments shifted by
    /// different amounts (the builders repeat one shifted argument): the
    /// singleton case.
    OutsideSetOperators,
    /// Anywhere, so a `∧` may meet two values at one instant.
    Anywhere,
}

/// A random tree of intervals over the interval leaves `names` and the
/// point leaf [`POINT_NAME`], of at most `depth` levels of operators: those of
/// [`interval_tree`], and `state_active_between` of two random trees of
/// points (see [`point_tree`]).
pub fn mixed_tree(
    random: &mut Random,
    depth: u64,
    names: &[&str],
    shifts: PointShifts,
) -> Expression {
    if depth == 0 || random.chance(1, 4) {
        return Expression::leaf(names[random.below(names.len() as u64) as usize]);
    }
    match random.below(6) {
        0 => !mixed_tree(random, depth - 1, names, shifts),
        1 | 2 => {
            let operator = if random.chance(1, 2) {
                Operator::And
            } else {
                Operator::Or
            };
            let count = 2 + random.below(2);
            let arguments = (0..count)
                .map(|_| mixed_tree(random, depth - 1, names, shifts))
                .collect();
            Expression::apply(operator, arguments)
        }
        3 => mixed_tree(random, depth - 1, names, shifts).shift(offset(random)),
        4 => {
            let alpha = offset(random);
            let beta = offset(random);
            mixed_tree(random, depth - 1, names, shifts).transform(alpha, beta)
        }
        _ => Expression::state_active_between(
            point_tree(random, depth - 1, shifts),
            point_tree(random, depth - 1, shifts),
        ),
    }
}

/// A random tree of points over the leaf [`POINT_NAME`], of at most `depth`
/// levels of operators: the value operators `=`, `<` and `>` and the builders
/// `≤`, `≥`, `≠` and `within` over constants from 0 to [`LARGEST_VALUE`] (and
/// one above, so that `within` may keep everything), `∧` and `∨` of two or
/// three arguments, and `shift` by an offset of at most [`LARGEST_OFFSET`]
/// where `shifts` allows it. With [`PointShifts::OutsideSetOperators`], no
/// `∧` or `∨` of points is over arguments shifted by different amounts; the
/// builders repeat one shifted argument, which keeps one value per instant.
pub fn point_tree(random: &mut Random, depth: u64, shifts: PointShifts) -> Expression {
    point_tree_under(random, depth, shifts, true)
}

fn point_tree_under(
    random: &mut Random,
    depth: u64,
    shifts: PointShifts,
    shift_allowed: bool,
) -> Expression {
    if depth == 0 || random.chance(1, 4) {
        return Expression::leaf(POINT_NAME);
    }
    match random.below(4) {
        0 | 1 => {
            let argument = point_tree_under(random, depth - 1, shifts, shift_allowed);
            let constant = random.between(0, LARGEST_VALUE + 2);
            match random.below(7) {
                0 => argument.equals(constant),
                1 => argument.less(constant),
                2 => argument.greater(constant),
                3 => argument.less_or_equal(constant),
                4 => argument.greater_or_equal(constant),
                5 => argument.not_equals(constant),
                _ => argument.within(random.between(0, LARGEST_VALUE + 2), constant),
            }
        }
        2 => {
            let operator = if random.chance(1, 2) {
                Operator::And
            } else {
                Operator::Or
            };
            let inner_shift = shifts == PointShifts::Anywhere;
            let count = 2 + random.below(2);
            let arguments = (0..count)
                .map(|_| point_tree_under(random, depth - 1, shifts, inner_shift))
                .collect();
            Expression::apply(operator, arguments)
        }
        _ if shift_allowed => {
            point_tree_under(random, depth - 1, shifts, shift_allowed).shift(offset(random))
        }
        _ => point_tree_under(random, depth - 1, shifts, shift_allowed),
    }
}

/// The leaves of random trees: spans under each interval name, and points of
/// integers under each point name.
#[derive(Clone, Debug, Default)]
pub struct Leaves {
    /// The spans bound to each interval leaf.
    pub intervals: BTreeMap<String, Vec<TimeIntervalEvent<()>>>,
    /// The points bound to each point leaf, in the order they were drawn.
    pub points: BTreeMap<String, Vec<TimePointEvent<i64>>>,
}

impl Leaves {
    /// Up to five random spans under each of `names`, and `points` under
    /// [`POINT_NAME`].
    pub fn random(random: &mut Random, names: &[&str], points: Vec<TimePointEvent<i64>>) -> Self {
        Self {
            intervals: names
                .iter()
                .map(|name| ((*name).to_owned(), spans(random, 5)))
                .collect(),
            points: BTreeMap::from([(POINT_NAME.to_owned(), points)]),
        }
    }

    /// The leaves bound at the events layer.
    pub fn events(&self) -> EventBindings {
        let bindings = self
            .intervals
            .iter()
            .fold(EventBindings::new(), |bindings, (name, spans)| {
                bindings.intervals(name.as_str(), spans.iter().copied())
            });
        self.points
            .iter()
            .fold(bindings, |bindings, (name, points)| {
                bindings.points(name.as_str(), points.iter().cloned())
            })
    }

    /// The leaves as sequences labelled by their names, for the sequences
    /// layer.
    pub fn sequences(&self) -> Vec<Sequence> {
        let intervals = self.intervals.iter().map(|(name, spans)| {
            Sequence::from(TimeIntervalSequence::from_spans(
                name.as_str(),
                spans.clone(),
            ))
        });
        let points = self.points.iter().map(|(name, points)| {
            Sequence::from(TimePointSequence::from_events(
                name.as_str(),
                points.clone(),
            ))
        });
        intervals.chain(points).collect()
    }
}

/// What a sequence holds, as the events layer gives it: its spans, or its
/// points of integers as values.
///
/// # Panics
///
/// Panics on a sequence of points of another dtype than integers.
pub fn event_list(sequence: &Sequence) -> EventList {
    match sequence.as_time_interval() {
        Some(timeline) => EventList::Intervals(timeline.as_slice().to_vec()),
        None => EventList::Points {
            dtype: DType::Integer,
            points: sequence
                .as_time_point::<i64>()
                .expect("the random trees give intervals or points of integers")
                .iter()
                .map(|point| point.map(Value::from))
                .collect(),
        },
    }
}

/// What a node is in the oracle: whether each instant of the window holds,
/// for intervals, or the points, sorted by time, ties in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OracleValue {
    /// Whether each instant of the window holds.
    Intervals(Vec<bool>),
    /// The points, sorted by time.
    Points(Vec<TimePointEvent<i64>>),
}

/// A `∧` or `∨` of points found two or more values at the instant
/// `timestamp` of its result: points holding a set of values, which the
/// engines do not implement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeveralValues {
    /// The first instant of the result with several values.
    pub timestamp: i64,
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

    /// Whether each instant of the window holds for `expression`, a tree of
    /// intervals, its leaves bound by `leaves`.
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
        let leaves = Leaves {
            intervals: leaves.clone(),
            points: BTreeMap::new(),
        };
        match self.evaluate(expression, &leaves) {
            Ok(OracleValue::Intervals(truth)) => truth,
            other => panic!("{expression} is not a tree of intervals: {other:?}"),
        }
    }

    /// What `expression` is, its leaves bound by `leaves`, as the events
    /// layer would give it: [`Oracle::expected`] writes it so.
    ///
    /// # Errors
    ///
    /// [`SeveralValues`] when a `∧` or `∨` of points meets two values at an
    /// instant of its result.
    ///
    /// # Panics
    ///
    /// Panics on a leaf `leaves` does not bind, or an operator the oracle
    /// does not know.
    pub fn evaluate(
        &self,
        expression: &Expression,
        leaves: &Leaves,
    ) -> Result<OracleValue, SeveralValues> {
        match expression {
            Expression::Leaf(name) => {
                if let Some(points) = leaves.points.get(name) {
                    let mut points = points.clone();
                    // A stable sort: ties keep the order they were drawn in.
                    points.sort_by_key(TimePointEvent::timestamp);
                    return Ok(OracleValue::Points(points));
                }
                let spans = &leaves.intervals[name];
                Ok(OracleValue::Intervals(
                    self.instants()
                        .map(|instant| {
                            spans
                                .iter()
                                .any(|span| span.start() <= instant && instant < span.end())
                        })
                        .collect(),
                ))
            }
            Expression::Apply {
                operator,
                arguments,
            } => {
                let arguments = arguments
                    .iter()
                    .map(|argument| self.evaluate(argument, leaves))
                    .collect::<Result<Vec<OracleValue>, SeveralValues>>()?;
                if let [OracleValue::Points(_), ..] = arguments.as_slice() {
                    let points: Vec<&[TimePointEvent<i64>]> = arguments
                        .iter()
                        .map(|argument| match argument {
                            OracleValue::Points(points) => points.as_slice(),
                            OracleValue::Intervals(_) => {
                                panic!("{expression} mixes points and intervals")
                            }
                        })
                        .collect();
                    return self.over_points(operator, &points);
                }
                let truths: Vec<&[bool]> = arguments
                    .iter()
                    .map(|argument| match argument {
                        OracleValue::Intervals(truth) => truth.as_slice(),
                        OracleValue::Points(_) => {
                            panic!("{expression} mixes points and intervals")
                        }
                    })
                    .collect();
                Ok(OracleValue::Intervals(
                    self.over_intervals(operator, &truths),
                ))
            }
            other => panic!("the oracle does not know {other:?}"),
        }
    }

    /// `value` as the events layer gives it: intervals by
    /// [`Oracle::spans`], points with their values as [`Value`]s.
    pub fn expected(&self, value: &OracleValue) -> EventList {
        match value {
            OracleValue::Intervals(truth) => EventList::Intervals(self.spans(truth)),
            OracleValue::Points(points) => EventList::Points {
                dtype: DType::Integer,
                points: points.iter().map(|point| point.map(Value::from)).collect(),
            },
        }
    }

    /// `operator` over arguments of points.
    fn over_points(
        &self,
        operator: &Operator,
        arguments: &[&[TimePointEvent<i64>]],
    ) -> Result<OracleValue, SeveralValues> {
        let keep = |holds: &dyn Fn(i64) -> bool| {
            OracleValue::Points(
                arguments[0]
                    .iter()
                    .filter(|point| holds(*point.value()))
                    .cloned()
                    .collect(),
            )
        };
        let constant = |constant: &Value| {
            i64::try_from(constant.clone()).expect("the random constants are integers")
        };
        match operator {
            Operator::Equals { constant: c } => {
                let c = constant(c);
                Ok(keep(&|value| value == c))
            }
            Operator::Less { constant: c } => {
                let c = constant(c);
                Ok(keep(&|value| value < c))
            }
            Operator::Greater { constant: c } => {
                let c = constant(c);
                Ok(keep(&|value| value > c))
            }
            Operator::Shift { alpha } => Ok(OracleValue::Points(
                arguments[0]
                    .iter()
                    .map(|point| TimePointEvent::new(point.timestamp() + alpha, *point.value()))
                    .collect(),
            )),
            Operator::And | Operator::Or => {
                let every = *operator == Operator::And;
                let mut instants: Vec<i64> = arguments
                    .iter()
                    .flat_map(|points| points.iter().map(TimePointEvent::timestamp))
                    .collect();
                instants.sort_unstable();
                instants.dedup();
                let mut result = Vec::new();
                for instant in instants {
                    let present: Vec<Vec<i64>> = arguments
                        .iter()
                        .map(|points| {
                            points
                                .iter()
                                .filter(|point| point.timestamp() == instant)
                                .map(|point| *point.value())
                                .collect()
                        })
                        .collect();
                    let holds = if every {
                        present.iter().all(|values| !values.is_empty())
                    } else {
                        present.iter().any(|values| !values.is_empty())
                    };
                    if !holds {
                        continue;
                    }
                    let mut values = present.into_iter().flatten();
                    let first = values.next().expect("some argument has a point here");
                    if values.any(|value| value != first) {
                        return Err(SeveralValues { timestamp: instant });
                    }
                    result.push(TimePointEvent::new(instant, first));
                }
                Ok(OracleValue::Points(result))
            }
            Operator::StateActiveBetween => {
                let active = state_active_between::active_instants(
                    arguments[0],
                    arguments[1],
                    self.instants(),
                );
                Ok(OracleValue::Intervals(
                    self.instants()
                        .map(|instant| active.contains(&instant))
                        .collect(),
                ))
            }
            other => panic!("the oracle does not know {other:?} over points"),
        }
    }

    /// `operator` over arguments of intervals, each given as its truth.
    fn over_intervals(&self, operator: &Operator, arguments: &[&[bool]]) -> Vec<bool> {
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
                .map(|instant| self.at(arguments[0], instant - alpha))
                .collect(),
            Operator::Transform { alpha, beta } => match self.transform {
                TransformDefinition::Runs => {
                    let runs = self.runs(arguments[0]);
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
                        // Instants outside the window read as its nearest
                        // edge, as for `shift`.
                        let mut window = (instant - alpha.max(beta)..=instant - alpha.min(beta))
                            .map(|earlier| self.at(arguments[0], earlier));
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
