use crate::diagnostics::{Diagnostic, Diagnostics, Span};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Lifetime(String),
    Integer { digits: String, ty: String },
    Keyword(&'static str),
    Symbol(char),
    Arrow,
    PathSeparator,
    CAbi,
    Invalid,
    Eof,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

const KEYWORDS: &[&str] = &[
    "pub",
    "extern",
    "fn",
    "enum",
    "mod",
    "use",
    "crate",
    "from",
    "effects",
    "comptime",
    "own",
    "mut",
    "unit",
    "let",
    "var",
    "if",
    "match",
    "else",
    "loop",
    "break",
    "continue",
    "return",
    "region",
    "copy",
    "move",
    "borrow",
    "borrow_mut",
    "true",
    "false",
];

pub const INTEGER_TYPES: &[&str] = &["u8", "u16", "u32", "u64", "usize"];

fn ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn ident_continue(byte: u8) -> bool {
    ident_start(byte) || byte.is_ascii_digit()
}

pub fn lex(source: &str, diagnostics: &mut Diagnostics) -> Vec<Token> {
    lex_file(source, 0, diagnostics)
}

pub(crate) fn lex_file(source: &str, file: usize, diagnostics: &mut Diagnostics) -> Vec<Token> {
    lex_with_comments(source, file, diagnostics, &mut Vec::new())
}

pub(crate) fn lex_with_comments(
    source: &str,
    file: usize,
    diagnostics: &mut Diagnostics,
    comments: &mut Vec<Span>,
) -> Vec<Token> {
    let bytes = source.as_bytes();
    let mut pos = 0;
    let mut tokens = Vec::new();
    while let Some(&byte) = bytes.get(pos) {
        let start = pos;
        pos += 1;
        let kind = match byte {
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            b'/' if bytes.get(pos) == Some(&b'/') => {
                pos += 1;
                while bytes
                    .get(pos)
                    .is_some_and(|byte| !matches!(byte, b'\r' | b'\n'))
                {
                    pos += 1;
                }
                comments.push(Span {
                    file,
                    start,
                    end: pos,
                });
                continue;
            }
            b'-' if bytes.get(pos) == Some(&b'>') => {
                pos += 1;
                TokenKind::Arrow
            }
            b':' if bytes.get(pos) == Some(&b':') => {
                pos += 1;
                TokenKind::PathSeparator
            }
            b'"' if bytes[pos..].starts_with(b"c\"") => {
                pos += 2;
                TokenKind::CAbi
            }
            b'(' | b')' | b'{' | b'}' | b'[' | b']' | b':' | b';' | b',' | b'=' | b'&' | b'*' => {
                TokenKind::Symbol(char::from(byte))
            }
            b'0'..=b'9' => {
                while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                    pos += 1;
                }
                let digits = &source[start..pos];
                let suffix = pos;
                while bytes.get(pos).is_some_and(|byte| ident_continue(*byte)) {
                    pos += 1;
                }
                let ty = &source[suffix..pos];
                if (digits.len() == 1 || !digits.starts_with('0')) && INTEGER_TYPES.contains(&ty) {
                    TokenKind::Integer {
                        digits: digits.into(),
                        ty: ty.into(),
                    }
                } else {
                    TokenKind::Invalid
                }
            }
            b'\'' if bytes.get(pos).is_some_and(|byte| ident_start(*byte)) => {
                while bytes.get(pos).is_some_and(|byte| ident_continue(*byte)) {
                    pos += 1;
                }
                let name = &source[start + 1..pos];
                if KEYWORDS.contains(&name) {
                    TokenKind::Invalid
                } else {
                    TokenKind::Lifetime(name.into())
                }
            }
            _ if ident_start(byte) => {
                while bytes.get(pos).is_some_and(|byte| ident_continue(*byte)) {
                    pos += 1;
                }
                let name = &source[start..pos];
                match KEYWORDS.iter().find(|&&keyword| keyword == name) {
                    Some(keyword) => TokenKind::Keyword(keyword),
                    None => TokenKind::Ident(name.into()),
                }
            }
            _ => {
                while !source.is_char_boundary(pos) {
                    pos += 1;
                }
                TokenKind::Invalid
            }
        };
        let span = Span {
            file,
            start,
            end: pos,
        };
        if kind == TokenKind::Invalid {
            diagnostics.push(Diagnostic::error(span, "S001", "invalid token"));
        }
        tokens.push(Token { kind, span });
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            file,
            start: pos,
            end: pos,
        },
    });
    tokens
}
