use std::ascii::is_ascii_alphabetic;
use std::ascii::is_ascii_alphanumeric;
use std::ascii::is_ascii_digit;
use std::bytes::byte_at;
use std::bytes::get_byte;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::io::flush_output;
use std::io::ReadToEnd;
use std::io::read_to_end;
use std::io::write_byte_to;
use std::io::write_u32_to;
use std::io::release_stdin;
use std::io::release_stdout;
use std::num::eq_u32;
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
    loop {
        let byte = byte_at(source, pos);
        if ident_continue(byte) {
            pos = next(pos);
            continue;
        }
        if is_ascii_digit(byte) {
            pos = next(pos);
            continue;
        }
        return pos;
    }
}

fn scan_digits['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    loop {
        match get_byte(source, pos) {
            .Byte(byte) {
                if is_ascii_digit(byte) {
                    pos = next(pos);
                } else {
                    return pos;
                }
            }
            .OutOfBounds {
                return pos;
            }
        }
    }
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
            value = add_wrapping_u32(byte, 4294967200);
        } else if is_ascii_digit(byte) {
            // Subtract 21 to produce 27 through 36.
            value = add_wrapping_u32(byte, 4294967275);
        } else if eq_u32(byte, 95) {
            value = 37;
        } else {
            return 0;
        }
        let twice = add_wrapping_u32(code, code);
        let four = add_wrapping_u32(twice, twice);
        let eight = add_wrapping_u32(four, four);
        let sixteen = add_wrapping_u32(eight, eight);
        let thirty_two = add_wrapping_u32(sixteen, sixteen);
        let sixty_four = add_wrapping_u32(thirty_two, thirty_two);
        code = add_wrapping_u32(sixty_four, value);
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

fn integer_kind['src](source: &'src ByteBuffer, first: u32, after: u32, suffix: u32, end: u32) -> u32 effects(foreign) {
    if eq_u32(first, 48) and less_u32(after, suffix) {
        return 7;
    }
    return if eq_u32(suffix, end) or integer_suffix(source, suffix, end) { 3 } else { 7 };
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

fn scan_number['src, 'out](source: &'src ByteBuffer, start: u32, negative: bool, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let after = next(start);
    let first = byte_at(source, start);
    let base = if eq_u32(first, 48) { integer_base(byte_at(source, after)) } else { 10 };
    var valid_integer = true;
    if !eq_u32(base, 10) {
        var suffix = after;
        region 'digits {
            suffix = scan_integer_digits(source, next(after), base, borrow_mut['digits](valid_integer));
        }
        let end = scan_ident(source, suffix);
        *kind_out = 7;
        if negative {
            return end;
        }
        if valid_integer and (eq_u32(suffix, end) or integer_suffix(source, suffix, end)) {
            *kind_out = 3;
        }
        return end;
    }
    let plain_end = scan_digits(source, after);
    var integer_end = plain_end;
    if eq_u32(byte_at(source, plain_end), 95) {
        region 'digits {
            integer_end = scan_integer_digits(source, start, base, borrow_mut['digits](valid_integer));
        }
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
        if eq_u32(suffix, exponent) { valid_float = false; }
    }
    let end = scan_ident(source, suffix);
    if valid_float {
        let code = word_code(source, suffix, end);
        // f32 and f64
        if eq_u32(code, 26525) or eq_u32(code, 26719) {
            *kind_out = 11;
            return end;
        }
    }
    *kind_out = 7;
    if negative {
        return end;
    }
    if valid_integer and eq_u32(integer_end, suffix) {
        *kind_out = integer_kind(source, first, after, suffix, end);
    }
    return end;
}

fn whitespace(byte: u32) -> bool {
    return eq_u32(byte, 32) or eq_u32(byte, 9) or eq_u32(byte, 10) or eq_u32(byte, 13);
}

fn symbol(byte: u32) -> bool {
    // ! ( ) * , . : ; = & [ ] { }
    if eq_u32(byte, 33) {
        return true;
    }
    if between(byte, 40, 42) {
        return true;
    }
    if between(byte, 58, 59) {
        return true;
    }
    if eq_u32(byte, 44) {
        return true;
    }
    if eq_u32(byte, 46) {
        return true;
    }
    if eq_u32(byte, 61) {
        return true;
    }
    if eq_u32(byte, 38) {
        return true;
    }
    if eq_u32(byte, 91) {
        return true;
    }
    if eq_u32(byte, 93) {
        return true;
    }
    if eq_u32(byte, 123) {
        return true;
    }
    return eq_u32(byte, 125);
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

fn scan_string['src, 'out](source: &'src ByteBuffer, start: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    var pos = start;
    var escaped = false;
    var valid = true;
    *kind_out = 7;
    loop {
        let byte = byte_at(source, pos);
        if eq_u32(byte, 256) { return pos; }
        if eq_u32(byte, 10) { return pos; }
        if eq_u32(byte, 13) { return pos; }
        pos = next(pos);
        if escaped {
            if !string_escape(byte) { valid = false; }
            escaped = false;
        } else {
            if eq_u32(byte, 34) {
                if valid { *kind_out = 10; }
                return pos;
            }
            escaped = eq_u32(byte, 92);
        }
    }
}

fn scan_token['src, 'out](source: &'src ByteBuffer, start: u32, length: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let byte = byte_at(source, start);
    let after = next(start);
    if ident_start(byte) {
        let end = scan_ident(source, after);
        if keyword(source, start, end) {
            *kind_out = 4;
        } else {
            *kind_out = 1;
        }
        return end;
    }
    if is_ascii_digit(byte) {
        return scan_number(source, start, false, move(kind_out));
    }
    let lookahead = byte_at(source, after);
    // //
    if eq_u32(byte, 47) and eq_u32(lookahead, 47) {
        let end = scan_comment(source, next(after), length);
        *kind_out = 9;
        return end;
    }
    // ->
    if eq_u32(byte, 45) {
        if eq_u32(lookahead, 62) {
            let end = next(after);
            *kind_out = 5;
            return end;
        }
        if is_ascii_digit(lookahead) {
            return scan_number(source, after, true, move(kind_out));
        }
    }
    // ..
    if eq_u32(byte, 46) and eq_u32(lookahead, 46) {
        *kind_out = 12;
        return next(after);
    }
    // ::
    if eq_u32(byte, 58) and eq_u32(lookahead, 58) {
        let end = next(after);
        *kind_out = 6;
        return end;
    }
    // String literals and the "c" ABI marker.
    if eq_u32(byte, 34) {
        if eq_u32(lookahead, 99) {
            let quote = next(after);
            if eq_u32(byte_at(source, quote), 34) {
                let end = next(quote);
                *kind_out = 8;
                return end;
            }
        }
        return scan_string(source, after, move(kind_out));
    }
    // '
    if eq_u32(byte, 39) {
        if ident_start(lookahead) {
            let end = scan_ident(source, next(after));
            if keyword(source, after, end) {
                *kind_out = 7;
            } else {
                *kind_out = 2;
            }
            return end;
        }
    }
    if symbol(byte) {
        *kind_out = byte;
        return after;
    }
    let end = scan_utf8_tail(source, after);
    *kind_out = 7;
    return end;
}

fn emit_token['out](output: &'out Stdout, kind: u32, start: u32, end: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return write_u32_to(output, kind)
        and write_byte_to(output, 32)
        and write_u32_to(output, start)
        and write_byte_to(output, 32)
        and write_u32_to(output, end)
        and write_byte_to(output, 10);
}

fn tokenize['src, 'out](source: &'src ByteBuffer, output: &'out Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    let length = byte_len(source);
    var pos = 0;
    var kind = 0;
    while less_u32(pos, length) {
        if whitespace(byte_at(source, pos)) {
            pos = next(pos);
            continue;
        }
        var end = 0;
        region 'kind {
            end = scan_token(source, pos, length, borrow_mut['kind](kind));
        }
        if emit_token(output, kind, pos, end) {
            pos = end;
        } else {
            return false;
        }
    }
    return emit_token(output, 0, length, length) and flush_output(output);
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var source = empty_byte_buffer();
    var result = ReadToEnd::Complete;
    region 'read {
        // Leave room for two bytes of lookahead in u32 offsets.
        result = read_to_end(borrow['read](input), borrow_mut['read](source), borrow['read](allocator), 4294967294);
    }
    release_stdin(move(input));
    release_allocator(move(allocator));
    var status = 0;
    match result {
        .Complete {
            region 'scan {
                if !tokenize(borrow['scan](source), borrow['scan](output)) {
                    status = 4;
                }
            }
        }
        .IoError {
            status = 1;
        }
        .LimitExceeded {
            status = 2;
        }
        .AllocationFailed {
            status = 3;
        }
    }
    release_stdout(move(output));
    release_byte_buffer(move(source));
    return status;
}
