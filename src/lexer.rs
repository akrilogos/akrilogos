use crate::diagnostics::{Diagnostic, Diagnostics, Span};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Lifetime(String),
    Integer { digits: String, ty: String },
    Float { number: String, ty: &'static str },
    StringLiteral(String),
    MultilineString(String),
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
    "unsafe",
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
    "while",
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
pub const FLOAT_TYPES: &[&str] = &["f32", "f64"];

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
            b'"' => scan_string(source, &mut pos),
            b'\\' if bytes.get(pos) == Some(&b'\\') => {
                pos += 1;
                scan_multiline_string(source, &mut pos)
            }
            b'(' | b')' | b'{' | b'}' | b'[' | b']' | b':' | b';' | b',' | b'.' | b'=' | b'&'
            | b'*' | b'!' => TokenKind::Symbol(char::from(byte)),
            b'0'..=b'9' => scan_number(source, start, &mut pos),
            b'-' if bytes.get(pos).is_some_and(u8::is_ascii_digit) => {
                scan_number(source, start, &mut pos)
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

fn scan_number(source: &str, start: usize, pos: &mut usize) -> TokenKind {
    let bytes = source.as_bytes();
    let negative = bytes[start] == b'-';
    let digits_start = start + usize::from(negative);
    if let Some(radix) = integer_radix(&source[digits_start..]) {
        *pos = digits_start + 2;
        let valid = scan_integer_digits(bytes, pos, radix);
        let suffix = *pos;
        scan_suffix(bytes, pos);
        if !negative && valid && INTEGER_TYPES.contains(&&source[suffix..*pos]) {
            return integer_token(&source[start..suffix], &source[suffix..*pos]);
        }
        return TokenKind::Invalid;
    }

    scan_digits(bytes, pos);
    let separated = bytes.get(*pos) == Some(&b'_');
    let valid_integer = if separated {
        *pos = digits_start;
        scan_integer_digits(bytes, pos, 10)
    } else {
        true
    };
    let integer_end = *pos;
    let mut valid_float = !separated;
    if bytes.get(*pos) == Some(&b'.') {
        *pos += 1;
        let fraction = *pos;
        scan_digits(bytes, pos);
        valid_float &= *pos > fraction;
    }
    if matches!(bytes.get(*pos), Some(b'e' | b'E')) {
        *pos += 1;
        if matches!(bytes.get(*pos), Some(b'+' | b'-')) {
            *pos += 1;
        }
        let exponent = *pos;
        scan_digits(bytes, pos);
        valid_float &= *pos > exponent;
    }
    let suffix = *pos;
    scan_suffix(bytes, pos);
    let ty = &source[suffix..*pos];
    let number = &source[start..suffix];
    if let Some(&ty) = FLOAT_TYPES.iter().find(|&&candidate| candidate == ty) {
        if valid_float {
            return TokenKind::Float {
                number: number.into(),
                ty,
            };
        }
    }
    if !negative
        && suffix == integer_end
        && valid_integer
        && (number.len() == 1 || !number.starts_with('0'))
        && INTEGER_TYPES.contains(&ty)
    {
        integer_token(number, ty)
    } else {
        TokenKind::Invalid
    }
}

fn integer_radix(number: &str) -> Option<u32> {
    match number.as_bytes() {
        [b'0', b'b', ..] => Some(2),
        [b'0', b'o', ..] => Some(8),
        [b'0', b'x', ..] => Some(16),
        _ => None,
    }
}

pub(crate) fn integer_value(digits: &str) -> Result<u64, std::num::ParseIntError> {
    if let Some(radix) = integer_radix(digits) {
        u64::from_str_radix(&digits[2..], radix)
    } else {
        digits.parse()
    }
}

fn integer_token(number: &str, ty: &str) -> TokenKind {
    let mut digits = number.to_owned();
    digits.retain(|ch| ch != '_');
    TokenKind::Integer {
        digits,
        ty: ty.into(),
    }
}

fn scan_integer_digits(bytes: &[u8], pos: &mut usize, radix: u32) -> bool {
    let mut valid = true;
    let mut previous_was_digit = false;
    while let Some(&byte) = bytes.get(*pos) {
        if char::from(byte).is_digit(radix) {
            previous_was_digit = true;
        } else if byte == b'_' {
            valid &= previous_was_digit;
            previous_was_digit = false;
        } else {
            break;
        }
        *pos += 1;
    }
    valid && previous_was_digit
}

fn scan_suffix(bytes: &[u8], pos: &mut usize) {
    while bytes.get(*pos).is_some_and(|byte| ident_continue(*byte)) {
        *pos += 1;
    }
}

fn scan_digits(bytes: &[u8], pos: &mut usize) {
    while bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
        *pos += 1;
    }
}

fn scan_multiline_string(source: &str, pos: &mut usize) -> TokenKind {
    let mut text = String::new();
    loop {
        let line = &source[*pos..];
        let end = line.find(['\r', '\n']).unwrap_or(line.len());
        text.push_str(&line[..end]);
        *pos += end;

        let rest = &line[end..];
        let Some(next_line) = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix(['\r', '\n']))
        else {
            break;
        };
        let next_line = next_line.trim_start_matches([' ', '\t']);
        let Some(content) = next_line.strip_prefix(r"\\") else {
            break;
        };
        text.push('\n');
        *pos = source.len() - content.len();
    }
    TokenKind::MultilineString(text)
}

fn scan_string(source: &str, pos: &mut usize) -> TokenKind {
    let mut text = String::new();
    let mut valid = true;
    let mut escaped = false;
    for ch in source[*pos..].chars() {
        if matches!(ch, '\r' | '\n') {
            break;
        }
        *pos += ch.len_utf8();
        if escaped {
            match ch {
                '"' | '\\' => text.push(ch),
                'n' => text.push('\n'),
                'r' => text.push('\r'),
                't' => text.push('\t'),
                '0' => text.push('\0'),
                _ => valid = false,
            }
            escaped = false;
        } else {
            match ch {
                '"' if valid => return TokenKind::StringLiteral(text),
                '"' => break,
                '\\' => escaped = true,
                _ => text.push(ch),
            }
        }
    }
    TokenKind::Invalid
}
