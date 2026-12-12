use crate::diagnostics::invalid_token;
use crate::source::source_limit;
use crate::span::span;
use crate::token::TokenKind;
use crate::token::is_symbol;
use crate::token::push_token;
use crate::token::token_count;
use std::ascii::is_ascii_alphabetic;
use std::ascii::is_ascii_alphanumeric;
use std::ascii::is_ascii_digit;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::collections::empty_array_list;
use std::collections::release_array_list;
use std::num::eq_u32;
use std::num::wrapping_mul_u32;
use std::num::wrapping_sub_u32;

// Complete transfers the token table and the diagnostic table, in that order.
// Invalid tokens are recoverable and appear in both tables.
pub enum LexResult {
    Complete(own ArrayList[u32], own ArrayList[u32]),
    LimitExceeded,
    AllocationFailed,
}

fn between(byte: u32, first: u32, last: u32) -> bool {
    return !less_u32(byte, first) and !less_u32(last, byte);
}

fn next(offset: u32) -> u32 {
    return add_wrapping_u32(offset, 1);
}

fn ident_continue(byte: u32) -> bool {
    return eq_u32(byte, 95) or is_ascii_alphanumeric(byte);
}

fn ident_start(byte: u32) -> bool {
    return eq_u32(byte, 95) or is_ascii_alphabetic(byte);
}

fn scan_ident['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    while ident_continue(byte_at(source, pos)) {
        pos = next(pos);
    }
    return pos;
}

fn scan_digits['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    while is_ascii_digit(byte_at(source, pos)) {
        pos = next(pos);
    }
    return pos;
}

fn scan_comment['src](source: &'src ByteBuffer, start: u32, length: u32) -> u32 effects(foreign) {
    var pos = start;
    while less_u32(pos, length) {
        let byte = byte_at(source, pos);
        if eq_u32(byte, 10) or eq_u32(byte, 13) {
            return pos;
        }
        pos = next(pos);
    }
    return pos;
}

fn scan_utf8_tail['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    while between(byte_at(source, pos), 128, 191) {
        pos = next(pos);
    }
    return pos;
}
// Encodes up to five bytes from [a-z0-9_] in base 64. All digits are nonzero,
// so different words have different codes even when their lengths differ.
fn word_code['src](source: &'src ByteBuffer, start: u32, end: u32) -> u32 effects(foreign) {
    var pos = start;
    var code = 0;
    var count = 0;
    while less_u32(pos, end) {
        if eq_u32(count, 5) {
            return 0;
        }
        count = next(count);
        let byte = byte_at(source, pos);
        var value = 0;
        if between(byte, 97, 122) {
            // Subtract 96 to produce 1 through 26.
            value = wrapping_sub_u32(byte, 96);
        } else if is_ascii_digit(byte) {
            // Subtract 21 to produce 27 through 36.
            value = wrapping_sub_u32(byte, 21);
        } else if eq_u32(byte, 95) {
            value = 37;
        } else {
            return 0;
        }
        code = add_wrapping_u32(wrapping_mul_u32(code, 64), value);
        pos = next(pos);
    }
    return code;
}

fn long_keyword['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let split = add_wrapping_u32(start, 5);
    if less_u32(split, start) {
        return false;
    }
    if less_u32(split, end) {
        let prefix = word_code(source, start, split);
        let suffix = word_code(source, split, end);
        // unsafe
        if eq_u32(prefix, 356069446) {
            return eq_u32(suffix, 5);
        }
        // extern
        if eq_u32(prefix, 90259794) {
            return eq_u32(suffix, 14);
        }
        // effects
        if eq_u32(prefix, 85483843) {
            return eq_u32(suffix, 1299);
        }
        // comptime
        if eq_u32(prefix, 54318100) {
            return eq_u32(suffix, 37701);
        }
        // continue
        if eq_u32(prefix, 54322441) {
            return eq_u32(suffix, 58693);
        }
        // return
        if eq_u32(prefix, 303383890) {
            return eq_u32(suffix, 14);
        }
        // region
        if eq_u32(prefix, 303329871) {
            return eq_u32(suffix, 14);
        }
        // borrow and borrow_mut share the first five bytes.
        if eq_u32(prefix, 37561487) {
            return eq_u32(suffix, 23) or eq_u32(suffix, 395629908);
        }
    }
    return false;
}

fn keyword['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code = word_code(source, start, end);
    // enum
    if eq_u32(code, 1369421) {
        return true;
    }
    // match
    if eq_u32(code, 218448072) {
        return true;
    }
    // pub
    if eq_u32(code, 66882) {
        return true;
    }
    // fn
    if eq_u32(code, 398) {
        return true;
    }
    // mod
    if eq_u32(code, 54212) {
        return true;
    }
    // use
    if eq_u32(code, 87237) {
        return true;
    }
    // crate
    if eq_u32(code, 55055621) {
        return true;
    }
    // from
    if eq_u32(code, 1647565) {
        return true;
    }
    // own
    if eq_u32(code, 62926) {
        return true;
    }
    // mut
    if eq_u32(code, 54612) {
        return true;
    }
    // unit
    if eq_u32(code, 5562964) {
        return true;
    }
    // let
    if eq_u32(code, 49492) {
        return true;
    }
    // var
    if eq_u32(code, 90194) {
        return true;
    }
    // if
    if eq_u32(code, 582) {
        return true;
    }
    // else
    if eq_u32(code, 1361093) {
        return true;
    }
    // loop
    if eq_u32(code, 3208144) {
        return true;
    }
    // while
    if eq_u32(code, 388010757) {
        return true;
    }
    // break
    if eq_u32(code, 38293579) {
        return true;
    }
    // move
    if eq_u32(code, 3470725) {
        return true;
    }
    // true
    if eq_u32(code, 5317957) {
        return true;
    }
    // false
    if eq_u32(code, 100975813) {
        return true;
    }
    return long_keyword(source, start, end);
}

fn integer_suffix['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code = word_code(source, start, end);
    // u8
    if eq_u32(code, 1379) {
        return true;
    }
    // u16
    if eq_u32(code, 87841) {
        return true;
    }
    // u32
    if eq_u32(code, 87965) {
        return true;
    }
    // u64
    if eq_u32(code, 88159) {
        return true;
    }
    // usize
    return eq_u32(code, 357340805);
}

fn valid_decimal_integer['src](source: &'src ByteBuffer, first: u32, after: u32, suffix: u32, end: u32) -> bool effects(foreign) {
    if eq_u32(first, 48) and less_u32(after, suffix) {
        return false;
    }
    return eq_u32(suffix, end) or integer_suffix(source, suffix, end);
}

fn integer_base(marker: u32) -> u32 {
    if eq_u32(marker, 98) {
        return 2;
    }
    if eq_u32(marker, 111) {
        return 8;
    }
    if eq_u32(marker, 120) {
        return 16;
    }
    return 10;
}

fn base_digit(byte: u32, base: u32) -> bool {
    if eq_u32(base, 16) {
        return between(byte, 65, 70) or between(byte, 97, 102) or is_ascii_digit(byte);
    }
    return between(byte, 48, add_wrapping_u32(47, base));
}

fn scan_integer_digits['src, 'out](source: &'src ByteBuffer, start: u32, base: u32, valid_out: &'out mut bool) -> u32 effects(foreign) {
    var pos = start;
    var previous_was_digit = false;
    var valid = true;
    loop {
        let byte = byte_at(source, pos);
        if base_digit(byte, base) {
            previous_was_digit = true;
        } else if eq_u32(byte, 95) {
            if !previous_was_digit {
                valid = false;
            }
            previous_was_digit = false;
        } else {
            *valid_out = valid and previous_was_digit;
            return pos;
        }
        pos = next(pos);
    }
}

fn scan_number['src, 'out](source: &'src ByteBuffer, start: u32, negative: bool, end_out: &'out mut u32) -> TokenKind effects(foreign) {
    let after = next(start);
    let first = byte_at(source, start);
    let base = if eq_u32(first, 48) { integer_base(byte_at(source, after)) } else { 10 };
    var valid_integer = true;
    if !eq_u32(base, 10) {
        let suffix = scan_integer_digits(source, next(after), base, borrow_mut(valid_integer));
        let end = scan_ident(source, suffix);
        *end_out = end;
        if !negative and valid_integer and (eq_u32(suffix, end) or integer_suffix(source, suffix, end)) {
            return TokenKind::Integer;
        }
        return TokenKind::Invalid;
    }
    let plain_end = scan_digits(source, after);
    var integer_end = plain_end;
    if eq_u32(byte_at(source, plain_end), 95) {
        integer_end = scan_integer_digits(source, start, base, borrow_mut(valid_integer));
    }
    var suffix = integer_end;
    var valid_float = eq_u32(plain_end, integer_end);
    if eq_u32(byte_at(source, suffix), 46) and !eq_u32(byte_at(source, next(suffix)), 46) {
        let fraction = next(suffix);
        suffix = scan_digits(source, fraction);
        if eq_u32(fraction, suffix) {
            valid_float = false;
        }
    }
    let marker = byte_at(source, suffix);
    if eq_u32(marker, 101) or eq_u32(marker, 69) {
        var exponent = next(suffix);
        let sign = byte_at(source, exponent);
        if eq_u32(sign, 43) or eq_u32(sign, 45) {
            exponent = next(exponent);
        }
        suffix = scan_digits(source, exponent);
        if eq_u32(suffix, exponent) {
            valid_float = false;
        }
    }
    let end = scan_ident(source, suffix);
    *end_out = end;
    if valid_float {
        let code = word_code(source, suffix, end);
        // f32 and f64
        if eq_u32(code, 26525) or eq_u32(code, 26719) {
            return TokenKind::Float;
        }
    }
    if !negative and valid_integer and eq_u32(integer_end, suffix) and valid_decimal_integer(source, first, after, suffix, end) {
        return TokenKind::Integer;
    }
    return TokenKind::Invalid;
}

fn whitespace(byte: u32) -> bool {
    return eq_u32(byte, 32) or eq_u32(byte, 9) or eq_u32(byte, 10) or eq_u32(byte, 13);
}

fn string_escape(byte: u32) -> bool {
    // Double quote, backslash, 0, n, r, t.
    if eq_u32(byte, 34) { return true; }
    if eq_u32(byte, 92) { return true; }
    if eq_u32(byte, 48) { return true; }
    if eq_u32(byte, 110) { return true; }
    if eq_u32(byte, 114) { return true; }
    return eq_u32(byte, 116);
}

fn scan_string['src, 'out](source: &'src ByteBuffer, start: u32, end_out: &'out mut u32) -> TokenKind effects(foreign) {
    var pos = start;
    var escaped = false;
    var valid = true;
    loop {
        let byte = byte_at(source, pos);
        if eq_u32(byte, 256) or eq_u32(byte, 10) or eq_u32(byte, 13) {
            *end_out = pos;
            return TokenKind::Invalid;
        }
        pos = next(pos);
        if escaped {
            if !string_escape(byte) {
                valid = false;
            }
            escaped = false;
        } else {
            if eq_u32(byte, 34) {
                *end_out = pos;
                if valid { return TokenKind::StringLiteral; }
                return TokenKind::Invalid;
            }
            escaped = eq_u32(byte, 92);
        }
    }
}

fn scan_token['src, 'out](source: &'src ByteBuffer, start: u32, length: u32, end: &'out mut u32) -> TokenKind effects(foreign) {
    let byte = byte_at(source, start);
    let after = next(start);
    if ident_start(byte) {
        let stop = scan_ident(source, after);
        *end = stop;
        if keyword(source, start, stop) { return TokenKind::Keyword; }
        return TokenKind::Ident;
    }
    if is_ascii_digit(byte) {
        return scan_number(source, start, false, move(end));
    }
    let lookahead = byte_at(source, after);
    // //
    if eq_u32(byte, 47) and eq_u32(lookahead, 47) {
        *end = scan_comment(source, next(after), length);
        return TokenKind::Comment;
    }
    // ->
    if eq_u32(byte, 45) {
        if eq_u32(lookahead, 62) {
            *end = next(after);
            return TokenKind::Arrow;
        }
        if is_ascii_digit(lookahead) {
            return scan_number(source, after, true, move(end));
        }
    }
    // ..
    if eq_u32(byte, 46) and eq_u32(lookahead, 46) {
        *end = next(after);
        return TokenKind::Range;
    }
    // ::
    if eq_u32(byte, 58) and eq_u32(lookahead, 58) {
        *end = next(after);
        return TokenKind::PathSeparator;
    }
    // String literals and the "c" ABI marker.
    if eq_u32(byte, 34) {
        if eq_u32(lookahead, 99) and eq_u32(byte_at(source, next(after)), 34) {
            *end = next(next(after));
            return TokenKind::CAbi;
        }
        return scan_string(source, after, move(end));
    }
    // '
    if eq_u32(byte, 39) and ident_start(lookahead) {
        let stop = scan_ident(source, next(after));
        *end = stop;
        if keyword(source, after, stop) { return TokenKind::Invalid; }
        return TokenKind::Lifetime;
    }
    if is_symbol(byte) {
        *end = after;
        return TokenKind::Symbol(byte);
    }
    *end = scan_utf8_tail(source, after);
    return TokenKind::Invalid;
}

fn failed_scan(tokens: own ArrayList[u32], errors: own ArrayList[u32]) -> LexResult effects(foreign, release) {
    // Four u32 slots per token, including EOF. There can never be more
    // diagnostics than tokens, so the token table reaches this limit first.
    let full = eq_u32(token_count(borrow(tokens)), 0x3fff_ffff);
    release_array_list(move(tokens));
    release_array_list(move(errors));
    if full { return LexResult::LimitExceeded; }
    return LexResult::AllocationFailed;
}

// Scan a validated source without performing any I/O. A successful stream
// always includes comments and exactly one zero-width EOF token.
pub fn lex['src, 'a](file: u32, source: &'src ByteBuffer, allocator: &'a Allocator) -> LexResult effects(allocate, foreign, release) {
    let length = byte_len(source);
    if less_u32(source_limit(), length) { return LexResult::LimitExceeded; }
    var tokens = empty_array_list[u32]();
    var errors = empty_array_list[u32]();
    var pos = 0;
    while less_u32(pos, length) {
        if whitespace(byte_at(source, pos)) {
            pos = next(pos);
            continue;
        }
        var end = pos;
        let kind = scan_token(source, pos, length, borrow_mut(end));
        let location = span(file, pos, end);
        if !push_token(borrow_mut(tokens), allocator, kind, location)
            or (kind is .Invalid and !invalid_token(borrow_mut(errors), allocator, location)) {
            return failed_scan(move(tokens), move(errors));
        }
        pos = end;
    }
    if !push_token(borrow_mut(tokens), allocator, TokenKind::Eof, span(file, length, length)) {
        return failed_scan(move(tokens), move(errors));
    }
    return LexResult::Complete(move(tokens), move(errors));
}
