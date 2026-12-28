//! UTF-8-safe lexer for Scryfall-syntax card search queries.

use crate::error::{QuerySpan, QuerySyntaxError, QuerySyntaxErrorKind};
use crate::types::CompareOp;

/// Token emitted by [`tokenize`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: QuerySpan,
}

/// Token variants produced from a raw query string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    LParen,
    RParen,
    Minus,
    And,
    Or,
    Word(String),
    Quoted(String),
    Predicate {
        key: String,
        op: CompareOp,
        value: String,
        value_span: QuerySpan,
    },
}

/// Tokenizes arbitrary UTF-8 query input with zero panics.
pub fn tokenize(input: &str) -> Result<Vec<Token>, QuerySyntaxError> {
    let mut tokens = Vec::new();
    let mut cursor = Cursor::new(input);

    while let Some((idx, ch)) = cursor.peek() {
        if ch.is_whitespace() {
            cursor.bump();
            continue;
        }
        match ch {
            '(' => {
                let end = cursor.bump_end();
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    span: QuerySpan::new(idx, end),
                });
            }
            ')' => {
                let end = cursor.bump_end();
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    span: QuerySpan::new(idx, end),
                });
            }
            '-' => {
                let end = cursor.bump_end();
                tokens.push(Token {
                    kind: TokenKind::Minus,
                    span: QuerySpan::new(idx, end),
                });
            }
            '"' => {
                let (value, span) = read_quoted(&mut cursor)?;
                tokens.push(Token {
                    kind: TokenKind::Quoted(value),
                    span,
                });
            }
            _ => {
                let token = read_atom(&mut cursor)?;
                tokens.push(token);
            }
        }
    }

    Ok(tokens)
}

struct Cursor<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn peek(&self) -> Option<(usize, char)> {
        self.input[self.pos..]
            .chars()
            .next()
            .map(|ch| (self.pos, ch))
    }

    fn peek_next(&self) -> Option<char> {
        let mut iter = self.input[self.pos..].chars();
        let _ = iter.next()?;
        iter.next()
    }

    fn bump(&mut self) -> Option<(usize, char)> {
        let ch = self.input[self.pos..].chars().next()?;
        let start = self.pos;
        self.pos += ch.len_utf8();
        Some((start, ch))
    }

    fn bump_end(&mut self) -> usize {
        if let Some((_, ch)) = self.bump() {
            let _ = ch;
        }
        self.pos
    }

    const fn pos(&self) -> usize {
        self.pos
    }
}

fn read_quoted(cursor: &mut Cursor<'_>) -> Result<(String, QuerySpan), QuerySyntaxError> {
    let start = cursor.pos();
    // Consume opening quote.
    let _ = cursor.bump();
    let mut out = String::new();

    while let Some((idx, ch)) = cursor.bump() {
        match ch {
            '"' => {
                return Ok((out, QuerySpan::new(start, cursor.pos())));
            }
            '\\' => {
                let Some((esc_idx, esc)) = cursor.bump() else {
                    return Err(QuerySyntaxError::new(
                        QuerySyntaxErrorKind::UnterminatedQuote,
                        QuerySpan::new(start, cursor.pos()),
                        cursor.input,
                    ));
                };
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => {
                        return Err(QuerySyntaxError::new(
                            QuerySyntaxErrorKind::InvalidEscape { ch: other },
                            QuerySpan::new(esc_idx, cursor.pos()),
                            cursor.input,
                        ));
                    }
                }
            }
            other => {
                let _ = idx;
                if !ef_core::spoiler_norm::is_control_or_invisible_char(other) {
                    out.push(other);
                }
            }
        }
    }

    Err(QuerySyntaxError::new(
        QuerySyntaxErrorKind::UnterminatedQuote,
        QuerySpan::new(start, cursor.pos()),
        cursor.input,
    ))
}

fn is_atom_stop(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '(' | ')' | '"')
}

fn is_op_start(ch: char) -> bool {
    matches!(ch, ':' | '=' | '!' | '<' | '>')
}

fn read_compare_op(cursor: &mut Cursor<'_>) -> Option<CompareOp> {
    let (_, ch) = cursor.peek()?;
    match ch {
        ':' => {
            let _ = cursor.bump();
            Some(CompareOp::Colon)
        }
        '=' => {
            let _ = cursor.bump();
            Some(CompareOp::Eq)
        }
        '!' => {
            if cursor.peek_next() == Some('=') {
                let _ = cursor.bump();
                let _ = cursor.bump();
                Some(CompareOp::Ne)
            } else {
                None
            }
        }
        '<' => {
            let _ = cursor.bump();
            if cursor.peek().map(|(_, c)| c) == Some('=') {
                let _ = cursor.bump();
                Some(CompareOp::Le)
            } else {
                Some(CompareOp::Lt)
            }
        }
        '>' => {
            let _ = cursor.bump();
            if cursor.peek().map(|(_, c)| c) == Some('=') {
                let _ = cursor.bump();
                Some(CompareOp::Ge)
            } else {
                Some(CompareOp::Gt)
            }
        }
        _ => None,
    }
}

fn read_atom(cursor: &mut Cursor<'_>) -> Result<Token, QuerySyntaxError> {
    let start = cursor.pos();
    let mut head = String::new();

    while let Some((_, ch)) = cursor.peek() {
        if is_atom_stop(ch) || is_op_start(ch) {
            break;
        }
        if let Some((_, c)) = cursor.bump()
            && !ef_core::spoiler_norm::is_control_or_invisible_char(c)
        {
            head.push(c);
        }
    }

    // If the atom stopped at a predicate operator, parse `key <op> value`.
    if let Some((_, op_ch)) = cursor.peek()
        && is_op_start(op_ch)
    {
        if let Some(op) = read_compare_op(cursor) {
            if head.is_empty() {
                let end = cursor.pos();
                return Err(QuerySyntaxError::new(
                    QuerySyntaxErrorKind::UnexpectedToken {
                        token: op.as_str().to_owned(),
                    },
                    QuerySpan::new(start, end),
                    cursor.input,
                ));
            }
            let val_start = cursor.pos();
            let (value, value_span) = if let Some((_, '"')) = cursor.peek() {
                read_quoted(cursor)?
            } else {
                let mut val = String::new();
                while let Some((_, ch)) = cursor.peek() {
                    if is_atom_stop(ch) {
                        break;
                    }
                    if let Some((_, c)) = cursor.bump()
                        && !ef_core::spoiler_norm::is_control_or_invisible_char(c)
                    {
                        val.push(c);
                    }
                }
                (val, QuerySpan::new(val_start, cursor.pos()))
            };

            return Ok(Token {
                kind: TokenKind::Predicate {
                    key: head,
                    op,
                    value,
                    value_span,
                },
                span: QuerySpan::new(start, cursor.pos()),
            });
        }

        // Lone `!` without `=`: consume remaining atom chars and treat as bare word.
        while let Some((_, ch)) = cursor.peek() {
            if is_atom_stop(ch) {
                break;
            }
            if let Some((_, c)) = cursor.bump() {
                head.push(c);
            }
        }
    }

    let span = QuerySpan::new(start, cursor.pos());
    let kind = if head.eq_ignore_ascii_case("and") {
        TokenKind::And
    } else if head.eq_ignore_ascii_case("or") {
        TokenKind::Or
    } else {
        TokenKind::Word(head)
    };

    Ok(Token { kind, span })
}
