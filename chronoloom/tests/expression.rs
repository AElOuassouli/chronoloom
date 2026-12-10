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
    DType, Sequence, TimeIntervalEvent, TimeIntervalSequence, TimePointEvent, TimePointSequence,
    Value, ValueTypeError,
};

use common::{for_each_seed, property_cases, span, spans};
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
fn logic_operators_and_transform_refuse_points() {
    let wrong = [
        (Operator::Not, vec![POINTS]),
        (Operator::And, vec![Shape::Intervals, POINTS]),
        (Operator::Or, vec![POINTS, POINTS]),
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
            Category::Logic,
            Category::Logic,
            Category::Logic,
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
