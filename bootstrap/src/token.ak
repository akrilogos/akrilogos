use crate::span::Span;
use crate::span::push_spanned;
use crate::span::span_at;
use crate::span::spanned_count;
use crate::span::tag_at;
use std::num::eq_u32;

// OutOfBounds is a failed lookup. Invalid is a real token with a source span.
pub enum TokenKind {
    Eof,
    Ident,
    Lifetime,
    Integer,
    Keyword,
    Arrow,
    PathSeparator,
    Invalid,
    CAbi,
    Comment,
    StringLiteral,
    Float,
    Range,
    Symbol(u32),
    OutOfBounds,
}

// Preserve the standalone lexer's numeric protocol.
pub fn token_code(kind: TokenKind) -> u32 {
    match kind {
        .Eof { return 0; }
        .Ident { return 1; }
        .Lifetime { return 2; }
        .Integer { return 3; }
        .Keyword { return 4; }
        .Arrow { return 5; }
        .PathSeparator { return 6; }
        .Invalid { return 7; }
        .CAbi { return 8; }
        .Comment { return 9; }
        .StringLiteral { return 10; }
        .Float { return 11; }
        .Range { return 12; }
        .Symbol(byte) { return byte; }
        .OutOfBounds { return 0xffff_ffff; }
    }
}

pub fn is_symbol(byte: u32) -> bool {
    // ! & ( ) * + , - . / : ; < = > @ [ ] { }
    return eq_u32(byte, 33) or eq_u32(byte, 38) or eq_u32(byte, 40)
        or eq_u32(byte, 41) or eq_u32(byte, 42) or eq_u32(byte, 43)
        or eq_u32(byte, 44) or eq_u32(byte, 45) or eq_u32(byte, 46)
        or eq_u32(byte, 47) or eq_u32(byte, 58) or eq_u32(byte, 59)
        or eq_u32(byte, 60) or eq_u32(byte, 61) or eq_u32(byte, 62)
        or eq_u32(byte, 64) or eq_u32(byte, 91) or eq_u32(byte, 93)
        or eq_u32(byte, 123) or eq_u32(byte, 125);
}

pub fn push_token['t, 'a](tokens: &'t mut ArrayList[u32], allocator: &'a Allocator, kind: TokenKind, location: Span) -> bool effects(allocate, foreign) {
    let code = token_code(kind);
    if kind is .OutOfBounds or (kind is .Symbol and !is_symbol(code)) { return false; }
    return push_spanned(move(tokens), allocator, code, location);
}

pub fn token_count['t](tokens: &'t ArrayList[u32]) -> u32 effects(foreign) {
    return spanned_count(tokens);
}

pub fn token_span['t](tokens: &'t ArrayList[u32], index: u32) -> Span effects(foreign) {
    return span_at(tokens, index);
}

pub fn token_kind['t](tokens: &'t ArrayList[u32], index: u32) -> TokenKind effects(foreign) {
    var code = 0;
    if !tag_at(tokens, index, borrow_mut(code)) { return TokenKind::OutOfBounds; }
    if eq_u32(code, 0) { return TokenKind::Eof; }
    if eq_u32(code, 1) { return TokenKind::Ident; }
    if eq_u32(code, 2) { return TokenKind::Lifetime; }
    if eq_u32(code, 3) { return TokenKind::Integer; }
    if eq_u32(code, 4) { return TokenKind::Keyword; }
    if eq_u32(code, 5) { return TokenKind::Arrow; }
    if eq_u32(code, 6) { return TokenKind::PathSeparator; }
    if eq_u32(code, 7) { return TokenKind::Invalid; }
    if eq_u32(code, 8) { return TokenKind::CAbi; }
    if eq_u32(code, 9) { return TokenKind::Comment; }
    if eq_u32(code, 10) { return TokenKind::StringLiteral; }
    if eq_u32(code, 11) { return TokenKind::Float; }
    if eq_u32(code, 12) { return TokenKind::Range; }
    if is_symbol(code) { return TokenKind::Symbol(code); }
    return TokenKind::OutOfBounds;
}
