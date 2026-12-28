//! Recursive-descent AST parser for Scryfall-syntax card search queries.
//!
//! Precedence (highest to lowest):
//! 1. Grouping `(...)`, literals, predicates
//! 2. Negation `-`
//! 3. Conjunction (explicit `AND` or implicit adjacency)
//! 4. Disjunction (explicit `OR`)

use crate::error::{QuerySpan, QuerySyntaxError, QuerySyntaxErrorKind};
use crate::lexer::{Token, TokenKind, tokenize};
use crate::types::{ColorSet, ColorTarget, CompareOp, IsFlag, QueryAst, QueryPredicate, Rarity};

/// Maximum recursion depth accepted by [`parse_query`] for nested parentheses and unary `-`.
pub const MAX_PARSER_RECURSION_DEPTH: usize = 64;

/// Parses a Scryfall-syntax query string into a deterministic [`QueryAst`].
///
/// Empty or whitespace-only queries parse to [`QueryAst::MatchAll`].
/// Never panics on arbitrary UTF-8 input.
pub fn parse_query(input: &str) -> Result<QueryAst, QuerySyntaxError> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Ok(QueryAst::MatchAll);
    }

    let mut parser = Parser {
        input,
        tokens,
        pos: 0,
        depth: 0,
    };
    let expr = parser.parse_or()?;

    if let Some(tok) = parser.peek() {
        let kind = match tok.kind {
            TokenKind::RParen => QuerySyntaxErrorKind::UnexpectedCloseParen,
            _ => QuerySyntaxErrorKind::UnexpectedToken {
                token: token_label(&tok.kind),
            },
        };
        return Err(QuerySyntaxError::new(kind, tok.span, input));
    }

    Ok(expr)
}

struct Parser<'a> {
    input: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn enter_nested(&mut self, span: QuerySpan) -> Result<(), QuerySyntaxError> {
        if self.depth >= MAX_PARSER_RECURSION_DEPTH {
            return Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::UnexpectedToken {
                    token: "<max depth exceeded>".to_owned(),
                },
                span,
                self.input,
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave_nested(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn eof_span(&self) -> QuerySpan {
        let len = self.input.len();
        QuerySpan::new(len, len)
    }

    fn parse_or(&mut self) -> Result<QueryAst, QuerySyntaxError> {
        let first = self.parse_and()?;
        let mut items = vec![first];

        while let Some(tok) = self.peek() {
            if tok.kind != TokenKind::Or {
                break;
            }
            let or_tok = tok.clone();
            let _ = self.bump();
            if self.peek().is_none()
                || matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen))
            {
                return Err(QuerySyntaxError::new(
                    QuerySyntaxErrorKind::MissingOperand {
                        operator: "OR".to_owned(),
                    },
                    or_tok.span,
                    self.input,
                ));
            }
            items.push(self.parse_and()?);
        }

        if items.len() == 1 {
            Ok(items.remove(0))
        } else {
            Ok(QueryAst::Or(items))
        }
    }

    fn parse_and(&mut self) -> Result<QueryAst, QuerySyntaxError> {
        let first = self.parse_unary()?;
        let mut items = vec![first];

        while let Some(tok) = self.peek() {
            match tok.kind {
                TokenKind::Or | TokenKind::RParen => break,
                TokenKind::And => {
                    let and_tok = tok.clone();
                    let _ = self.bump();
                    if self.peek().is_none()
                        || matches!(
                            self.peek().map(|t| &t.kind),
                            Some(TokenKind::RParen | TokenKind::Or | TokenKind::And)
                        )
                    {
                        return Err(QuerySyntaxError::new(
                            QuerySyntaxErrorKind::MissingOperand {
                                operator: "AND".to_owned(),
                            },
                            and_tok.span,
                            self.input,
                        ));
                    }
                    items.push(self.parse_unary()?);
                }
                _ => {
                    items.push(self.parse_unary()?);
                }
            }
        }

        if items.len() == 1 {
            Ok(items.remove(0))
        } else {
            Ok(QueryAst::And(items))
        }
    }

    fn parse_unary(&mut self) -> Result<QueryAst, QuerySyntaxError> {
        if let Some(tok) = self.peek()
            && tok.kind == TokenKind::Minus
        {
            let minus_tok = tok.clone();
            let _ = self.bump();
            if self.peek().is_none()
                || matches!(
                    self.peek().map(|t| &t.kind),
                    Some(TokenKind::RParen | TokenKind::Or | TokenKind::And)
                )
            {
                return Err(QuerySyntaxError::new(
                    QuerySyntaxErrorKind::MissingOperand {
                        operator: "-".to_owned(),
                    },
                    minus_tok.span,
                    self.input,
                ));
            }
            self.enter_nested(minus_tok.span)?;
            let inner = self.parse_unary();
            self.leave_nested();
            return Ok(QueryAst::Not(Box::new(inner?)));
        }

        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<QueryAst, QuerySyntaxError> {
        let Some(tok) = self.bump() else {
            return Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::UnexpectedToken {
                    token: "<end of query>".to_owned(),
                },
                self.eof_span(),
                self.input,
            ));
        };

        match tok.kind {
            TokenKind::LParen => {
                if self.peek().is_none() {
                    return Err(QuerySyntaxError::new(
                        QuerySyntaxErrorKind::UnclosedOpenParen,
                        tok.span,
                        self.input,
                    ));
                }
                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::RParen)) {
                    let close_span = self.peek().map_or(tok.span, |t| t.span);
                    return Err(QuerySyntaxError::new(
                        QuerySyntaxErrorKind::UnexpectedCloseParen,
                        close_span,
                        self.input,
                    ));
                }
                self.enter_nested(tok.span)?;
                let inner = self.parse_or();
                self.leave_nested();
                let inner = inner?;
                match self.bump() {
                    Some(close) if close.kind == TokenKind::RParen => Ok(inner),
                    _ => Err(QuerySyntaxError::new(
                        QuerySyntaxErrorKind::UnclosedOpenParen,
                        tok.span,
                        self.input,
                    )),
                }
            }
            TokenKind::RParen => Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::UnexpectedCloseParen,
                tok.span,
                self.input,
            )),
            TokenKind::And => Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::MissingOperand {
                    operator: "AND".to_owned(),
                },
                tok.span,
                self.input,
            )),
            TokenKind::Or => Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::MissingOperand {
                    operator: "OR".to_owned(),
                },
                tok.span,
                self.input,
            )),
            TokenKind::Minus => Err(QuerySyntaxError::new(
                QuerySyntaxErrorKind::MissingOperand {
                    operator: "-".to_owned(),
                },
                tok.span,
                self.input,
            )),
            TokenKind::Word(value) | TokenKind::Quoted(value) => {
                Ok(QueryAst::Predicate(QueryPredicate::Text { value }))
            }
            TokenKind::Predicate {
                key,
                op,
                value,
                value_span,
            } => {
                let pred = build_predicate(&key, op, &value, tok.span, value_span, self.input)?;
                Ok(QueryAst::Predicate(pred))
            }
        }
    }
}

fn build_predicate(
    raw_key: &str,
    op: CompareOp,
    value: &str,
    full_span: QuerySpan,
    value_span: QuerySpan,
    input: &str,
) -> Result<QueryPredicate, QuerySyntaxError> {
    let key = raw_key.to_ascii_lowercase();
    if value.is_empty() {
        return Err(QuerySyntaxError::new(
            QuerySyntaxErrorKind::MissingPredicateValue { predicate: key },
            full_span,
            input,
        ));
    }

    match key.as_str() {
        "c" | "color" => {
            let target = parse_color_target(value, value_span, input)?;
            validate_color_op(&key, op, target, full_span, input)?;
            Ok(QueryPredicate::Color { op, target })
        }
        "id" | "ci" => {
            let target = parse_color_target(value, value_span, input)?;
            validate_color_op(&key, op, target, full_span, input)?;
            Ok(QueryPredicate::ColorIdentity { op, target })
        }
        "t" | "type" => {
            require_colon_or_eq(&key, op, full_span, input)?;
            Ok(QueryPredicate::Type {
                value: value.to_owned(),
            })
        }
        "o" | "oracle" => {
            require_colon_or_eq(&key, op, full_span, input)?;
            Ok(QueryPredicate::Oracle {
                value: value.to_owned(),
            })
        }
        "mv" | "cmc" => {
            let parsed = parse_int(&key, value, value_span, input)?;
            Ok(QueryPredicate::ManaValue { op, value: parsed })
        }
        "pow" => {
            let parsed = parse_int(&key, value, value_span, input)?;
            Ok(QueryPredicate::Power { op, value: parsed })
        }
        "tou" => {
            let parsed = parse_int(&key, value, value_span, input)?;
            Ok(QueryPredicate::Toughness { op, value: parsed })
        }
        "set" => {
            require_colon_or_eq(&key, op, full_span, input)?;
            Ok(QueryPredicate::Set {
                value: value.to_owned(),
            })
        }
        "r" | "rarity" => {
            let rarity = Rarity::parse_token(value).ok_or_else(|| {
                QuerySyntaxError::new(
                    QuerySyntaxErrorKind::InvalidRarityValue {
                        value: value.to_owned(),
                    },
                    value_span,
                    input,
                )
            })?;
            Ok(QueryPredicate::Rarity { op, value: rarity })
        }
        "is" => {
            require_colon_or_eq(&key, op, full_span, input)?;
            let flag = IsFlag::parse_token(value).ok_or_else(|| {
                QuerySyntaxError::new(
                    QuerySyntaxErrorKind::UnknownIsFlag {
                        value: value.to_owned(),
                    },
                    value_span,
                    input,
                )
            })?;
            Ok(QueryPredicate::Is { flag })
        }
        _ => Err(QuerySyntaxError::new(
            QuerySyntaxErrorKind::UnknownPredicate { predicate: key },
            full_span,
            input,
        )),
    }
}

fn require_colon_or_eq(
    predicate: &str,
    op: CompareOp,
    span: QuerySpan,
    input: &str,
) -> Result<(), QuerySyntaxError> {
    if matches!(op, CompareOp::Colon | CompareOp::Eq) {
        Ok(())
    } else {
        Err(QuerySyntaxError::new(
            QuerySyntaxErrorKind::InvalidOperator {
                predicate: predicate.to_owned(),
                operator: op.as_str().to_owned(),
            },
            span,
            input,
        ))
    }
}

fn validate_color_op(
    predicate: &str,
    op: CompareOp,
    target: ColorTarget,
    span: QuerySpan,
    input: &str,
) -> Result<(), QuerySyntaxError> {
    if target == ColorTarget::Multicolor
        && !matches!(op, CompareOp::Colon | CompareOp::Eq | CompareOp::Ne)
    {
        return Err(QuerySyntaxError::new(
            QuerySyntaxErrorKind::InvalidOperator {
                predicate: predicate.to_owned(),
                operator: op.as_str().to_owned(),
            },
            span,
            input,
        ));
    }
    Ok(())
}

fn parse_int(
    predicate: &str,
    value: &str,
    span: QuerySpan,
    input: &str,
) -> Result<i32, QuerySyntaxError> {
    value.parse::<i32>().map_err(|_err| {
        QuerySyntaxError::new(
            QuerySyntaxErrorKind::InvalidIntegerValue {
                predicate: predicate.to_owned(),
                value: value.to_owned(),
            },
            span,
            input,
        )
    })
}

fn parse_color_target(
    raw: &str,
    span: QuerySpan,
    input: &str,
) -> Result<ColorTarget, QuerySyntaxError> {
    let lower = raw.to_ascii_lowercase();
    let named = match lower.as_str() {
        "c" | "colorless" => return Ok(ColorTarget::Colorless),
        "m" | "multicolor" | "multicolored" => return Ok(ColorTarget::Multicolor),
        "white" => Some(ColorSet::WHITE),
        "blue" => Some(ColorSet::BLUE),
        "black" => Some(ColorSet::BLACK),
        "red" => Some(ColorSet::RED),
        "green" => Some(ColorSet::GREEN),
        "azorius" => Some(ColorSet::WHITE.union(ColorSet::BLUE)),
        "dimir" => Some(ColorSet::BLUE.union(ColorSet::BLACK)),
        "rakdos" => Some(ColorSet::BLACK.union(ColorSet::RED)),
        "gruul" => Some(ColorSet::RED.union(ColorSet::GREEN)),
        "selesnya" => Some(ColorSet::GREEN.union(ColorSet::WHITE)),
        "orzhov" => Some(ColorSet::WHITE.union(ColorSet::BLACK)),
        "izzet" => Some(ColorSet::BLUE.union(ColorSet::RED)),
        "golgari" => Some(ColorSet::BLACK.union(ColorSet::GREEN)),
        "boros" => Some(ColorSet::RED.union(ColorSet::WHITE)),
        "simic" => Some(ColorSet::GREEN.union(ColorSet::BLUE)),
        "esper" => Some(ColorSet::from_bits(
            ColorSet::WHITE.bits() | ColorSet::BLUE.bits() | ColorSet::BLACK.bits(),
        )),
        "grixis" => Some(ColorSet::from_bits(
            ColorSet::BLUE.bits() | ColorSet::BLACK.bits() | ColorSet::RED.bits(),
        )),
        "jund" => Some(ColorSet::from_bits(
            ColorSet::BLACK.bits() | ColorSet::RED.bits() | ColorSet::GREEN.bits(),
        )),
        "naya" => Some(ColorSet::from_bits(
            ColorSet::RED.bits() | ColorSet::GREEN.bits() | ColorSet::WHITE.bits(),
        )),
        "bant" => Some(ColorSet::from_bits(
            ColorSet::GREEN.bits() | ColorSet::WHITE.bits() | ColorSet::BLUE.bits(),
        )),
        "abzan" => Some(ColorSet::from_bits(
            ColorSet::WHITE.bits() | ColorSet::BLACK.bits() | ColorSet::GREEN.bits(),
        )),
        "jeskai" => Some(ColorSet::from_bits(
            ColorSet::BLUE.bits() | ColorSet::RED.bits() | ColorSet::WHITE.bits(),
        )),
        "sultai" => Some(ColorSet::from_bits(
            ColorSet::BLACK.bits() | ColorSet::GREEN.bits() | ColorSet::BLUE.bits(),
        )),
        "mardu" => Some(ColorSet::from_bits(
            ColorSet::RED.bits() | ColorSet::WHITE.bits() | ColorSet::BLACK.bits(),
        )),
        "temur" => Some(ColorSet::from_bits(
            ColorSet::GREEN.bits() | ColorSet::BLUE.bits() | ColorSet::RED.bits(),
        )),
        _ => None,
    };

    if let Some(set) = named {
        return Ok(ColorTarget::Colors(set));
    }

    ColorSet::from_letters(&lower)
        .filter(|set| !set.is_empty())
        .map(ColorTarget::Colors)
        .ok_or_else(|| {
            QuerySyntaxError::new(
                QuerySyntaxErrorKind::InvalidColorValue {
                    value: raw.to_owned(),
                },
                span,
                input,
            )
        })
}

fn token_label(kind: &TokenKind) -> String {
    match kind {
        TokenKind::LParen => "(".to_owned(),
        TokenKind::RParen => ")".to_owned(),
        TokenKind::Minus => "-".to_owned(),
        TokenKind::And => "AND".to_owned(),
        TokenKind::Or => "OR".to_owned(),
        TokenKind::Word(w) | TokenKind::Quoted(w) => w.clone(),
        TokenKind::Predicate { key, op, value, .. } => format!("{key}{}{value}", op.as_str()),
    }
}
