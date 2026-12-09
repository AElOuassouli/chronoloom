//! Expressions: the signature, category and causality of each operator, the
//! causality of trees, the written notation, and shape checking. The notation
//! is also checked over random trees against a printer that writes every
//! parenthesis and a parser of the notation.

#[path = "common/random.rs"]
mod common;
#[path = "common/notation.rs"]
mod notation;

use chronoloom::expression::{Category, Causality, Expression, Operator, Shape, ShapeError};
use chronoloom::DType;

use common::{for_each_seed, property_cases};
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
        [ShapeError::UnknownLeaf {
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
            ShapeError::UnknownLeaf {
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
