//! The written notation of an expression, from the outside: a printer that
//! puts parentheses around every node, a parser of the notation, and random
//! trees to print.
//!
//! The printer is the oracle the notation is checked against: two trees are
//! the same exactly when they print the same with every parenthesis written.

#![allow(dead_code, reason = "each test file uses some of these")]

use chronoloom::expression::{Expression, Operator};
use chronoloom::Value;

use super::common::Random;

/// `expression` written with parentheses around every `¬`, `∧`, `∨` and
/// value operator node.
///
/// # Panics
///
/// Panics on an operator this printer does not know yet.
pub fn fully_parenthesised(expression: &Expression) -> String {
    match expression {
        Expression::Leaf(name) => written_name(name),
        Expression::Apply {
            operator,
            arguments,
        } => {
            let written: Vec<String> = arguments.iter().map(fully_parenthesised).collect();
            match operator {
                Operator::Not => format!("(¬{})", written.join(", ")),
                Operator::And => format!("({})", written.join(" ∧ ")),
                Operator::Or => format!("({})", written.join(" ∨ ")),
                Operator::Equals { constant } => {
                    format!("({} = {})", written.join(", "), written_constant(constant))
                }
                Operator::Less { constant } => {
                    format!("({} < {})", written.join(", "), written_constant(constant))
                }
                Operator::Greater { constant } => {
                    format!("({} > {})", written.join(", "), written_constant(constant))
                }
                Operator::Shift { alpha } => format!("shift({}, {alpha})", written.join(", ")),
                Operator::Transform { alpha, beta } => {
                    format!("transform({}, {alpha}, {beta})", written.join(", "))
                }
                Operator::StateActiveBetween => {
                    format!("state_active_between({})", written.join(", "))
                }
                other => panic!("no notation for {other:?}"),
            }
        }
        other => panic!("no notation for {other:?}"),
    }
}

/// A name as the notation writes it: bare when it is a plain identifier,
/// otherwise quoted with `"` and `\` escaped.
pub fn written_name(name: &str) -> String {
    let plain = !name.is_empty()
        && !name.starts_with(|character: char| character.is_ascii_digit())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    if plain {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// A constant as the notation writes it: a float always with a decimal
/// point or an exponent, a text quoted like a name that needs quotes.
pub fn written_constant(constant: &Value) -> String {
    match constant {
        Value::Bool(value) => value.to_string(),
        Value::Integer(value) => value.to_string(),
        Value::Float(value) => format!("{value:?}"),
        Value::Text(text) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
    }
}

/// A token of the notation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A bare name, or the name of a function (`shift`, `transform`,
    /// `state_active_between`).
    Identifier(String),
    /// A quoted name, unescaped.
    Quoted(String),
    /// A decimal integer, possibly negative.
    Integer(i64),
    /// A float: a number with a decimal point or an exponent, or `-inf`
    /// (`NaN` and `inf` are identifiers).
    Float(u64),
    /// `=`.
    Equals,
    /// `<`.
    Less,
    /// `>`.
    Greater,
    /// `¬`.
    Not,
    /// `∧`.
    And,
    /// `∨`.
    Or,
    /// `(`.
    Open,
    /// `)`.
    Close,
    /// `,`.
    Comma,
}

/// The tokens of `text`, or why it has none.
pub fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let characters: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        match character {
            ' ' => index += 1,
            '¬' | '∧' | '∨' | '(' | ')' | ',' | '=' | '<' | '>' => {
                tokens.push(match character {
                    '¬' => Token::Not,
                    '∧' => Token::And,
                    '∨' => Token::Or,
                    '=' => Token::Equals,
                    '<' => Token::Less,
                    '>' => Token::Greater,
                    '(' => Token::Open,
                    ')' => Token::Close,
                    _ => Token::Comma,
                });
                index += 1;
            }
            '"' => {
                let mut name = String::new();
                index += 1;
                loop {
                    match characters.get(index) {
                        None => return Err("unterminated quoted name".to_owned()),
                        Some('"') => break,
                        Some('\\') => {
                            let escaped = characters
                                .get(index + 1)
                                .ok_or_else(|| "unterminated escape".to_owned())?;
                            name.push(*escaped);
                            index += 2;
                        }
                        Some(other) => {
                            name.push(*other);
                            index += 1;
                        }
                    }
                }
                index += 1;
                tokens.push(Token::Quoted(name));
            }
            '-' | '0'..='9' => {
                let start = index;
                index += 1;
                if character == '-' && characters[index..].starts_with(&['i', 'n', 'f']) {
                    index += 3;
                    tokens.push(Token::Float(f64::NEG_INFINITY.to_bits()));
                    continue;
                }
                let digits = |characters: &[char], index: &mut usize| {
                    while characters.get(*index).is_some_and(char::is_ascii_digit) {
                        *index += 1;
                    }
                };
                digits(&characters, &mut index);
                let mut float = false;
                if characters.get(index) == Some(&'.') {
                    float = true;
                    index += 1;
                    digits(&characters, &mut index);
                }
                if matches!(characters.get(index), Some('e' | 'E')) {
                    float = true;
                    index += 1;
                    if matches!(characters.get(index), Some('-' | '+')) {
                        index += 1;
                    }
                    digits(&characters, &mut index);
                }
                let written: String = characters[start..index].iter().collect();
                if float {
                    let value: f64 = written
                        .parse()
                        .map_err(|_| format!("not a float: {written}"))?;
                    tokens.push(Token::Float(value.to_bits()));
                } else {
                    let value = written
                        .parse()
                        .map_err(|_| format!("not an integer: {written}"))?;
                    tokens.push(Token::Integer(value));
                }
            }
            _ if character.is_ascii_alphabetic() || character == '_' => {
                let start = index;
                while characters
                    .get(index)
                    .is_some_and(|next| next.is_ascii_alphanumeric() || *next == '_')
                {
                    index += 1;
                }
                tokens.push(Token::Identifier(characters[start..index].iter().collect()));
            }
            other => return Err(format!("unexpected character {other:?}")),
        }
    }
    Ok(tokens)
}

/// The expression `tokens` write, `∧` and `∨` read as one node per run of
/// the same operator, or why they write none.
pub fn parse(tokens: &[Token]) -> Result<Expression, String> {
    let mut parser = Parser {
        tokens,
        position: 0,
    };
    let expression = parser.or()?;
    if parser.position == tokens.len() {
        Ok(expression)
    } else {
        Err(format!("tokens left from {}", parser.position))
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    position: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;
        token
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        match self.next() {
            Some(token) if token == *expected => Ok(()),
            found => Err(format!("expected {expected:?}, found {found:?}")),
        }
    }

    fn integer(&mut self) -> Result<i64, String> {
        match self.next() {
            Some(Token::Integer(value)) => Ok(value),
            found => Err(format!("expected an integer, found {found:?}")),
        }
    }

    fn or(&mut self) -> Result<Expression, String> {
        self.run(Token::Or, Operator::Or, Self::and)
    }

    fn and(&mut self) -> Result<Expression, String> {
        self.run(Token::And, Operator::And, Self::not)
    }

    fn run(
        &mut self,
        separator: Token,
        operator: Operator,
        operand: fn(&mut Self) -> Result<Expression, String>,
    ) -> Result<Expression, String> {
        let mut arguments = vec![operand(self)?];
        while self.peek() == Some(&separator) {
            self.position += 1;
            arguments.push(operand(self)?);
        }
        if arguments.len() == 1 {
            Ok(arguments.remove(0))
        } else {
            Ok(Expression::apply(operator, arguments))
        }
    }

    fn not(&mut self) -> Result<Expression, String> {
        if self.peek() == Some(&Token::Not) {
            self.position += 1;
            Ok(!self.not()?)
        } else {
            self.comparison()
        }
    }

    /// An atom, compared with a constant at most once: the comparisons do
    /// not chain, so `X > 1.0 > 2.0` leaves tokens unread.
    fn comparison(&mut self) -> Result<Expression, String> {
        let argument = self.atom()?;
        let build: fn(Expression, Value) -> Expression = match self.peek() {
            Some(Token::Equals) => Expression::equals,
            Some(Token::Less) => Expression::less,
            Some(Token::Greater) => Expression::greater,
            _ => return Ok(argument),
        };
        self.position += 1;
        let constant = self.constant()?;
        Ok(build(argument, constant))
    }

    fn constant(&mut self) -> Result<Value, String> {
        match self.next() {
            Some(Token::Integer(value)) => Ok(Value::from(value)),
            Some(Token::Float(bits)) => Ok(Value::from(f64::from_bits(bits))),
            Some(Token::Quoted(text)) => Ok(Value::from(text)),
            Some(Token::Identifier(name)) => match name.as_str() {
                "true" => Ok(Value::from(true)),
                "false" => Ok(Value::from(false)),
                "NaN" => Ok(Value::from(f64::NAN)),
                "inf" => Ok(Value::from(f64::INFINITY)),
                other => Err(format!("not a constant: {other}")),
            },
            found => Err(format!("expected a constant, found {found:?}")),
        }
    }

    fn atom(&mut self) -> Result<Expression, String> {
        match self.next() {
            Some(Token::Open) => {
                let inner = self.or()?;
                self.expect(&Token::Close)?;
                Ok(inner)
            }
            Some(Token::Quoted(name)) => Ok(Expression::leaf(name)),
            Some(Token::Identifier(name)) if self.peek() == Some(&Token::Open) => {
                self.position += 1;
                let argument = self.or()?;
                self.expect(&Token::Comma)?;
                let expression = match name.as_str() {
                    "shift" => argument.shift(self.integer()?),
                    "transform" => {
                        let alpha = self.integer()?;
                        self.expect(&Token::Comma)?;
                        let beta = self.integer()?;
                        argument.transform(alpha, beta)
                    }
                    "state_active_between" => {
                        Expression::state_active_between(argument, self.or()?)
                    }
                    other => return Err(format!("unknown function {other}")),
                };
                self.expect(&Token::Close)?;
                Ok(expression)
            }
            Some(Token::Identifier(name)) => Ok(Expression::leaf(name)),
            found => Err(format!("expected an expression, found {found:?}")),
        }
    }
}

/// Names for random leaves: plain identifiers, the names of the functions,
/// and names that need quotes.
pub const NAMES: [&str; 10] = [
    "a",
    "b",
    "_x1",
    "shift",
    "state_active_between",
    "door open",
    "say \"hi\"",
    "back\\slash",
    "9lives",
    "¬(",
];

/// Constants for random value operators: each dtype, negative and special
/// floats, and texts that need escapes.
pub fn constants() -> [Value; 14] {
    [
        Value::from(true),
        Value::from(false),
        Value::from(-3_i64),
        Value::from(i64::MIN),
        Value::from(10.0),
        Value::from(-0.5),
        Value::from(-0.0),
        Value::from(1e300),
        Value::from(1e-7),
        Value::from(f64::NAN),
        Value::from(f64::NEG_INFINITY),
        Value::from(f64::INFINITY),
        Value::from("say \"hi\""),
        Value::from("back\\slash ∧ ¬("),
    ]
}

/// A random tree of at most `depth` levels of operators, built node by node
/// with [`Expression::apply`], so an `∧` may hold an `∧` and a value operator
/// another value operator.
pub fn tree(random: &mut Random, depth: u64) -> Expression {
    if depth == 0 || random.chance(1, 4) {
        return Expression::leaf(NAMES[random.below(NAMES.len() as u64) as usize]);
    }
    match random.below(8) {
        7 => {
            let start = tree(random, depth - 1);
            Expression::state_active_between(start, tree(random, depth - 1))
        }
        5 | 6 => {
            let constants = constants();
            let constant = constants[random.below(constants.len() as u64) as usize].clone();
            let argument = tree(random, depth - 1);
            match random.below(3) {
                0 => argument.equals(constant),
                1 => argument.less(constant),
                _ => argument.greater(constant),
            }
        }
        0 => !tree(random, depth - 1),
        1 | 2 => {
            let count = 2 + random.below(2);
            let operator = if random.chance(1, 2) {
                Operator::And
            } else {
                Operator::Or
            };
            let arguments = (0..count).map(|_| tree(random, depth - 1)).collect();
            Expression::apply(operator, arguments)
        }
        3 => {
            let alpha = random.between(-5, 6);
            tree(random, depth - 1).shift(alpha)
        }
        _ => {
            let alpha = random.between(-5, 6);
            let beta = random.between(-5, 6);
            tree(random, depth - 1).transform(alpha, beta)
        }
    }
}
