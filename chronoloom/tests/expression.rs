//! Expressions: the signature, category and causality of each operator, the
//! causality of trees, the written notation, shape checking, graphs and their
//! evaluation over events. The notation is also checked over random trees
//! against a printer that writes every parenthesis and a parser of the
//! notation, and the evaluation over random trees against a brute-force
//! oracle. The engine over sequences is checked against the engine over
//! events on random trees.

#[path = "common/random.rs"]
mod common;
#[path = "common/expressions.rs"]
mod expressions;
#[path = "common/notation.rs"]
mod notation;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;

use chronoloom::expression::{
    Category, Causality, EvaluationError, EventBindings, EventList, Expression, Graph, Layer, Node,
    Operator, SequenceBindings, Shape, ShapeError,
};
use chronoloom::sequences::{ObservationTime, OperatorError};
use chronoloom::{
    DType, DeriveError, Sequence, StreamSystem, TimeIntervalEvent, TimeIntervalSequence,
    TimePointEvent, TimePointSequence, Value, ValueTypeError,
};

use common::{for_each_seed, property_cases, span, spans};
use expressions::state_active_between as state_active_between_oracle;
use expressions::{interval_tree, Oracle, TransformDefinition, INTERVAL_NAMES};
use notation::{fully_parenthesised, parse, tokens, tree, Token};

const POINTS: Shape = Shape::Points(DType::Float);

fn leaf(name: &str) -> Expression {
    Expression::leaf(name)
}

fn every_operator() -> [Operator; 5] {
    [
        Operator::Not,
        Operator::And,
        Operator::Or,
        Operator::Shift { alpha: 2 },
        Operator::Transform { alpha: 1, beta: 3 },
    ]
}

/// The shapes of the leaves of the shape-checking tests: `p` points, `i`, `j`
/// and `k` intervals, any other name unknown.
fn leaf_shape(name: &str) -> Option<Shape> {
    match name {
        "p" => Some(POINTS),
        "i" | "j" | "k" => Some(Shape::Intervals),
        _ => None,
    }
}

// Signatures.

#[test]
fn logic_operators_take_intervals_and_give_intervals() {
    let intervals = Shape::Intervals;
    assert_eq!(Operator::Not.signature(&[intervals]), Ok(intervals));
    for operator in [Operator::And, Operator::Or] {
        assert_eq!(operator.signature(&[intervals, intervals]), Ok(intervals));
        assert_eq!(
            operator.signature(&[intervals, intervals, intervals, intervals]),
            Ok(intervals)
        );
    }
}

#[test]
fn not_transform_and_mixed_shapes_are_refused() {
    let wrong = [
        (Operator::Not, vec![POINTS]),
        (Operator::And, vec![Shape::Intervals, POINTS]),
        (Operator::Or, vec![POINTS, Shape::Intervals]),
        (Operator::Or, vec![POINTS, Shape::Points(DType::Integer)]),
        (
            Operator::And,
            vec![POINTS, POINTS, Shape::Points(DType::Text)],
        ),
        (Operator::Transform { alpha: 1, beta: 2 }, vec![POINTS]),
    ];
    for (operator, shapes) in wrong {
        let error = operator.signature(&shapes).unwrap_err();
        assert!(
            matches!(&error, ShapeError::WrongShape { operator: named, found, .. }
                if *named == operator && *found == shapes),
            "{operator:?}: {error:?}"
        );
    }
}

#[test]
fn shift_gives_the_shape_it_takes() {
    let shift = Operator::Shift { alpha: -4 };
    assert_eq!(shift.signature(&[POINTS]), Ok(POINTS));
    assert_eq!(
        shift.signature(&[Shape::Points(DType::Text)]),
        Ok(Shape::Points(DType::Text))
    );
    assert_eq!(shift.signature(&[Shape::Intervals]), Ok(Shape::Intervals));
}

#[test]
fn transform_gives_intervals() {
    let transform = Operator::Transform { alpha: -1, beta: 4 };
    assert_eq!(
        transform.signature(&[Shape::Intervals]),
        Ok(Shape::Intervals)
    );
}

#[test]
fn a_wrong_number_of_arguments_is_an_arity_error() {
    let intervals = Shape::Intervals;
    let cases = [
        (Operator::Not, vec![], 1, Some(1)),
        (Operator::Not, vec![intervals, intervals], 1, Some(1)),
        (Operator::And, vec![intervals], 2, None),
        (Operator::Or, vec![], 2, None),
        (Operator::Shift { alpha: 1 }, vec![], 1, Some(1)),
        (
            Operator::Shift { alpha: 1 },
            vec![POINTS, POINTS],
            1,
            Some(1),
        ),
        (
            Operator::Transform { alpha: 1, beta: 2 },
            vec![intervals, intervals],
            1,
            Some(1),
        ),
    ];
    for (operator, shapes, minimum, maximum) in cases {
        let error = operator.signature(&shapes).unwrap_err();
        assert!(
            matches!(&error, ShapeError::Arity { operator: named, minimum: low, maximum: high, found, .. }
                if *named == operator && *low == minimum && *high == maximum && *found == shapes.len()),
            "{operator:?} over {} arguments: {error:?}",
            shapes.len()
        );
    }
}

#[test]
fn a_signature_error_names_a_placeholder_node() {
    let error = Operator::And
        .signature(&[POINTS, Shape::Intervals])
        .unwrap_err();
    assert!(matches!(&error, ShapeError::WrongShape { node, .. } if node == "_ ∧ _"));
}

// Categories and causality.

#[test]
fn each_operator_has_its_category() {
    let categories = every_operator().map(|operator| operator.category());
    assert_eq!(
        categories,
        [
            Category::Set,
            Category::Set,
            Category::Set,
            Category::Time,
            Category::Time
        ]
    );
}

#[test]
fn logic_operators_are_past_only() {
    for operator in [Operator::Not, Operator::And, Operator::Or] {
        assert_eq!(operator.causality(), Causality::PastOnly);
    }
}

#[test]
fn shift_looks_ahead_only_when_moving_back() {
    assert_eq!(
        Operator::Shift { alpha: -3 }.causality(),
        Causality::BoundedFuture(3)
    );
    assert_eq!(
        Operator::Shift { alpha: 0 }.causality(),
        Causality::PastOnly
    );
    assert_eq!(
        Operator::Shift { alpha: 5 }.causality(),
        Causality::PastOnly
    );
    assert_eq!(
        Operator::Shift { alpha: i64::MIN }.causality(),
        Causality::BoundedFuture(i64::MAX)
    );
}

#[test]
fn transform_looks_ahead_by_its_smaller_offset() {
    let causality = |alpha, beta| Operator::Transform { alpha, beta }.causality();
    assert_eq!(causality(-1, 4), Causality::BoundedFuture(1));
    assert_eq!(causality(2, -5), Causality::BoundedFuture(5));
    assert_eq!(causality(-2, -3), Causality::BoundedFuture(3));
    assert_eq!(causality(0, 4), Causality::PastOnly);
    assert_eq!(causality(1, 2), Causality::PastOnly);
}

#[test]
fn lookaheads_add_along_a_path() {
    assert_eq!(leaf("a").shift(-3).causality(), Causality::BoundedFuture(3));
    assert_eq!(
        leaf("a").transform(-1, 4).shift(-2).causality(),
        Causality::BoundedFuture(3)
    );
    assert_eq!(
        leaf("a").shift(-2).shift(4).shift(-1).causality(),
        Causality::BoundedFuture(3)
    );
    assert_eq!(
        leaf("a").shift(i64::MIN).shift(-1).causality(),
        Causality::BoundedFuture(i64::MAX)
    );
}

#[test]
fn the_furthest_path_wins() {
    assert_eq!(leaf("a").and(leaf("b")).causality(), Causality::PastOnly);
    let tree = leaf("a")
        .shift(-2)
        .and(leaf("b").shift(-5))
        .or(leaf("c"))
        .shift(-1);
    assert_eq!(tree.causality(), Causality::BoundedFuture(6));
    assert_eq!(leaf("a").causality(), Causality::PastOnly);
}

#[test]
fn no_operator_expands_today() {
    let arguments = [leaf("a"), leaf("b")];
    for operator in every_operator() {
        assert_eq!(operator.expand(&arguments), None, "{operator:?}");
    }
}

// Building and leaves.

#[test]
fn chained_and_or_extend_one_node() {
    let chained = leaf("a").and(leaf("b")).and(leaf("c"));
    assert_eq!(
        chained,
        Expression::apply(Operator::And, vec![leaf("a"), leaf("b"), leaf("c")])
    );
    let mixed = leaf("a").and(leaf("b")).or(leaf("c"));
    assert_eq!(
        mixed,
        Expression::apply(
            Operator::Or,
            vec![
                Expression::apply(Operator::And, vec![leaf("a"), leaf("b")]),
                leaf("c")
            ]
        )
    );
}

#[test]
fn leaves_are_listed_in_order_each_once() {
    let tree = leaf("b")
        .and(!leaf("a"))
        .or(leaf("b").shift(1))
        .or(leaf("c"));
    assert_eq!(tree.leaves(), ["b", "a", "c"]);
    assert_eq!(leaf("x").leaves(), ["x"]);
}

// The notation.

#[test]
fn every_operator_is_written_out() {
    assert_eq!((!leaf("a")).to_string(), "¬a");
    assert_eq!(leaf("a").and(leaf("b")).to_string(), "a ∧ b");
    assert_eq!(leaf("a").or(leaf("b")).to_string(), "a ∨ b");
    assert_eq!(
        leaf("a").or(leaf("b")).or(leaf("c")).to_string(),
        "a ∨ b ∨ c"
    );
    assert_eq!(leaf("a").shift(-3).to_string(), "shift(a, -3)");
    assert_eq!(leaf("a").transform(2, 5).to_string(), "transform(a, 2, 5)");
    assert_eq!(
        leaf("a").and(!leaf("b")).transform(2, 5).to_string(),
        "transform(a ∧ ¬b, 2, 5)"
    );
}

#[test]
fn parentheses_only_where_precedence_needs_them() {
    let a = || leaf("a");
    let b = || leaf("b");
    let c = || leaf("c");
    assert_eq!(a().or(b()).and(c()).to_string(), "(a ∨ b) ∧ c");
    assert_eq!((!a().and(b())).to_string(), "¬(a ∧ b)");
    assert_eq!((!a().or(b())).to_string(), "¬(a ∨ b)");
    assert_eq!(a().or(b().and(c())).to_string(), "a ∨ b ∧ c");
    assert_eq!(a().and(b()).or(c()).to_string(), "a ∧ b ∨ c");
    assert_eq!((!a()).and(b()).to_string(), "¬a ∧ b");
    assert_eq!((!!a()).to_string(), "¬¬a");
    assert_eq!((!a().shift(1)).to_string(), "¬shift(a, 1)");
    assert_eq!(a().or(b()).shift(1).to_string(), "shift(a ∨ b, 1)");
    assert_eq!(a().and(b().and(c())).to_string(), "a ∧ (b ∧ c)");
    assert_eq!(a().or(b().or(c())).to_string(), "a ∨ (b ∨ c)");
}

#[test]
fn names_that_are_not_identifiers_are_quoted() {
    assert_eq!(leaf("_door2").to_string(), "_door2");
    assert_eq!(leaf("door open").to_string(), "\"door open\"");
    assert_eq!(leaf("2door").to_string(), "\"2door\"");
    assert_eq!(leaf("").to_string(), "\"\"");
    assert_eq!(leaf("é").to_string(), "\"é\"");
    assert_eq!(leaf("say \"hi\"").to_string(), r#""say \"hi\"""#);
    assert_eq!(leaf("back\\slash").to_string(), r#""back\\slash""#);
    assert_eq!(leaf("a b").and(!leaf("c")).to_string(), "\"a b\" ∧ ¬c");
}

#[test]
fn random_trees_read_back_from_their_notation() {
    for_each_seed(property_cases(), |random, _| {
        let expression = tree(random, 4);
        let written = expression.to_string();
        let read = tokens(&written).and_then(|tokens| parse(&tokens));
        assert_eq!(
            read.map(|read| fully_parenthesised(&read)),
            Ok(fully_parenthesised(&expression)),
            "{written}"
        );
    });
}

#[test]
fn value_operators_read_back_from_their_notation() {
    let x = || leaf("X");
    for expression in [
        x().greater(f64::NEG_INFINITY),
        x().less(f64::INFINITY),
        x().equals(f64::NAN),
        x().equals(1e-7).and(x().less(-0.0)),
        x().greater(1e300).greater(2.0),
        !x().greater(5.0),
        (!x()).greater(5.0),
        x().shift(-2).less(i64::MIN),
        leaf("flag").equals(false),
        leaf("door open").equals("say \"hi\" ∧ ¬("),
    ] {
        let written = expression.to_string();
        let read = tokens(&written).and_then(|tokens| parse(&tokens));
        assert_eq!(read, Ok(expression), "{written}");
    }
    assert!(tokens("X > 1.0 > 2.0")
        .and_then(|tokens| parse(&tokens))
        .is_err());
}

#[test]
fn random_trees_have_no_parenthesis_to_spare() {
    for_each_seed(property_cases(), |random, _| {
        let expression = tree(random, 4);
        let written = expression.to_string();
        let expected = fully_parenthesised(&expression);
        let tokens = tokens(&written).expect("the notation tokenizes");
        for open in grouping_parentheses(&tokens) {
            let close = matching(&tokens, open);
            let without: Vec<Token> = tokens
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != open && *index != close)
                .map(|(_, token)| token.clone())
                .collect();
            let read = parse(&without).map(|read| fully_parenthesised(&read));
            assert_ne!(
                read,
                Ok(expected.clone()),
                "the parentheses at token {open} of {written} are not needed"
            );
        }
    });
}

/// The positions of the opening parentheses that group, not those that open
/// the arguments of a function.
fn grouping_parentheses(tokens: &[Token]) -> Vec<usize> {
    (0..tokens.len())
        .filter(|&index| {
            tokens[index] == Token::Open
                && !matches!(
                    index.checked_sub(1).map(|before| &tokens[before]),
                    Some(Token::Identifier(_))
                )
        })
        .collect()
}

/// The position of the parenthesis closing the one opened at `open`.
fn matching(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match token {
            Token::Open => depth += 1,
            Token::Close => {
                depth -= 1;
                if depth == 0 {
                    return index;
                }
            }
            _ => {}
        }
    }
    panic!("the parenthesis at {open} is never closed")
}

// Shape checking.

#[test]
fn a_well_shaped_tree_has_its_shape() {
    let tree = leaf("i").and(!leaf("j")).transform(1, 2).or(leaf("k"));
    assert_eq!(tree.shape(leaf_shape), Ok(Shape::Intervals));
    assert_eq!(leaf("p").shift(3).shape(leaf_shape), Ok(POINTS));
    assert_eq!(leaf("p").shape(leaf_shape), Ok(POINTS));
}

#[test]
fn points_in_an_and_are_rejected_naming_the_node() {
    let errors = leaf("p").and(leaf("i")).shape(leaf_shape).unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::WrongShape {
            node: "p ∧ i".to_owned(),
            operator: Operator::And,
            found: vec![POINTS, Shape::Intervals],
        }]
    );
    assert_eq!(
        errors[0].to_string(),
        "`p ∧ i`: the operator does not take points of float, intervals"
    );
}

#[test]
fn transform_over_points_is_rejected() {
    let errors = leaf("p").transform(1, 2).shape(leaf_shape).unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::WrongShape {
            node: "transform(p, 1, 2)".to_owned(),
            operator: Operator::Transform { alpha: 1, beta: 2 },
            found: vec![POINTS],
        }]
    );
}

#[test]
fn an_unknown_leaf_is_reported() {
    let errors = leaf("i").or(leaf("missing")).shape(leaf_shape).unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::UnknownStream {
            name: "missing".to_owned()
        }]
    );
}

#[test]
fn every_error_is_listed_left_to_right_without_cascading() {
    let tree = leaf("p")
        .transform(1, 2)
        .and(leaf("missing"))
        .and(leaf("p").or(leaf("i")))
        .shift(3);
    let errors = tree.shape(leaf_shape).unwrap_err();
    assert_eq!(
        errors,
        [
            ShapeError::WrongShape {
                node: "transform(p, 1, 2)".to_owned(),
                operator: Operator::Transform { alpha: 1, beta: 2 },
                found: vec![POINTS],
            },
            ShapeError::UnknownStream {
                name: "missing".to_owned()
            },
            ShapeError::WrongShape {
                node: "p ∨ i".to_owned(),
                operator: Operator::Or,
                found: vec![POINTS, Shape::Intervals],
            },
        ]
    );
}

#[test]
fn a_node_with_the_wrong_number_of_arguments_is_an_arity_error() {
    let tree = Expression::apply(Operator::Not, vec![leaf("i"), leaf("j")]);
    let errors = tree.shape(leaf_shape).unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::Arity {
            node: "¬(i, j)".to_owned(),
            operator: Operator::Not,
            minimum: 1,
            maximum: Some(1),
            found: 2,
        }]
    );
    assert_eq!(
        errors[0].to_string(),
        "`¬(i, j)`: the operator takes 1 argument, not 2"
    );
    let lone = Expression::apply(Operator::And, vec![leaf("i")]);
    assert_eq!(
        lone.shape(leaf_shape).unwrap_err()[0].to_string(),
        "`∧(i)`: the operator takes 2 or more arguments, not 1"
    );
}

// Graphs and the engine over events.

fn intervals(result: &EventList) -> &[TimeIntervalEvent<()>] {
    result.as_intervals().expect("the result is intervals")
}

/// `a = [[0, 10)]`, `b = [[4, 6)]`, `c = [[0, 5)]`, `d = [[3, 8)]`, and `p`
/// points of floats.
fn bindings() -> EventBindings {
    EventBindings::new()
        .intervals("a", [span(0, 10)])
        .intervals("b", [span(4, 6)])
        .intervals("c", [span(0, 5)])
        .intervals("d", [span(3, 8)])
        .points(
            "p",
            [
                TimePointEvent::new(5, 1.0),
                TimePointEvent::new(2, 2.0),
                TimePointEvent::new(5, 3.0),
            ],
        )
}

fn output(name: &str, expression: Expression) -> (String, Expression) {
    (name.to_owned(), expression)
}

#[test]
fn a_shifted_difference_is_evaluated_over_events() {
    let pattern = leaf("a").and(!leaf("b")).shift(1);
    let result = pattern.evaluate(&bindings()).unwrap();
    assert_eq!(intervals(&result), [span(1, 5), span(7, 11)]);
    assert_eq!(result.shape(), Shape::Intervals);
}

#[test]
fn a_union_merges_overlapping_intervals() {
    let result = leaf("c").or(leaf("d")).evaluate(&bindings()).unwrap();
    assert_eq!(intervals(&result), [span(0, 8)]);
}

#[test]
fn an_and_or_an_or_of_three_reads_every_argument() {
    let bindings = bindings();
    let all = leaf("a").and(leaf("c")).and(leaf("d"));
    assert_eq!(intervals(&all.evaluate(&bindings).unwrap()), [span(3, 5)]);
    let any = leaf("b").or(leaf("c")).or(leaf("d").shift(10));
    assert_eq!(
        intervals(&any.evaluate(&bindings).unwrap()),
        [span(0, 6), span(13, 18)]
    );
}

#[test]
fn shifting_points_back_keeps_their_values_sorted_by_time() {
    let result = leaf("p").shift(-3).evaluate(&bindings()).unwrap();
    assert_eq!(result.shape(), Shape::Points(DType::Float));
    assert_eq!(
        result.as_points().unwrap(),
        [
            TimePointEvent::new(-1, Value::from(2.0)),
            TimePointEvent::new(2, Value::from(1.0)),
            TimePointEvent::new(2, Value::from(3.0)),
        ]
    );
    assert_eq!(result.as_intervals(), None);
}

#[test]
fn bound_intervals_are_kept_normalized_without_their_values() {
    let bindings = EventBindings::new().intervals(
        "a",
        [
            TimeIntervalEvent::new(6, 9, 'x').unwrap(),
            TimeIntervalEvent::new(0, 4, 'y').unwrap(),
            TimeIntervalEvent::new(4, 5, 'z').unwrap(),
        ],
    );
    assert_eq!(
        bindings.get("a"),
        Some(&EventList::Intervals(vec![span(0, 5), span(6, 9)]))
    );
    assert_eq!(bindings.get("b"), None);
}

#[test]
fn points_bound_empty_keep_their_dtype() {
    let bindings = EventBindings::new().points("p", Vec::<TimePointEvent<i64>>::new());
    let result = leaf("p").shift(4).evaluate(&bindings).unwrap();
    assert_eq!(
        result,
        EventList::Points {
            dtype: DType::Integer,
            points: vec![]
        }
    );
}

#[test]
fn point_values_of_mixed_dtypes_are_refused_when_bound() {
    let mixed = [
        TimePointEvent::new(0, Value::from(1.5)),
        TimePointEvent::new(1, Value::from("on")),
    ];
    assert_eq!(
        EventBindings::new().point_values("p", DType::Float, mixed),
        Err(ValueTypeError {
            expected: DType::Float,
            found: DType::Text
        })
    );
    let bound = EventBindings::new()
        .point_values(
            "p",
            DType::Text,
            [TimePointEvent::new(3, Value::from("on"))],
        )
        .unwrap();
    assert_eq!(
        bound.get("p").map(EventList::shape),
        Some(Shape::Points(DType::Text))
    );
}

#[test]
fn the_complement_of_nothing_is_the_whole_range() {
    let bindings = EventBindings::new().intervals("e", Vec::<TimeIntervalEvent<()>>::new());
    let result = (!leaf("e")).evaluate(&bindings).unwrap();
    assert_eq!(intervals(&result), [span(i64::MIN, i64::MAX)]);
}

#[test]
fn random_trees_over_events_agree_with_the_oracle() {
    const DEPTH: u64 = 4;
    let oracles = [
        Oracle::for_depth(DEPTH),
        Oracle::for_depth(DEPTH).with_transform(TransformDefinition::Pointwise),
    ];
    for_each_seed(property_cases(), |random, _| {
        let leaves: BTreeMap<String, Vec<TimeIntervalEvent<()>>> = INTERVAL_NAMES
            .iter()
            .map(|name| ((*name).to_owned(), spans(random, 5)))
            .collect();
        let bindings = leaves
            .iter()
            .fold(EventBindings::new(), |bindings, (name, spans)| {
                bindings.intervals(name.as_str(), spans.iter().copied())
            });
        let tree = interval_tree(random, DEPTH, &INTERVAL_NAMES);
        let result = tree.evaluate(&bindings).unwrap();
        for oracle in &oracles {
            let expected = oracle.spans(&oracle.truth(&tree, &leaves));
            assert_eq!(intervals(&result), expected, "for {tree}");
        }
    });
}

#[test]
fn a_graph_of_two_expressions_sharing_a_subexpression_gives_both() {
    let bindings = bindings();
    let shared = leaf("a").and(!leaf("b"));
    let graph = Graph::compile(
        [
            output("pieces", shared.clone()),
            output("later", shared.transform(1, 3)),
        ],
        &bindings,
    )
    .unwrap();
    let outputs = graph.evaluate(&bindings).unwrap();
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].0, "pieces");
    assert_eq!(intervals(&outputs[0].1), [span(0, 4), span(6, 10)]);
    assert_eq!(outputs[1].0, "later");
    assert_eq!(intervals(&outputs[1].1), [span(1, 13)]);
    assert_eq!(
        graph
            .outputs()
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["pieces", "later"]
    );
}

#[test]
fn two_outputs_of_the_same_node_both_get_its_value() {
    let bindings = bindings();
    let graph =
        Graph::compile([output("x", leaf("a")), output("y", leaf("a"))], &bindings).unwrap();
    assert_eq!(graph.nodes().len(), 1);
    assert_eq!(graph.outputs()[0].1, graph.outputs()[1].1);
    let outputs = graph.evaluate(&bindings).unwrap();
    assert_eq!(intervals(&outputs[0].1), [span(0, 10)]);
    assert_eq!(intervals(&outputs[1].1), [span(0, 10)]);
}

/// The events layer, counting how many times each leaf is read, and without
/// `transform`.
struct Counting {
    bindings: EventBindings,
    reads: RefCell<BTreeMap<String, usize>>,
}

impl Counting {
    fn new(bindings: EventBindings) -> Self {
        Self {
            bindings,
            reads: RefCell::new(BTreeMap::new()),
        }
    }
}

impl Layer for Counting {
    type Value = EventList;

    fn name(&self) -> &str {
        "counting"
    }

    fn leaf_shape(&self, name: &str) -> Option<Shape> {
        self.bindings.leaf_shape(name)
    }

    fn implements(&self, operator: &Operator, arguments: &[Shape]) -> bool {
        !matches!(operator, Operator::Transform { .. })
            && self.bindings.implements(operator, arguments)
    }

    fn read(&self, name: &str) -> Result<Cow<'_, EventList>, EvaluationError> {
        *self.reads.borrow_mut().entry(name.to_owned()).or_default() += 1;
        self.bindings.read(name)
    }

    fn apply(
        &self,
        operator: &Operator,
        arguments: &[&EventList],
    ) -> Result<EventList, EvaluationError> {
        self.bindings.apply(operator, arguments)
    }
}

#[test]
fn each_leaf_is_one_node_read_once() {
    let layer = Counting::new(bindings());
    let graph = Graph::compile(
        [
            output("first", leaf("a").and(!leaf("b")).or(leaf("a").shift(2))),
            output("second", leaf("b").or(leaf("a"))),
        ],
        &layer,
    )
    .unwrap();
    let leaf_nodes: Vec<&str> = graph
        .nodes()
        .iter()
        .filter_map(|node| match node {
            Node::Leaf { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(leaf_nodes, ["a", "b"]);
    graph.evaluate(&layer).unwrap();
    assert_eq!(
        *layer.reads.borrow(),
        BTreeMap::from([("a".to_owned(), 1), ("b".to_owned(), 1)])
    );
}

#[test]
fn nodes_read_only_earlier_nodes() {
    let graph = Graph::compile(
        [output("x", leaf("a").and(!leaf("b")).shift(1))],
        &bindings(),
    )
    .unwrap();
    for (index, node) in graph.nodes().iter().enumerate() {
        if let Node::Apply { inputs, .. } = node {
            assert!(inputs.iter().all(|input| input.index() < index));
        }
    }
    assert_eq!(graph.node(graph.outputs()[0].1).shape(), Shape::Intervals);
}

#[test]
fn an_operator_the_layer_does_not_implement_is_a_shape_error_naming_it() {
    let layer = Counting::new(bindings());
    let errors = Graph::compile([output("x", leaf("a").transform(1, 2))], &layer).unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::NotImplemented {
            node: "transform(a, 1, 2)".to_owned(),
            operator: Operator::Transform { alpha: 1, beta: 2 },
            layer: "counting".to_owned(),
            found: vec![Shape::Intervals],
        }]
    );
    assert_eq!(
        errors[0].to_string(),
        "`transform(a, 1, 2)`: the counting layer does not implement the operator over intervals"
    );
}

#[test]
fn every_shape_error_is_listed_at_compile() {
    let errors = Graph::compile(
        [
            output("x", leaf("p").and(leaf("a"))),
            output("y", leaf("missing").or(leaf("p").transform(1, 2))),
            output("x", leaf("a")),
        ],
        &bindings(),
    )
    .unwrap_err();
    let points = Shape::Points(DType::Float);
    assert_eq!(
        errors,
        [
            ShapeError::WrongShape {
                node: "p ∧ a".to_owned(),
                operator: Operator::And,
                found: vec![points, Shape::Intervals],
            },
            ShapeError::UnknownStream {
                name: "missing".to_owned()
            },
            ShapeError::WrongShape {
                node: "transform(p, 1, 2)".to_owned(),
                operator: Operator::Transform { alpha: 1, beta: 2 },
                found: vec![points],
            },
            ShapeError::DuplicateOutput {
                name: "x".to_owned()
            },
        ]
    );
    assert_eq!(
        errors[3].to_string(),
        "the output name `x` is given more than once"
    );
}

#[test]
fn duplicate_output_names_are_an_error() {
    let errors = Graph::compile(
        [output("x", leaf("a")), output("x", leaf("b"))],
        &bindings(),
    )
    .unwrap_err();
    assert_eq!(
        errors,
        [ShapeError::DuplicateOutput {
            name: "x".to_owned()
        }]
    );
}

#[test]
fn an_unbound_leaf_fails_at_compile_or_at_evaluation() {
    assert_eq!(
        leaf("a").or(leaf("z")).evaluate(&bindings()),
        Err(EvaluationError::Shape(vec![ShapeError::UnknownStream {
            name: "z".to_owned()
        }]))
    );
    let error = leaf("y").or(leaf("z")).evaluate(&bindings()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the expressions do not compile: no stream is known as `y`; \
         no stream is known as `z`"
    );
    let graph = Graph::compile([output("x", !leaf("a"))], &bindings()).unwrap();
    let error = graph.evaluate(&EventBindings::new()).unwrap_err();
    assert_eq!(
        error,
        EvaluationError::UnknownStream {
            name: "a".to_owned()
        }
    );
    assert_eq!(error.to_string(), "no stream is known as `a`");
}

#[test]
fn a_leaf_bound_to_another_shape_fails_at_evaluation() {
    let graph = Graph::compile([output("x", leaf("a").shift(1))], &bindings()).unwrap();
    let other = EventBindings::new().points("a", [TimePointEvent::new(0, true)]);
    assert_eq!(
        graph.evaluate(&other),
        Err(EvaluationError::LeafShape {
            name: "a".to_owned(),
            expected: Shape::Intervals,
            found: Shape::Points(DType::Bool),
        })
    );
    assert_eq!(
        graph.evaluate(&other).unwrap_err().to_string(),
        "the leaf `a` is bound to points of bool, and the graph was compiled for intervals"
    );
}

#[test]
fn the_events_layer_refuses_values_it_has_no_implementation_for() {
    let bindings = bindings();
    let points = bindings.get("p").unwrap();
    assert_eq!(
        bindings.apply(&Operator::Not, &[points]),
        Err(EvaluationError::NotImplemented {
            operator: Operator::Not,
            layer: "events".to_owned(),
            found: vec![Shape::Points(DType::Float)],
        })
    );
    let error = bindings
        .apply(&Operator::Shift { alpha: -2 }, &[points, points])
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the events layer does not implement `shift(-2)` over points of float, points of float"
    );
}

#[test]
fn a_graph_is_written_in_dot() {
    let graph = Graph::compile(
        [
            output("x", leaf("a").and(!leaf("b"))),
            output("say \"hi\"", leaf("a").shift(2)),
        ],
        &bindings(),
    )
    .unwrap();
    let expected = r#"digraph {
    n0 [shape=ellipse, label="a\nintervals"];
    n1 [shape=ellipse, label="b\nintervals"];
    n2 [shape=box, label="¬\nintervals"];
    n1 -> n2;
    n3 [shape=box, label="∧\nintervals"];
    n0 -> n3;
    n2 -> n3;
    n4 [shape=box, label="shift(2)\nintervals"];
    n0 -> n4;
    o0 [shape=note, label="x"];
    n3 -> o0;
    o1 [shape=note, label="say \"hi\""];
    n4 -> o1;
}
"#;
    assert_eq!(graph.to_dot(), expected);
}

// The engine over sequences.

fn timeline(label: &str, spans: Vec<TimeIntervalEvent<()>>) -> Sequence {
    Sequence::from(TimeIntervalSequence::from_spans(label, spans))
}

/// The sequences layer over `sequences`, whose labels differ.
fn over(sequences: &[Sequence]) -> SequenceBindings<'_> {
    SequenceBindings::new(sequences).expect("the labels of the test sequences differ")
}

/// `a = [[0, 10)]`, `b = [[3, 9)]`, timelines, and `p` points of floats.
fn sequences() -> Vec<Sequence> {
    vec![
        timeline("a", vec![span(0, 10)]),
        timeline("b", vec![span(3, 9)]),
        Sequence::from(TimePointSequence::from_events(
            "p",
            vec![
                TimePointEvent::new(5, 1.0),
                TimePointEvent::new(2, 2.0),
                TimePointEvent::new(5, 3.0),
            ],
        )),
    ]
}

fn spans_of(sequence: &Sequence) -> &[TimeIntervalEvent<()>] {
    sequence
        .as_time_interval()
        .expect("the result is a timeline")
        .as_slice()
}

#[test]
fn a_transformed_difference_is_evaluated_over_sequences_and_labelled_with_itself() {
    let sequences = sequences();
    let pattern = leaf("a").and(!leaf("b")).transform(2, 5);
    let result = pattern.evaluate(&over(&sequences)).unwrap();
    // a ∧ ¬b is [0, 3) and [9, 10); their starts move by 2, their ends by 5.
    assert_eq!(spans_of(&result), [span(2, 8), span(11, 15)]);
    assert_eq!(result.label(), "transform(a ∧ ¬b, 2, 5)");
    assert_eq!(result.label(), pattern.to_string());
}

#[test]
fn shifting_a_point_sequence_back_keeps_its_values_and_dtype() {
    let sequences = sequences();
    let result = leaf("p").shift(-3).evaluate(&over(&sequences)).unwrap();
    assert_eq!(result.label(), "shift(p, -3)");
    assert_eq!(result.dtype(), Some(DType::Float));
    assert_eq!(
        result.as_time_point::<f64>().unwrap().as_slice(),
        [
            TimePointEvent::new(-1, 2.0),
            TimePointEvent::new(2, 1.0),
            TimePointEvent::new(2, 3.0),
        ]
    );
}

#[test]
fn evaluating_over_sequences_leaves_them_unchanged() {
    let sequences = sequences();
    let before = sequences.clone();
    (!leaf("a")).shift(4).evaluate(&over(&sequences)).unwrap();
    assert_eq!(sequences, before);
}

#[test]
fn two_sequences_with_the_same_label_are_an_error() {
    let sequences = [
        timeline("a", vec![span(0, 1)]),
        timeline("a", vec![span(5, 6)]),
    ];
    let duplicate = EvaluationError::DuplicateLabel {
        label: "a".to_owned(),
    };
    assert_eq!(
        SequenceBindings::new(&sequences).map(|_| ()),
        Err(duplicate.clone())
    );
    // Even when the expression would not read the label.
    let other = [
        sequences[0].clone(),
        sequences[1].clone(),
        timeline("b", vec![]),
    ];
    assert_eq!(
        SequenceBindings::new(&other).map(|_| ()),
        Err(duplicate.clone())
    );
    assert_eq!(duplicate.to_string(), "two sequences are labelled `a`");
}

/// The error of `a ∧ x ∧ y` when only `a` is known: `x` and `y`, both.
fn unknown_x_and_y() -> Vec<ShapeError> {
    vec![
        ShapeError::UnknownStream {
            name: "x".to_owned(),
        },
        ShapeError::UnknownStream {
            name: "y".to_owned(),
        },
    ]
}

#[test]
fn every_unknown_stream_is_listed_by_evaluate_and_compile_over_sequences() {
    let sequences = [timeline("a", vec![span(0, 10)])];
    let layer = over(&sequences);
    let pattern = leaf("a").and(leaf("x")).and(leaf("y"));
    let expected = EvaluationError::Shape(unknown_x_and_y());
    assert_eq!(pattern.evaluate(&layer), Err(expected.clone()));
    assert_eq!(
        Graph::compile([output("pattern", pattern)], &layer).map(|_| ()),
        Err(unknown_x_and_y())
    );
    assert_eq!(
        expected.to_string(),
        "the expressions do not compile: no stream is known as `x`; no stream is known as `y`"
    );
    // Listed with an error of shape elsewhere in the tree, and over no sequence.
    let points = [Sequence::from(TimePointSequence::from_events(
        "p",
        vec![TimePointEvent::new(0, 1.0)],
    ))];
    assert_eq!(
        (!leaf("y")).and(!leaf("p")).evaluate(&over(&points)),
        Err(EvaluationError::Shape(vec![
            ShapeError::UnknownStream {
                name: "y".to_owned()
            },
            ShapeError::WrongShape {
                node: "¬p".to_owned(),
                operator: Operator::Not,
                found: vec![Shape::Points(DType::Float)],
            },
        ]))
    );
    assert_eq!(
        leaf("x").evaluate(&over(&[])),
        Err(EvaluationError::Shape(vec![ShapeError::UnknownStream {
            name: "x".to_owned()
        }]))
    );
}

#[test]
fn a_repeated_unknown_stream_is_listed_once_in_order_of_first_appearance() {
    let sequences = [timeline("a", vec![span(0, 10)])];
    let layer = over(&sequences);
    let events = EventBindings::new().intervals("a", [span(0, 10)]);
    let unknown = |name: &str| ShapeError::UnknownStream {
        name: name.to_owned(),
    };
    for (pattern, expected) in [
        (leaf("x").and(leaf("x")), vec![unknown("x")]),
        (
            leaf("x").and(leaf("y")).or(leaf("x")),
            vec![unknown("x"), unknown("y")],
        ),
        (
            leaf("x").and(leaf("y")).and(leaf("x")),
            vec![unknown("x"), unknown("y")],
        ),
        (
            leaf("y").and(leaf("a")).or(leaf("x").and(leaf("y"))),
            vec![unknown("y"), unknown("x")],
        ),
    ] {
        assert_eq!(
            Graph::compile([output("pattern", pattern.clone())], &layer).map(|_| ()),
            Err(expected.clone()),
            "for {pattern}"
        );
        assert_eq!(
            pattern.evaluate(&layer),
            Err(EvaluationError::Shape(expected.clone())),
            "for {pattern} over sequences"
        );
        assert_eq!(
            pattern.evaluate(&events),
            Err(EvaluationError::Shape(expected.clone())),
            "for {pattern} over events"
        );
        assert_eq!(
            pattern.shape(|name| (name == "a").then_some(Shape::Intervals)),
            Err(expected),
            "for {pattern} through shape"
        );
    }
}

#[test]
fn an_unknown_stream_shared_by_two_outputs_is_listed_once() {
    let sequences = [timeline("a", vec![span(0, 10)])];
    let layer = over(&sequences);
    let events = EventBindings::new().intervals("a", [span(0, 10)]);
    let unknown = |name: &str| ShapeError::UnknownStream {
        name: name.to_owned(),
    };
    let outputs = [
        output("first", leaf("x").and(leaf("a"))),
        output("second", leaf("y").or(leaf("x"))),
    ];
    let expected = vec![unknown("x"), unknown("y")];
    assert_eq!(
        Graph::compile(outputs.clone(), &layer).map(|_| ()),
        Err(expected.clone())
    );
    assert_eq!(Graph::compile(outputs, &events).map(|_| ()), Err(expected));
}

#[test]
fn every_unknown_stream_is_listed_by_evaluate_and_compile_over_events() {
    let layer = EventBindings::new().intervals("a", [span(0, 10)]);
    let pattern = leaf("a").and(leaf("x")).and(leaf("y"));
    assert_eq!(
        pattern.evaluate(&layer),
        Err(EvaluationError::Shape(unknown_x_and_y()))
    );
    assert_eq!(
        Graph::compile([output("pattern", pattern)], &layer).map(|_| ()),
        Err(unknown_x_and_y())
    );
}

#[test]
fn a_tree_that_does_not_compile_over_sequences_lists_its_shape_errors() {
    let sequences = sequences();
    assert_eq!(
        (!leaf("p")).evaluate(&over(&sequences)),
        Err(EvaluationError::Shape(vec![ShapeError::WrongShape {
            node: "¬p".to_owned(),
            operator: Operator::Not,
            found: vec![Shape::Points(DType::Float)],
        }]))
    );
}

#[test]
fn an_open_interval_gives_the_not_implemented_error_naming_its_sequence() {
    let mut open = TimeIntervalSequence::new("door");
    open.start_at(10).unwrap();
    let sequences = [Sequence::from(open), timeline("a", vec![span(0, 5)])];
    let open_interval = EvaluationError::Operator(OperatorError::OpenInterval {
        label: "door".to_owned(),
    });
    let refused = Err(open_interval.clone());
    assert_eq!(
        leaf("a").and(leaf("door")).evaluate(&over(&sequences)),
        refused
    );
    assert_eq!(
        leaf("a")
            .or(leaf("a"))
            .or(leaf("door"))
            .evaluate(&over(&sequences)),
        refused
    );
    assert_eq!((!leaf("door")).evaluate(&over(&sequences)), refused);
    assert_eq!(leaf("door").shift(1).evaluate(&over(&sequences)), refused);
    assert_eq!(
        leaf("door").transform(1, 2).evaluate(&over(&sequences)),
        refused
    );
    assert_eq!(
        open_interval.to_string(),
        "the timeline `door` has an open interval, which operators do not support yet"
    );
    // A leaf on its own is read, not operated on.
    let read = leaf("door").evaluate(&over(&sequences)).unwrap();
    assert!(read.as_time_interval().unwrap().is_open());
    assert_eq!(read.label(), "door");
}

#[test]
fn a_graph_over_sequences_labels_each_output_with_its_name() {
    let sequences = sequences();
    let bindings = SequenceBindings::new(&sequences).unwrap();
    let graph = Graph::compile(
        [
            output("outside", leaf("a").and(!leaf("b"))),
            output("earlier", leaf("p").shift(-1)),
            output("same a", leaf("a")),
        ],
        &bindings,
    )
    .unwrap();
    let outputs = graph.evaluate(&bindings).unwrap();
    let labels: Vec<(&str, &str)> = outputs
        .iter()
        .map(|(name, sequence)| (name.as_str(), sequence.label()))
        .collect();
    assert_eq!(
        labels,
        [
            ("outside", "outside"),
            ("earlier", "earlier"),
            ("same a", "same a")
        ]
    );
    assert_eq!(spans_of(&outputs[0].1), [span(0, 3), span(9, 10)]);
    assert_eq!(spans_of(&outputs[2].1), [span(0, 10)]);
    // The sequence read as an output keeps its own label.
    assert_eq!(bindings.get("a").map(Sequence::label), Some("a"));
}

#[test]
fn the_sequences_layer_gives_the_shape_of_each_label() {
    let sequences = sequences();
    let bindings = SequenceBindings::new(&sequences).unwrap();
    assert_eq!(bindings.name(), "sequences");
    assert_eq!(bindings.leaf_shape("a"), Some(Shape::Intervals));
    assert_eq!(bindings.leaf_shape("p"), Some(Shape::Points(DType::Float)));
    assert_eq!(bindings.leaf_shape("z"), None);
    assert_eq!(bindings.get("z"), None);
    assert_eq!(
        bindings.read("z").map(|_| ()),
        Err(EvaluationError::UnknownStream {
            name: "z".to_owned()
        })
    );
}

#[test]
fn the_sequences_layer_refuses_values_it_has_no_implementation_for() {
    let sequences = sequences();
    let bindings = SequenceBindings::new(&sequences).unwrap();
    let points = bindings.get("p").unwrap();
    let a = bindings.get("a").unwrap();
    assert_eq!(
        bindings.apply(&Operator::And, &[a, points]),
        Err(EvaluationError::NotImplemented {
            operator: Operator::And,
            layer: "sequences".to_owned(),
            found: vec![Shape::Intervals, Shape::Points(DType::Float)],
        })
    );
    assert_eq!(
        bindings.apply(&Operator::Shift { alpha: 1 }, &[a, a]),
        Err(EvaluationError::NotImplemented {
            operator: Operator::Shift { alpha: 1 },
            layer: "sequences".to_owned(),
            found: vec![Shape::Intervals, Shape::Intervals],
        })
    );
}

/// A random tree of shifts over the points `p`, of at most `depth` levels.
fn point_tree(random: &mut common::Random, depth: u64) -> Expression {
    let mut tree = leaf("p");
    for _ in 0..random.below(depth + 1) {
        tree = tree.shift(random.between(-5, 6));
    }
    tree
}

#[test]
fn both_engines_agree_on_random_trees() {
    for_each_seed(property_cases(), |random, _| {
        let leaves: BTreeMap<String, Vec<TimeIntervalEvent<()>>> = INTERVAL_NAMES
            .iter()
            .map(|name| ((*name).to_owned(), spans(random, 5)))
            .collect();
        let points: Vec<TimePointEvent<i64>> = (0..random.below(6))
            .map(|value| TimePointEvent::new(random.between(-10, 10), value as i64))
            .collect();
        let bindings = leaves
            .iter()
            .fold(EventBindings::new(), |bindings, (name, spans)| {
                bindings.intervals(name.as_str(), spans.iter().copied())
            })
            .points("p", points.iter().cloned());
        let mut sequences: Vec<Sequence> = leaves
            .iter()
            .map(|(name, spans)| timeline(name, spans.clone()))
            .collect();
        sequences.push(Sequence::from(TimePointSequence::from_events("p", points)));

        let tree = interval_tree(random, 4, &INTERVAL_NAMES);
        let over_events = tree.evaluate(&bindings).unwrap();
        let over_sequences = tree.evaluate(&over(&sequences)).unwrap();
        assert_eq!(
            spans_of(&over_sequences),
            intervals(&over_events),
            "for {tree}"
        );
        assert_eq!(over_sequences.label(), tree.to_string());

        let tree = point_tree(random, 3);
        let over_events = tree.evaluate(&bindings).unwrap();
        let over_sequences = tree.evaluate(&over(&sequences)).unwrap();
        let as_values: Vec<TimePointEvent<Value>> = over_sequences
            .as_time_point::<i64>()
            .expect("the result is points of integers")
            .iter()
            .map(|point| point.map(Value::from))
            .collect();
        assert_eq!(Some(&as_values[..]), over_events.as_points(), "for {tree}");
    });
}

#[test]
fn the_sequence_methods_agree_with_the_operators_on_their_results() {
    for_each_seed(property_cases(), |random, _| {
        let sequences: Vec<Sequence> = INTERVAL_NAMES
            .iter()
            .map(|name| timeline(name, spans(random, 5)))
            .collect();
        let bindings = over(&sequences);
        // A bare leaf is returned as it is, with its own observation time, so
        // trees are drawn until each is an operator result.
        let mut operator_tree = || loop {
            let tree = interval_tree(random, 4, &INTERVAL_NAMES);
            if !matches!(tree, Expression::Leaf(_)) {
                break tree;
            }
        };
        let first = operator_tree();
        let second = operator_tree();
        let evaluate = |tree: &Expression| tree.evaluate(&bindings).unwrap();
        let first_value = evaluate(&first);
        let second_value = evaluate(&second);
        let first_result = first_value.as_time_interval().unwrap();
        let second_result = second_value.as_time_interval().unwrap();
        let everything = Some(ObservationTime::everything());

        let by_methods = [
            (first_result.complement(), !first.clone()),
            (
                first_result.union(second_result),
                first.clone().or(second.clone()),
            ),
            (
                first_result.intersection(second_result),
                first.clone().and(second.clone()),
            ),
        ];
        assert_eq!(first_result.observation_time(), everything, "for {first}");
        for (by_method, by_operator) in by_methods {
            assert_eq!(
                by_method.as_slice(),
                spans_of(&evaluate(&by_operator)),
                "for {by_operator}"
            );
            assert_eq!(
                by_method.observation_time(),
                everything,
                "for {by_operator}"
            );
        }
    });
}

// Value operators.

fn value_operators(constant: impl Into<Value>) -> [Operator; 3] {
    let constant = constant.into();
    [
        Operator::Equals {
            constant: constant.clone(),
        },
        Operator::Less {
            constant: constant.clone(),
        },
        Operator::Greater { constant },
    ]
}

const DTYPES: [DType; 4] = [DType::Bool, DType::Integer, DType::Float, DType::Text];

fn a_constant_of(dtype: DType) -> Value {
    match dtype {
        DType::Bool => Value::from(true),
        DType::Integer => Value::from(3_i64),
        DType::Float => Value::from(3.0),
        _ => Value::from("start"),
    }
}

/// `expression` evaluated over `X` bound to `points` at both layers: the
/// points of the events layer, and the sequence of the sequences layer,
/// checked to hold the same points.
fn value_filter_at_both_layers<T>(
    expression: &Expression,
    points: &[TimePointEvent<T>],
) -> Vec<TimePointEvent<T>>
where
    T: chronoloom::PointValue + Into<Value> + TryFrom<Value> + core::fmt::Debug,
    <T as TryFrom<Value>>::Error: core::fmt::Debug,
    Sequence: From<TimePointSequence<T>>,
{
    let events = EventBindings::new().points("X", points.to_vec());
    let over_events = expression.evaluate(&events).expect("X is bound to points");
    assert_eq!(over_events.shape(), Shape::Points(T::DTYPE));
    let over_events: Vec<TimePointEvent<T>> = over_events
        .as_points()
        .expect("the result is points")
        .iter()
        .map(|point| {
            point
                .clone()
                .map(|value| T::try_from(value).expect("of the dtype"))
        })
        .collect();

    let sequences = [Sequence::from(TimePointSequence::from_events(
        "X",
        points.to_vec(),
    ))];
    let sequence = expression
        .evaluate(&over(&sequences))
        .expect("X is a point sequence");
    assert_eq!(sequence.label(), expression.to_string());
    assert_eq!(sequence.unit(), None);
    assert_eq!(
        sequence.observation_time(),
        Some(ObservationTime::everything())
    );
    let over_sequences = sequence
        .as_time_point::<T>()
        .expect("the result is a point sequence of the dtype")
        .as_slice()
        .to_vec();

    assert_eq!(over_events, over_sequences);
    over_events
}

#[test]
fn value_operators_keep_the_shape_of_points_of_any_dtype() {
    for dtype in DTYPES {
        for operator in value_operators(a_constant_of(dtype)) {
            assert_eq!(
                operator.signature(&[Shape::Points(dtype)]),
                Ok(Shape::Points(dtype))
            );
        }
    }
}

#[test]
fn value_operators_refuse_intervals_and_two_arguments() {
    for operator in value_operators(1.0) {
        assert!(matches!(
            operator.signature(&[Shape::Intervals]),
            Err(ShapeError::WrongShape { .. })
        ));
        assert!(matches!(
            operator.signature(&[POINTS, POINTS]),
            Err(ShapeError::Arity {
                minimum: 1,
                maximum: Some(1),
                found: 2,
                ..
            })
        ));
    }
}

#[test]
fn value_operators_are_past_only_values_and_never_expand() {
    for operator in value_operators(1.0) {
        assert_eq!(operator.category(), Category::Value);
        assert_eq!(operator.causality(), Causality::PastOnly);
        assert_eq!(operator.expand(&[leaf("X")]), None);
    }
    assert_eq!(
        leaf("X").greater(1.0).shift(-2).causality(),
        Causality::BoundedFuture(2)
    );
}

#[test]
fn the_builders_give_the_value_operators() {
    let operators: Vec<Operator> = [
        leaf("X").equals(1.0),
        leaf("X").less(1.0),
        leaf("X").greater(1.0),
    ]
    .into_iter()
    .map(|expression| match expression {
        Expression::Apply {
            operator,
            arguments,
        } => {
            assert_eq!(arguments, [leaf("X")]);
            operator
        }
        Expression::Leaf(_) => panic!("a builder gives a node"),
        _ => panic!("no other kind of node"),
    })
    .collect();
    assert_eq!(operators, value_operators(1.0));
    assert_eq!(
        leaf("motion").equals("start"),
        Expression::apply(
            Operator::Equals {
                constant: Value::from("start")
            },
            vec![leaf("motion")]
        )
    );
}

#[test]
fn greater_keeps_the_points_above_the_constant_at_both_layers() {
    let points = [
        TimePointEvent::new(0, 4.0),
        TimePointEvent::new(2, 12.0),
        TimePointEvent::new(4, 10.0),
        TimePointEvent::new(6, 30.5),
    ];
    let above = value_filter_at_both_layers(&leaf("X").greater(10.0), &points);
    assert_eq!(
        above,
        [TimePointEvent::new(2, 12.0), TimePointEvent::new(6, 30.5)]
    );
}

#[test]
fn value_operators_compare_booleans_with_false_below_true() {
    let points = [
        TimePointEvent::new(1, false),
        TimePointEvent::new(2, true),
        TimePointEvent::new(3, true),
    ];
    let at = |expression: Expression| -> Vec<i64> {
        value_filter_at_both_layers(&expression, &points)
            .iter()
            .map(TimePointEvent::timestamp)
            .collect()
    };
    assert_eq!(at(leaf("X").equals(true)), [2, 3]);
    assert_eq!(at(leaf("X").equals(false)), [1]);
    assert_eq!(at(leaf("X").less(true)), [1]);
    assert_eq!(at(leaf("X").less(false)), [] as [i64; 0]);
    assert_eq!(at(leaf("X").greater(false)), [2, 3]);
    assert_eq!(at(leaf("X").greater(true)), [] as [i64; 0]);
}

#[test]
fn value_operators_compare_integers_at_the_ends_of_the_range() {
    let points = [
        TimePointEvent::new(i64::MIN, i64::MIN),
        TimePointEvent::new(0, 0_i64),
        TimePointEvent::new(i64::MAX, i64::MAX),
    ];
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").greater(i64::MIN), &points),
        points[1..]
    );
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").less(i64::MAX), &points),
        points[..2]
    );
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").equals(i64::MAX), &points),
        points[2..]
    );
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").equals(i64::MIN), &points),
        points[..1]
    );
}

#[test]
fn a_nan_point_passes_no_value_operator_and_a_nan_constant_keeps_nothing() {
    let points = [
        TimePointEvent::new(1, f64::NAN),
        TimePointEvent::new(2, 1.0),
        TimePointEvent::new(3, f64::INFINITY),
        TimePointEvent::new(4, f64::NEG_INFINITY),
    ];
    let at = |expression: Expression| -> Vec<i64> {
        value_filter_at_both_layers(&expression, &points)
            .iter()
            .map(TimePointEvent::timestamp)
            .collect()
    };
    assert_eq!(at(leaf("X").greater(0.0)), [2, 3]);
    assert_eq!(at(leaf("X").less(0.0)), [4]);
    assert_eq!(at(leaf("X").equals(1.0)), [2]);
    assert_eq!(at(leaf("X").greater(f64::NEG_INFINITY)), [2, 3]);
    for operator in value_operators(f64::NAN) {
        assert_eq!(
            at(Expression::apply(operator, vec![leaf("X")])),
            [] as [i64; 0]
        );
    }
}

#[test]
fn value_operators_compare_text_lexicographically() {
    let points = [
        TimePointEvent::new(1, String::from("end")),
        TimePointEvent::new(3, String::from("start")),
        TimePointEvent::new(5, String::from("Start")),
        TimePointEvent::new(7, String::from("starting")),
    ];
    let at = |expression: Expression| -> Vec<i64> {
        value_filter_at_both_layers(&expression, &points)
            .iter()
            .map(TimePointEvent::timestamp)
            .collect()
    };
    assert_eq!(at(leaf("X").equals("start")), [3]);
    assert_eq!(at(leaf("X").less("start")), [1, 5]);
    assert_eq!(at(leaf("X").greater("start")), [7]);
}

#[test]
fn value_operators_over_no_point_give_no_point_of_the_dtype() {
    let none: [TimePointEvent<i64>; 0] = [];
    for operator in value_operators(3_i64) {
        let expression = Expression::apply(operator, vec![leaf("X")]);
        assert_eq!(value_filter_at_both_layers(&expression, &none), []);
    }
}

#[test]
fn value_operators_keep_every_point_or_none() {
    let points = [TimePointEvent::new(0, 5_i64), TimePointEvent::new(1, 6)];
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").greater(0_i64), &points),
        points
    );
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").less(0_i64), &points),
        []
    );
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").equals(7_i64), &points),
        []
    );
}

#[test]
fn value_operators_keep_points_at_one_instant_in_their_order() {
    let points = [
        TimePointEvent::new(4, 9_i64),
        TimePointEvent::new(4, 1),
        TimePointEvent::new(4, 7),
        TimePointEvent::new(4, 8),
    ];
    assert_eq!(
        value_filter_at_both_layers(&leaf("X").greater(5_i64), &points),
        [
            TimePointEvent::new(4, 9_i64),
            TimePointEvent::new(4, 7),
            TimePointEvent::new(4, 8)
        ]
    );
}

/// Whether `value` satisfies `operator`, by Rust's comparison operators on
/// the values.
fn satisfies(operator: &Operator, value: &Value) -> bool {
    match (operator, value) {
        (
            Operator::Equals {
                constant: Value::Float(c),
            },
            Value::Float(v),
        ) => v == c,
        (
            Operator::Less {
                constant: Value::Float(c),
            },
            Value::Float(v),
        ) => v < c,
        (
            Operator::Greater {
                constant: Value::Float(c),
            },
            Value::Float(v),
        ) => v > c,
        (
            Operator::Equals {
                constant: Value::Integer(c),
            },
            Value::Integer(v),
        ) => v == c,
        (
            Operator::Less {
                constant: Value::Integer(c),
            },
            Value::Integer(v),
        ) => v < c,
        (
            Operator::Greater {
                constant: Value::Integer(c),
            },
            Value::Integer(v),
        ) => v > c,
        _ => panic!("the property draws floats and integers"),
    }
}

#[test]
fn random_value_filters_agree_with_the_comparison_operators_at_both_layers() {
    for_each_seed(property_cases(), |random, _| {
        let count = random.below(12);
        let instants: Vec<i64> = (0..count).map(|_| random.between(-4, 4)).collect();
        let pick = random.below(3);
        if random.chance(1, 2) {
            let draw = |random: &mut common::Random| match random.below(8) {
                0 => f64::NAN,
                1 => -0.0,
                drawn => drawn as f64 / 2.0 - 2.0,
            };
            let points: Vec<TimePointEvent<f64>> = instants
                .iter()
                .map(|&instant| TimePointEvent::new(instant, draw(random)))
                .collect();
            let operator = value_operators(draw(random))[pick as usize].clone();
            let mut expected = points.clone();
            expected.sort_by_key(TimePointEvent::timestamp);
            expected.retain(|point| satisfies(&operator, &Value::from(*point.value())));
            let found =
                value_filter_at_both_layers(&Expression::apply(operator, vec![leaf("X")]), &points);
            assert_eq!(found, expected);
        } else {
            let points: Vec<TimePointEvent<i64>> = instants
                .iter()
                .map(|&instant| TimePointEvent::new(instant, random.between(-3, 3)))
                .collect();
            let operator = value_operators(random.between(-3, 3))[pick as usize].clone();
            let mut expected = points.clone();
            expected.sort_by_key(TimePointEvent::timestamp);
            expected.retain(|point| satisfies(&operator, &Value::from(*point.value())));
            let found =
                value_filter_at_both_layers(&Expression::apply(operator, vec![leaf("X")]), &points);
            assert_eq!(found, expected);
        }
    });
}

#[test]
fn a_constant_of_another_dtype_is_not_implemented_at_compile() {
    let events = EventBindings::new().points("X", [TimePointEvent::new(0, 1.0)]);
    let sequences = [Sequence::from(TimePointSequence::from_events(
        "X",
        vec![TimePointEvent::new(0, 1.0)],
    ))];
    let sequences = over(&sequences);
    for constant in [Value::from(true), Value::from(30_i64), Value::from("30")] {
        for operator in value_operators(constant) {
            let expression = Expression::apply(operator.clone(), vec![leaf("X")]);
            let expected = |layer: &str| {
                vec![ShapeError::NotImplemented {
                    node: expression.to_string(),
                    operator: operator.clone(),
                    layer: layer.to_owned(),
                    found: vec![Shape::Points(DType::Float)],
                }]
            };
            assert_eq!(
                Graph::compile([output("x", expression.clone())], &events).unwrap_err(),
                expected("events")
            );
            assert_eq!(
                Graph::compile([output("x", expression.clone())], &sequences).unwrap_err(),
                expected("sequences")
            );
        }
    }
    let error = &Graph::compile([output("x", leaf("X").greater(30_i64))], &events).unwrap_err()[0];
    assert_eq!(
        error.to_string(),
        "`X > 30`: the events layer does not implement the operator over points of float"
    );
}

#[test]
fn value_operators_over_intervals_are_refused_at_compile() {
    for operator in value_operators(1.0) {
        let expression = Expression::apply(operator, vec![leaf("a")]);
        let errors = Graph::compile([output("x", expression)], &bindings()).unwrap_err();
        assert!(matches!(
            &errors[..],
            [ShapeError::WrongShape { found, .. }] if *found == [Shape::Intervals]
        ));
    }
}

#[test]
fn the_layers_refuse_a_value_operator_over_values_they_cannot_compare() {
    let events = bindings();
    let mismatch = Operator::Greater {
        constant: Value::from(1_i64),
    };
    assert_eq!(
        events.apply(&mismatch, &[events.get("p").unwrap()]),
        Err(EvaluationError::NotImplemented {
            operator: mismatch.clone(),
            layer: "events".to_owned(),
            found: vec![Shape::Points(DType::Float)],
        })
    );
    assert!(events
        .apply(&mismatch, &[events.get("a").unwrap()])
        .is_err());
    let sequences = sequences();
    let sequences = over(&sequences);
    assert_eq!(
        sequences.apply(&mismatch, &[sequences.get("p").unwrap()]),
        Err(EvaluationError::NotImplemented {
            operator: mismatch.clone(),
            layer: "sequences".to_owned(),
            found: vec![Shape::Points(DType::Float)],
        })
    );
    assert!(sequences
        .apply(&mismatch, &[sequences.get("a").unwrap()])
        .is_err());
}

#[test]
fn each_value_operator_is_written_out() {
    assert_eq!(leaf("X").greater(10.0).to_string(), "X > 10.0");
    assert_eq!(
        leaf("motion").equals("start").to_string(),
        "motion = \"start\""
    );
    assert_eq!(leaf("count").less(3_i64).to_string(), "count < 3");
    assert_eq!(leaf("flag").equals(true).to_string(), "flag = true");
    assert_eq!(leaf("X").less(-0.5).to_string(), "X < -0.5");
    assert_eq!(leaf("X").equals(-0.0).to_string(), "X = -0.0");
    assert_eq!(leaf("X").greater(1e300).to_string(), "X > 1e300");
    assert_eq!(leaf("X").greater(f64::NAN).to_string(), "X > NaN");
    assert_eq!(
        leaf("door open").equals("say \"hi\" \\").to_string(),
        r#""door open" = "say \"hi\" \\""#
    );
    assert_eq!(leaf("X").equals("").to_string(), "X = \"\"");
}

#[test]
fn value_operators_bind_tighter_than_logic_and_parenthesise_compound_arguments() {
    let x = || leaf("X");
    assert_eq!(
        x().greater(5.0).and(x().less(10.0)).to_string(),
        "X > 5.0 ∧ X < 10.0"
    );
    assert_eq!(
        x().greater(5.0).or(x().less(1.0)).to_string(),
        "X > 5.0 ∨ X < 1.0"
    );
    assert_eq!((!x().greater(5.0)).to_string(), "¬X > 5.0");
    assert_eq!(x().shift(2).greater(1.0).to_string(), "shift(X, 2) > 1.0");
    assert_eq!(x().greater(1.0).shift(2).to_string(), "shift(X > 1.0, 2)");
    assert_eq!(x().greater(1.0).greater(2.0).to_string(), "(X > 1.0) > 2.0");
    assert_eq!((!x()).greater(1.0).to_string(), "(¬X) > 1.0");
    assert_eq!(x().and(leaf("Y")).greater(1.0).to_string(), "(X ∧ Y) > 1.0");
    assert_eq!(
        Expression::apply(
            Operator::Less {
                constant: Value::from(1.0)
            },
            vec![x(), leaf("Y")]
        )
        .to_string(),
        "<(X, Y, 1.0)"
    );
}

#[test]
fn a_value_operator_is_labelled_with_its_comparison_in_a_graph() {
    let events =
        EventBindings::new().points("motion", [TimePointEvent::new(0, String::from("start"))]);
    let graph =
        Graph::compile([output("starts", leaf("motion").equals("start"))], &events).unwrap();
    assert!(
        graph.to_dot().contains(r#"label="= \"start\"\n"#),
        "{}",
        graph.to_dot()
    );
}

#[test]
fn operators_with_float_constants_compare_and_hash_by_their_bits() {
    let state = std::hash::RandomState::new();
    let hash = |operator: &Operator| std::hash::BuildHasher::hash_one(&state, operator);
    let nan = Operator::Greater {
        constant: Value::from(f64::NAN),
    };
    assert_eq!(nan, nan.clone());
    assert_eq!(hash(&nan), hash(&nan.clone()));
    let positive = Operator::Equals {
        constant: Value::from(0.0),
    };
    let negative = Operator::Equals {
        constant: Value::from(-0.0),
    };
    assert_ne!(positive, negative);
    assert_ne!(hash(&positive), hash(&negative));
    assert_eq!(
        positive,
        Operator::Equals {
            constant: Value::from(0.0)
        }
    );
    assert_ne!(
        Operator::Equals {
            constant: Value::from(1.0)
        },
        Operator::Less {
            constant: Value::from(1.0)
        }
    );
    assert_ne!(
        Operator::Equals {
            constant: Value::from(1.0)
        },
        Operator::Equals {
            constant: Value::from(1_i64)
        }
    );
    assert_eq!(
        Operator::Less {
            constant: Value::from("a")
        },
        Operator::Less {
            constant: Value::from("a")
        }
    );
}

// Set operators on points, and the comparisons built from them.

/// `expression` evaluated over the point lists `bound`, each under its name,
/// at both layers: the points of the events layer, checked to be the points
/// of the sequences layer, or the error of both, the same but for the name
/// of the layer.
fn points_at_both_layers<T>(
    expression: &Expression,
    bound: &[(&str, Vec<TimePointEvent<T>>)],
) -> Result<Vec<TimePointEvent<T>>, EvaluationError>
where
    T: chronoloom::PointValue + Into<Value> + TryFrom<Value> + core::fmt::Debug,
    <T as TryFrom<Value>>::Error: core::fmt::Debug,
    Sequence: From<TimePointSequence<T>>,
{
    let events = bound
        .iter()
        .fold(EventBindings::new(), |bindings, (name, points)| {
            bindings.points(*name, points.clone())
        });
    let over_events = expression.evaluate(&events).map(|result| {
        assert_eq!(result.shape(), Shape::Points(T::DTYPE));
        result
            .as_points()
            .expect("the result is points")
            .iter()
            .map(|point| {
                point
                    .clone()
                    .map(|value| T::try_from(value).expect("of the dtype"))
            })
            .collect::<Vec<_>>()
    });

    let sequences: Vec<Sequence> = bound
        .iter()
        .map(|(name, points)| Sequence::from(TimePointSequence::from_events(*name, points.clone())))
        .collect();
    let over_sequences = expression.evaluate(&over(&sequences)).map(|sequence| {
        assert_eq!(sequence.label(), expression.to_string());
        assert_eq!(sequence.unit(), None);
        assert_eq!(
            sequence.observation_time(),
            Some(ObservationTime::everything())
        );
        sequence
            .as_time_point::<T>()
            .expect("the result is a point sequence of the dtype")
            .as_slice()
            .to_vec()
    });

    match (over_events, over_sequences) {
        (Ok(events), Ok(sequences)) => {
            // Written out, so a NaN compares equal to a NaN.
            assert_eq!(format!("{events:?}"), format!("{sequences:?}"));
            Ok(events)
        }
        (
            Err(EvaluationError::NotImplemented {
                operator,
                layer,
                found,
            }),
            Err(EvaluationError::NotImplemented {
                operator: operator_over_sequences,
                layer: sequences_layer,
                found: found_over_sequences,
            }),
        ) => {
            assert_eq!(operator, operator_over_sequences);
            assert_eq!(found, found_over_sequences);
            assert_eq!(
                (layer.as_str(), sequences_layer.as_str()),
                ("events", "sequences")
            );
            Err(EvaluationError::NotImplemented {
                operator,
                layer,
                found,
            })
        }
        (Err(events), Err(sequences)) if events == sequences => Err(events),
        (events, sequences) => panic!("the layers disagree: {events:?} and {sequences:?}"),
    }
}

fn pairs<T>(pairs: impl IntoIterator<Item = (i64, T)>) -> Vec<TimePointEvent<T>> {
    pairs
        .into_iter()
        .map(|(timestamp, value)| TimePointEvent::new(timestamp, value))
        .collect()
}

/// Whether `result` is the error of `operator` holding two or more values,
/// first at `timestamp`.
fn several_values(
    result: &Result<Vec<TimePointEvent<impl core::fmt::Debug>>, EvaluationError>,
    operator: &Operator,
    timestamp: i64,
) -> bool {
    matches!(
        result,
        Err(EvaluationError::SeveralValues { operator: named, timestamp: found })
            if named == operator && *found == timestamp
    )
}

#[test]
fn and_and_or_take_points_of_one_dtype_and_give_the_same() {
    for operator in [Operator::And, Operator::Or] {
        assert_eq!(operator.signature(&[POINTS, POINTS]), Ok(POINTS));
        assert_eq!(operator.signature(&[POINTS, POINTS, POINTS]), Ok(POINTS));
        let text = Shape::Points(DType::Text);
        assert_eq!(operator.signature(&[text, text]), Ok(text));
        assert_eq!(operator.category(), Category::Set);
        assert_eq!(operator.causality(), Causality::PastOnly);
    }
}

#[test]
fn not_over_points_is_refused_at_compile() {
    let events = EventBindings::new().points("X", [TimePointEvent::new(0, 1.0)]);
    let sequences = [Sequence::from(TimePointSequence::from_events(
        "X",
        vec![TimePointEvent::new(0, 1.0)],
    ))];
    let expected = vec![ShapeError::WrongShape {
        node: "¬X".to_owned(),
        operator: Operator::Not,
        found: vec![POINTS],
    }];
    assert_eq!(
        Graph::compile([output("x", !leaf("X"))], &events).unwrap_err(),
        expected
    );
    assert_eq!(
        Graph::compile([output("x", !leaf("X"))], &over(&sequences)).unwrap_err(),
        expected
    );
    assert_eq!(
        (!leaf("X").greater(5.0)).evaluate(&events),
        Err(EvaluationError::Shape(vec![ShapeError::WrongShape {
            node: "¬X > 5.0".to_owned(),
            operator: Operator::Not,
            found: vec![POINTS],
        }]))
    );
}

#[test]
fn and_and_or_over_point_sequences_of_three_arguments() {
    let bound = [
        ("X", pairs([(1, 5_i64), (2, 5), (3, 5)])),
        ("Y", pairs([(3, 5_i64), (2, 5)])),
        ("Z", pairs([(2, 5_i64), (4, 5)])),
    ];
    let three =
        |operator: Operator| Expression::apply(operator, vec![leaf("X"), leaf("Y"), leaf("Z")]);
    assert_eq!(
        points_at_both_layers(&three(Operator::And), &bound),
        Ok(pairs([(2, 5)]))
    );
    assert_eq!(
        points_at_both_layers(&three(Operator::Or), &bound),
        Ok(pairs([(1, 5), (2, 5), (3, 5), (4, 5)]))
    );
}

#[test]
fn and_and_or_over_empty_point_sequences() {
    let bound = [("X", pairs([(1, 2.0)])), ("E", Vec::new())];
    assert_eq!(
        points_at_both_layers(&leaf("X").and(leaf("E")), &bound),
        Ok(Vec::new())
    );
    assert_eq!(
        points_at_both_layers(&leaf("X").or(leaf("E")), &bound),
        Ok(pairs([(1, 2.0)]))
    );
    assert_eq!(
        points_at_both_layers(&leaf("E").or(leaf("E")), &bound),
        Ok(Vec::new())
    );
}

#[test]
fn and_and_or_when_every_instant_or_none_is_shared() {
    let bound = [
        ("X", pairs([(1, 2_i64), (3, 1)])),
        ("Y", pairs([(3, 1_i64), (1, 2)])),
        ("Z", pairs([(2, 7_i64), (4, 8)])),
    ];
    for operator in [Operator::And, Operator::Or] {
        assert_eq!(
            points_at_both_layers(
                &Expression::apply(operator, vec![leaf("X"), leaf("Y")]),
                &bound
            ),
            Ok(pairs([(1, 2), (3, 1)]))
        );
    }
    assert_eq!(
        points_at_both_layers(&leaf("X").and(leaf("Z")), &bound),
        Ok(Vec::new())
    );
    assert_eq!(
        points_at_both_layers(&leaf("X").or(leaf("Z")), &bound),
        Ok(pairs([(1, 2), (2, 7), (3, 1), (4, 8)]))
    );
}

#[test]
fn a_nan_sample_is_the_same_as_itself_in_and_and_or() {
    let bound = [("X", pairs([(1, f64::NAN), (2, 1.0)]))];
    let found = points_at_both_layers(&leaf("X").and(leaf("X")), &bound).unwrap();
    assert_eq!(found.len(), 2);
    assert!(found[0].value().is_nan());
    assert_eq!(found[1], TimePointEvent::new(2, 1.0));
}

#[test]
fn and_and_or_keep_points_at_the_ends_of_the_range() {
    let bound = [
        ("X", pairs([(i64::MIN, i64::MIN), (i64::MAX, i64::MAX)])),
        ("Y", pairs([(i64::MAX, i64::MAX), (0, 0)])),
    ];
    assert_eq!(
        points_at_both_layers(&leaf("X").and(leaf("Y")), &bound),
        Ok(pairs([(i64::MAX, i64::MAX)]))
    );
    assert_eq!(
        points_at_both_layers(&leaf("X").or(leaf("Y")), &bound),
        Ok(pairs([(i64::MIN, i64::MIN), (0, 0), (i64::MAX, i64::MAX)]))
    );
}

#[test]
fn two_values_at_an_instant_are_refused_at_the_first_such_instant() {
    let bound = [
        ("X", pairs([(1, 3.0), (2, 4.0)])),
        ("Y", pairs([(1, 3.0), (2, 9.0)])),
    ];
    // Two sequences differing at a shared instant, the second one.
    let found = points_at_both_layers(&leaf("X").and(leaf("Y")), &bound);
    assert!(several_values(&found, &Operator::And, 2), "{found:?}");
    assert_eq!(
        found.unwrap_err().to_string(),
        "`∧` found two or more values at 2: points holding a set of values are not implemented yet"
    );
    let found = points_at_both_layers(&leaf("X").or(leaf("Y")), &bound);
    assert!(several_values(&found, &Operator::Or, 2), "{found:?}");
    assert_eq!(
        found.unwrap_err().to_string(),
        "`∨` found two or more values at 2: points holding a set of values are not implemented yet"
    );
    // A sequence and itself moved onto its next point.
    let found = points_at_both_layers(&leaf("X").shift(1).and(leaf("X")), &bound);
    assert!(several_values(&found, &Operator::And, 2), "{found:?}");
    // Two values at one instant, both through the range's lower bound.
    let repeated = [("X", pairs([(4, 3.0), (4, 7.0)]))];
    let found = points_at_both_layers(&leaf("X").within(5.0, 10.0), &repeated);
    assert!(several_values(&found, &Operator::And, 4), "{found:?}");
}

#[test]
fn the_first_conflicting_instant_is_reported_not_the_first_point() {
    let bound = [
        ("X", pairs([(1, 1_i64), (3, 2), (5, 3), (7, 4)])),
        ("Y", pairs([(1, 1_i64), (3, 2), (5, 9), (7, 8)])),
    ];
    for operator in [Operator::And, Operator::Or] {
        let found = points_at_both_layers(
            &Expression::apply(operator.clone(), vec![leaf("X"), leaf("Y")]),
            &bound,
        );
        assert!(several_values(&found, &operator, 5), "{found:?}");
    }
    // Three arguments: an instant only the first has, one where all agree,
    // then the conflict.
    let bound = [
        ("X", pairs([(0, 0_i64), (2, 1), (4, 1)])),
        ("Y", pairs([(2, 1_i64), (4, 2)])),
        ("Z", pairs([(4, 1_i64)])),
    ];
    let found = points_at_both_layers(
        &Expression::apply(Operator::Or, vec![leaf("X"), leaf("Y"), leaf("Z")]),
        &bound,
    );
    assert!(several_values(&found, &Operator::Or, 4), "{found:?}");
}

#[test]
fn two_values_at_an_instant_are_refused_through_derive() {
    let mut system = StreamSystem::batch();
    system
        .insert_stream(TimePointSequence::from_events(
            "X",
            pairs([(1, 3.0), (6, 4.0)]),
        ))
        .unwrap();
    system
        .insert_stream(TimePointSequence::from_events(
            "Y",
            pairs([(1, 3.0), (6, 9.0)]),
        ))
        .unwrap();
    let before = system.clone();
    let found = system.derive([("both".to_owned(), leaf("X").and(leaf("Y")))]);
    assert!(
        matches!(
            &found,
            Err(DeriveError::Evaluation(EvaluationError::SeveralValues {
                operator: Operator::And,
                timestamp: 6,
            }))
        ),
        "{found:?}"
    );
    assert_eq!(system, before);
}

#[test]
fn a_builder_refuses_two_values_both_satisfying_it_where_its_primitive_keeps_both() {
    let bound = [("X", pairs([(0, 1.0), (4, 6.0), (4, 8.0)]))];
    let found = points_at_both_layers(&leaf("X").within(5.0, 10.0), &bound);
    assert!(several_values(&found, &Operator::Or, 4), "{found:?}");
    assert_eq!(
        points_at_both_layers(&leaf("X").greater(5.0), &bound),
        Ok(pairs([(4, 6.0), (4, 8.0)]))
    );
}

#[test]
fn the_layers_refuse_points_beside_intervals_or_of_another_dtype() {
    let events = bindings().points("n", [TimePointEvent::new(0, 1_i64)]);
    let points = events.get("p").unwrap();
    let integers = events.get("n").unwrap();
    let a = events.get("a").unwrap();
    for arguments in [[points, a], [points, integers]] {
        assert!(matches!(
            events.apply(&Operator::Or, &arguments),
            Err(EvaluationError::NotImplemented { .. })
        ));
    }
    let mut sequences = sequences();
    sequences.push(Sequence::from(TimePointSequence::from_events(
        "n",
        vec![TimePointEvent::new(0, 1_i64)],
    )));
    let bindings = over(&sequences);
    let points = bindings.get("p").unwrap();
    let integers = bindings.get("n").unwrap();
    let a = bindings.get("a").unwrap();
    for arguments in [[points, a], [points, integers]] {
        assert!(matches!(
            bindings.apply(&Operator::And, &arguments),
            Err(EvaluationError::NotImplemented { .. })
        ));
    }
}

#[test]
fn within_keeps_exactly_the_points_from_its_low_bound_to_before_its_high_bound() {
    let bound = [(
        "X",
        pairs([
            (0, 4.5),
            (1, 5.0),
            (2, 7.0),
            (3, 10.0),
            (4, f64::NAN),
            (5, 9.999),
            (6, 12.0),
        ]),
    )];
    assert_eq!(
        points_at_both_layers(&leaf("X").within(5.0, 10.0), &bound),
        Ok(pairs([(1, 5.0), (2, 7.0), (5, 9.999)]))
    );
}

#[test]
fn the_comparisons_built_handle_the_ends_of_the_integer_range() {
    let bound = [("X", pairs([(0, i64::MIN), (1, 0), (2, i64::MAX)]))];
    let at = |expression: Expression| -> Vec<i64> {
        points_at_both_layers(&expression, &bound)
            .unwrap()
            .iter()
            .map(TimePointEvent::timestamp)
            .collect()
    };
    assert_eq!(at(leaf("X").within(i64::MIN, i64::MAX)), [0, 1]);
    assert_eq!(at(leaf("X").less_or_equal(i64::MAX)), [0, 1, 2]);
    assert_eq!(at(leaf("X").greater_or_equal(i64::MIN)), [0, 1, 2]);
    assert_eq!(at(leaf("X").not_equals(i64::MIN)), [1, 2]);
    assert_eq!(at(leaf("X").is_in([i64::MAX, i64::MIN]).unwrap()), [0, 2]);
}

/// A comparison built from the primitives, and the direct filter it stands for.
type Built = (Expression, Box<dyn Fn(f64) -> bool>);

/// A random comparison built over `X`, with constants from `draw`.
fn random_built(random: &mut common::Random, draw: impl Fn(&mut common::Random) -> f64) -> Built {
    let x = leaf("X");
    let first = draw(random);
    let second = draw(random);
    match random.below(5) {
        0 => (x.less_or_equal(first), Box::new(move |v| v <= first)),
        1 => (x.greater_or_equal(first), Box::new(move |v| v >= first)),
        // A NaN is below and above nothing, so it is not `≠` either: not `v != first`.
        2 => (
            x.not_equals(first),
            Box::new(move |v| {
                matches!(
                    v.partial_cmp(&first),
                    Some(core::cmp::Ordering::Less | core::cmp::Ordering::Greater)
                )
            }),
        ),
        3 => (
            x.within(first, second),
            Box::new(move |v| first <= v && v < second),
        ),
        _ => {
            let values: Vec<f64> = (0..1 + random.below(3)).map(|_| draw(random)).collect();
            let expression = x.is_in(values.clone()).expect("at least one value");
            (expression, Box::new(move |v| values.contains(&v)))
        }
    }
}

#[test]
fn random_comparisons_built_agree_with_a_direct_filter_at_both_layers() {
    for_each_seed(property_cases(), |random, _| {
        let draw = |random: &mut common::Random| match random.below(8) {
            0 => f64::NAN,
            1 => -0.0,
            drawn => drawn as f64 / 2.0 - 2.0,
        };
        // An instant drawn again repeats its value: one value per instant.
        let mut by_instant: BTreeMap<i64, f64> = BTreeMap::new();
        let points: Vec<TimePointEvent<f64>> = (0..random.below(12))
            .map(|_| {
                let instant = random.between(-4, 8);
                let value = *by_instant.entry(instant).or_insert_with(|| draw(random));
                TimePointEvent::new(instant, value)
            })
            .collect();
        let (expression, keeps) = random_built(random, draw);
        let mut expected = points.clone();
        expected.sort_by_key(TimePointEvent::timestamp);
        expected.retain(|point| keeps(*point.value()));
        // A set operator gives one point per instant; `is_in` of one value
        // is the value operator `=` alone, which keeps every point.
        if !matches!(
            expression,
            Expression::Apply {
                operator: Operator::Equals { .. },
                ..
            }
        ) {
            expected.dedup_by_key(|point| point.timestamp());
        }
        let found = points_at_both_layers(&expression, &[("X", points)])
            .unwrap_or_else(|error| panic!("{expression}: {error}"));
        let bits = |points: &[TimePointEvent<f64>]| -> Vec<(i64, u64)> {
            points
                .iter()
                .map(|point| (point.timestamp(), point.value().to_bits()))
                .collect()
        };
        assert_eq!(bits(&found), bits(&expected), "{expression}");
    });
}

#[test]
fn each_comparison_built_is_written_as_its_expansion() {
    let x = || leaf("X");
    let cases = [
        (x().less_or_equal(5.0), "X < 5.0 ∨ X = 5.0"),
        (x().greater_or_equal(5_i64), "X > 5 ∨ X = 5"),
        (x().not_equals("off"), "X < \"off\" ∨ X > \"off\""),
        (x().within(5.0, 10.0), "(X > 5.0 ∨ X = 5.0) ∧ X < 10.0"),
        (x().is_in([1_i64, 2, 3]).unwrap(), "X = 1 ∨ X = 2 ∨ X = 3"),
        (x().is_in([1_i64]).unwrap(), "X = 1"),
        (
            x().shift(2).within(0.0, 1.0),
            "(shift(X, 2) > 0.0 ∨ shift(X, 2) = 0.0) ∧ shift(X, 2) < 1.0",
        ),
    ];
    for (expression, written) in cases {
        assert_eq!(expression.to_string(), written);
        let read = tokens(written).and_then(|tokens| parse(&tokens));
        assert_eq!(read, Ok(expression), "{written}");
    }
}

#[test]
fn is_in_of_no_value_is_no_expression() {
    assert_eq!(leaf("X").is_in(Vec::<f64>::new()), None);
    assert_eq!(leaf("X").is_in(core::iter::empty::<i64>()), None);
}

#[test]
fn a_comparison_built_reads_its_leaf_once_in_a_graph() {
    let layer = Counting::new(EventBindings::new().points(
        "X",
        [TimePointEvent::new(0, 5.0), TimePointEvent::new(1, 11.0)],
    ));
    let graph = Graph::compile([output("range", leaf("X").within(5.0, 10.0))], &layer).unwrap();
    let outputs = graph.evaluate(&layer).unwrap();
    assert_eq!(
        outputs[0].1.as_points(),
        Some(&[TimePointEvent::new(0, Value::from(5.0))][..])
    );
    assert_eq!(*layer.reads.borrow(), BTreeMap::from([("X".to_owned(), 1)]));
}

// `state_active_between`: points to an interval sequence.

/// Point lists bound under their names at both layers.
#[derive(Default)]
struct BothLayers {
    events: EventBindings,
    sequences: Vec<Sequence>,
}

impl BothLayers {
    fn points<T>(mut self, name: &str, points: Vec<TimePointEvent<T>>) -> Self
    where
        T: chronoloom::PointValue + Into<Value>,
        Sequence: From<TimePointSequence<T>>,
    {
        self.events = self.events.points(name, points.clone());
        self.sequences
            .push(Sequence::from(TimePointSequence::from_events(name, points)));
        self
    }

    /// `expression` evaluated at both layers, as the bounds of its
    /// intervals, checked to be the same at both and the sequence to be
    /// closed, observed over everything, with no unit.
    fn intervals(&self, expression: &Expression) -> Vec<(i64, i64)> {
        let events = expression
            .evaluate(&self.events)
            .expect("the leaves are bound to points");
        let events: Vec<(i64, i64)> = intervals(&events)
            .iter()
            .map(TimeIntervalEvent::bounds)
            .collect();
        let sequence = expression
            .evaluate(&over(&self.sequences))
            .expect("the leaves are point sequences");
        let timeline = sequence
            .as_time_interval()
            .expect("the result is an interval sequence");
        assert_eq!(timeline.label(), expression.to_string());
        assert_eq!(timeline.unit(), None);
        assert!(!timeline.is_open());
        assert_eq!(
            timeline.observation_time(),
            Some(ObservationTime::everything())
        );
        let sequences: Vec<(i64, i64)> = timeline.iter().map(TimeIntervalEvent::bounds).collect();
        assert_eq!(events, sequences, "{expression}");
        events
    }
}

fn texts(pairs: impl IntoIterator<Item = (i64, &'static str)>) -> Vec<TimePointEvent<String>> {
    pairs
        .into_iter()
        .map(|(timestamp, text)| TimePointEvent::new(timestamp, text.to_owned()))
        .collect()
}

fn motion_between() -> Expression {
    Expression::state_active_between(leaf("motion").equals("start"), leaf("motion").equals("end"))
}

#[test]
fn state_active_between_takes_points_of_any_dtypes_and_gives_intervals() {
    let operator = Operator::StateActiveBetween;
    let text = Shape::Points(DType::Text);
    assert_eq!(operator.signature(&[POINTS, POINTS]), Ok(Shape::Intervals));
    assert_eq!(operator.signature(&[text, POINTS]), Ok(Shape::Intervals));
    assert_eq!(
        operator.signature(&[Shape::Points(DType::Bool), Shape::Points(DType::Integer)]),
        Ok(Shape::Intervals)
    );
    for shapes in [
        vec![Shape::Intervals, POINTS],
        vec![POINTS, Shape::Intervals],
        vec![Shape::Intervals, Shape::Intervals],
    ] {
        let error = operator.signature(&shapes).unwrap_err();
        assert!(
            matches!(&error, ShapeError::WrongShape { operator: named, found, node }
                if *named == operator && *found == shapes && node == "state_active_between(_, _)"),
            "{shapes:?}: {error:?}"
        );
    }
    for shapes in [vec![], vec![POINTS], vec![POINTS, POINTS, POINTS]] {
        let error = operator.signature(&shapes).unwrap_err();
        assert!(
            matches!(&error, ShapeError::Arity { minimum: 2, maximum: Some(2), found, .. }
                if *found == shapes.len()),
            "{shapes:?}: {error:?}"
        );
    }
}

#[test]
fn state_active_between_is_a_shape_operator_reading_an_unbounded_future() {
    let operator = Operator::StateActiveBetween;
    assert_eq!(operator.category(), Category::Shape);
    assert_eq!(operator.causality(), Causality::UnboundedFuture);
    assert_eq!(operator.expand(&[leaf("a"), leaf("b")]), None);
    assert_eq!(
        Expression::state_active_between(leaf("a"), leaf("b").shift(-3))
            .transform(1, 2)
            .causality(),
        Causality::UnboundedFuture
    );
    assert_eq!(
        Expression::state_active_between(leaf("a"), leaf("b")),
        Expression::apply(operator, vec![leaf("a"), leaf("b")])
    );
}

#[test]
fn state_active_between_is_written_as_a_call_and_reads_back() {
    let cases = [
        (
            motion_between(),
            "state_active_between(motion = \"start\", motion = \"end\")",
        ),
        (
            Expression::state_active_between(leaf("a").or(leaf("b")), leaf("c").shift(-2)),
            "state_active_between(a ∨ b, shift(c, -2))",
        ),
        (
            !Expression::state_active_between(leaf("X"), leaf("X")).and(leaf("i")),
            "¬(state_active_between(X, X) ∧ i)",
        ),
        (
            Expression::state_active_between(leaf("door open"), leaf("X")),
            "state_active_between(\"door open\", X)",
        ),
    ];
    for (expression, written) in cases {
        assert_eq!(expression.to_string(), written);
        let read = tokens(written).and_then(|tokens| parse(&tokens));
        assert_eq!(read, Ok(expression), "{written}");
    }
}

#[test]
fn state_active_between_reads_one_sequence_twice_at_both_layers() {
    // The motion example: starts at 1, 3 and 9, ends at 5 and 7.
    let motion = texts([
        (1, "start"),
        (3, "start"),
        (5, "end"),
        (7, "end"),
        (9, "start"),
    ]);
    let layers = BothLayers::default().points("motion", motion);
    assert_eq!(layers.intervals(&motion_between()), [(1, 5)]);
}

#[test]
fn state_active_between_of_a_sequence_and_itself_is_each_of_its_instants() {
    let layers = BothLayers::default().points("X", pairs([(2, 1.0), (5, 2.0), (6, 3.0), (6, 4.0)]));
    assert_eq!(
        layers.intervals(&Expression::state_active_between(leaf("X"), leaf("X"))),
        [(2, 3), (5, 7)]
    );
}

/// The instants of the starts, of the ends, and the bounds of the spans
/// expected between them.
type BetweenCase = (Vec<i64>, Vec<i64>, Vec<(i64, i64)>);

#[test]
fn state_active_between_at_both_layers_in_its_edge_cases() {
    let between = || Expression::state_active_between(leaf("start"), leaf("end"));
    let cases: [BetweenCase; 10] = [
        // A start and an end at one instant.
        (vec![4], vec![4], vec![(4, 5)]),
        // Back-to-back episodes merge: open from 1, the end at 4 closes and
        // the start at 4 reopens.
        (vec![1, 4], vec![4, 8], vec![(1, 8)]),
        (vec![1, 4, 8], vec![4, 8, 10], vec![(1, 10)]),
        // Repeated starts and ends.
        (vec![1, 1, 2, 3], vec![6, 6, 8], vec![(1, 6)]),
        // No start, no end, or a start never closed.
        (vec![], vec![1, 2], vec![]),
        (vec![1, 2], vec![], vec![]),
        (vec![5], vec![2], vec![]),
        // A start at `i64::MAX` opens nothing.
        (vec![i64::MAX], vec![i64::MAX], vec![]),
        // An end at `i64::MIN` closes nothing, unless a start shares it.
        (vec![0], vec![i64::MIN, 3], vec![(0, 3)]),
        (
            vec![i64::MIN],
            vec![i64::MIN, i64::MAX],
            vec![(i64::MIN, i64::MIN + 1)],
        ),
    ];
    for (starts, ends, expected) in cases {
        let layers = BothLayers::default()
            .points(
                "start",
                starts
                    .iter()
                    .map(|&at| TimePointEvent::new(at, true))
                    .collect(),
            )
            .points(
                "end",
                ends.iter()
                    .map(|&at| TimePointEvent::new(at, 0_i64))
                    .collect(),
            );
        assert_eq!(
            layers.intervals(&between()),
            expected,
            "{starts:?} {ends:?}"
        );
    }
}

#[test]
fn state_active_between_takes_two_dtypes_and_feeds_the_set_operators() {
    let layers = BothLayers::default()
        .points("door", texts([(0, "opened"), (10, "opened")]))
        .points(
            "temperature",
            pairs([(4, 21.5), (12, f64::NAN), (30, 19.0)]),
        );
    let open = Expression::state_active_between(leaf("door"), leaf("temperature"));
    assert_eq!(layers.intervals(&open), [(0, 4), (10, 12)]);
    assert_eq!(
        layers.intervals(&!open.clone()),
        [(i64::MIN, 0), (4, 10), (12, i64::MAX)]
    );
}

#[test]
fn state_active_between_reads_its_leaf_once_in_a_graph() {
    let layer =
        Counting::new(EventBindings::new().points("motion", texts([(1, "start"), (5, "end")])));
    let graph = Graph::compile([output("moving", motion_between())], &layer).unwrap();
    let outputs = graph.evaluate(&layer).unwrap();
    assert_eq!(intervals(&outputs[0].1), [span(1, 5)]);
    assert_eq!(
        *layer.reads.borrow(),
        BTreeMap::from([("motion".to_owned(), 1)])
    );
}

#[test]
fn random_state_active_between_agrees_with_its_definition_at_both_layers() {
    for_each_seed(property_cases(), |random, _| {
        let draw = |random: &mut common::Random| -> Vec<TimePointEvent<i64>> {
            let drawn = random.below(8);
            (0..drawn)
                .map(|_| TimePointEvent::new(random.between(0, 16), random.between(0, 2)))
                .collect()
        };
        let points = draw(random);
        let other = draw(random);
        let layers = BothLayers::default()
            .points("X", points.clone())
            .points("Y", other.clone());
        // Two sequences, one sequence twice, and one sequence split by value.
        let cases = [
            (
                Expression::state_active_between(leaf("X"), leaf("Y")),
                points.clone(),
                other.clone(),
            ),
            (
                Expression::state_active_between(leaf("X"), leaf("X")),
                points.clone(),
                points.clone(),
            ),
            (
                Expression::state_active_between(leaf("X").equals(1_i64), leaf("X").equals(0_i64)),
                points
                    .iter()
                    .filter(|point| *point.value() == 1)
                    .cloned()
                    .collect(),
                points
                    .iter()
                    .filter(|point| *point.value() == 0)
                    .cloned()
                    .collect(),
            ),
        ];
        for (expression, starts, ends) in cases {
            let result = layers.intervals(&expression);
            assert_eq!(
                state_active_between_oracle::covered(result.iter().copied()),
                state_active_between_oracle::active_instants(&starts, &ends, 0..16),
                "{expression} over {points:?} and {other:?}"
            );
            // Normalized: no two spans overlapping or touching.
            assert!(result.windows(2).all(|pair| pair[0].1 < pair[1].0));
        }
    });
}
