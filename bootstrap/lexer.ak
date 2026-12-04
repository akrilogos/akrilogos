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
    if less_u32(byte, first) {
        return false;
    } else if less_u32(last, byte) {
        return false;
    } else {
        return true;
    }
}

fn next(offset: u32) -> u32 {
    return add_wrapping_u32(offset, 1u32);
}

fn ident_continue(byte: u32) -> bool {
    if eq_u32(byte, 95u32) {
        return true;
    } else {
        return is_ascii_alphanumeric(byte);
    }
}

fn ident_start(byte: u32) -> bool {
    if eq_u32(byte, 95u32) {
        return true;
    } else {
        return is_ascii_alphabetic(byte);
    }
}

fn scan_ident['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    loop {
        let byte = byte_at['src](source, pos);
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
        match get_byte['src](source, pos) {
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
        let byte = byte_at['src](source, pos);
        if eq_u32(byte, 10u32) {
            return pos;
        } else if eq_u32(byte, 13u32) {
            return pos;
        }
        pos = next(pos);
    }
    return pos;
}

fn scan_utf8_tail['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos = start;
    while between(byte_at['src](source, pos), 128u32, 191u32) {
        pos = next(pos);
    }
    return pos;
}
// Encodes up to five bytes from [a-z0-9_] in base 64. All digits are nonzero,
// so different words have different codes even when their lengths differ.
fn word_code['src](source: &'src ByteBuffer, start: u32, end: u32) -> u32 effects(foreign) {
    var pos = start;
    var code = 0u32;
    var count = 0u32;
    while less_u32(pos, end) {
        if eq_u32(count, 5u32) {
            return 0u32;
        }
        count = next(count);
        let byte = byte_at['src](source, pos);
        var value = 0u32;
        if between(byte, 97u32, 122u32) {
            // Subtract 96 to produce 1 through 26.
            value = add_wrapping_u32(byte, 4294967200u32);
        } else if is_ascii_digit(byte) {
            // Subtract 21 to produce 27 through 36.
            value = add_wrapping_u32(byte, 4294967275u32);
        } else if eq_u32(byte, 95u32) {
            value = 37u32;
        } else {
            return 0u32;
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
    let split = add_wrapping_u32(start, 5u32);
    if less_u32(split, start) {
        return false;
    }
    if less_u32(split, end) {
        let prefix = word_code['src](source, start, split);
        let suffix = word_code['src](source, split, end);
        // unsafe
        if eq_u32(prefix, 356069446u32) {
            return eq_u32(suffix, 5u32);
        }
        // extern
        if eq_u32(prefix, 90259794u32) {
            return eq_u32(suffix, 14u32);
        }
        // effects
        if eq_u32(prefix, 85483843u32) {
            return eq_u32(suffix, 1299u32);
        }
        // comptime
        if eq_u32(prefix, 54318100u32) {
            return eq_u32(suffix, 37701u32);
        }
        // continue
        if eq_u32(prefix, 54322441u32) {
            return eq_u32(suffix, 58693u32);
        }
        // return
        if eq_u32(prefix, 303383890u32) {
            return eq_u32(suffix, 14u32);
        }
        // region
        if eq_u32(prefix, 303329871u32) {
            return eq_u32(suffix, 14u32);
        }
        // borrow and borrow_mut share the first five bytes.
        if eq_u32(prefix, 37561487u32) {
            if eq_u32(suffix, 23u32) {
                return true;
            } else {
                return eq_u32(suffix, 395629908u32);
            }
        }
    }
    return false;
}

fn keyword['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code = word_code['src](source, start, end);
    // enum
    if eq_u32(code, 1369421u32) {
        return true;
    }
    // match
    if eq_u32(code, 218448072u32) {
        return true;
    }
    // pub
    if eq_u32(code, 66882u32) {
        return true;
    }
    // fn
    if eq_u32(code, 398u32) {
        return true;
    }
    // mod
    if eq_u32(code, 54212u32) {
        return true;
    }
    // use
    if eq_u32(code, 87237u32) {
        return true;
    }
    // crate
    if eq_u32(code, 55055621u32) {
        return true;
    }
    // from
    if eq_u32(code, 1647565u32) {
        return true;
    }
    // own
    if eq_u32(code, 62926u32) {
        return true;
    }
    // mut
    if eq_u32(code, 54612u32) {
        return true;
    }
    // unit
    if eq_u32(code, 5562964u32) {
        return true;
    }
    // let
    if eq_u32(code, 49492u32) {
        return true;
    }
    // var
    if eq_u32(code, 90194u32) {
        return true;
    }
    // if
    if eq_u32(code, 582u32) {
        return true;
    }
    // else
    if eq_u32(code, 1361093u32) {
        return true;
    }
    // loop
    if eq_u32(code, 3208144u32) {
        return true;
    }
    // while
    if eq_u32(code, 388010757u32) {
        return true;
    }
    // break
    if eq_u32(code, 38293579u32) {
        return true;
    }
    // copy
    if eq_u32(code, 848921u32) {
        return true;
    }
    // move
    if eq_u32(code, 3470725u32) {
        return true;
    }
    // true
    if eq_u32(code, 5317957u32) {
        return true;
    }
    // false
    if eq_u32(code, 100975813u32) {
        return true;
    }
    return long_keyword['src](source, start, end);
}

fn integer_suffix['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code = word_code['src](source, start, end);
    // u8
    if eq_u32(code, 1379u32) {
        return true;
    }
    // u16
    if eq_u32(code, 87841u32) {
        return true;
    }
    // u32
    if eq_u32(code, 87965u32) {
        return true;
    }
    // u64
    if eq_u32(code, 88159u32) {
        return true;
    }
    // usize
    return eq_u32(code, 357340805u32);
}

fn integer_kind['src](source: &'src ByteBuffer, first: u32, after: u32, suffix: u32, end: u32) -> u32 effects(foreign) {
    if eq_u32(first, 48u32) {
        if less_u32(after, suffix) {
            return 7u32;
        }
    }
    if integer_suffix['src](source, suffix, end) {
        return 3u32;
    } else {
        return 7u32;
    }
}

fn scan_number['src, 'out](source: &'src ByteBuffer, start: u32, negative: bool, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let after = next(start);
    let integer_end = scan_digits['src](source, after);
    var suffix = integer_end;
    var valid_float = true;
    if eq_u32(byte_at['src](source, suffix), 46u32) {
        let fraction = next(suffix);
        suffix = scan_digits['src](source, fraction);
        valid_float = less_u32(fraction, suffix);
    }
    let marker = byte_at['src](source, suffix);
    var has_exponent = eq_u32(marker, 101u32);
    if eq_u32(marker, 69u32) { has_exponent = true; }
    if has_exponent {
        var exponent = next(suffix);
        let sign = byte_at['src](source, exponent);
        if eq_u32(sign, 43u32) {
            exponent = next(exponent);
        } else {
            if eq_u32(sign, 45u32) { exponent = next(exponent); }
        }
        suffix = scan_digits['src](source, exponent);
        if eq_u32(suffix, exponent) { valid_float = false; }
    }
    let end = scan_ident['src](source, suffix);
    if valid_float {
        let code = word_code['src](source, suffix, end);
        // f32 and f64
        if eq_u32(code, 26525u32) { *kind_out = 11u32; return end; }
        if eq_u32(code, 26719u32) { *kind_out = 11u32; return end; }
    }
    *kind_out = 7u32;
    if negative {} else {
        if eq_u32(integer_end, suffix) {
            let first = byte_at['src](source, start);
            *kind_out = integer_kind['src](source, first, after, suffix, end);
        }
    }
    return end;
}

fn whitespace(byte: u32) -> bool {
    if eq_u32(byte, 32u32) {
        return true;
    }
    if eq_u32(byte, 9u32) {
        return true;
    }
    if eq_u32(byte, 10u32) {
        return true;
    }
    return eq_u32(byte, 13u32);
}

fn symbol(byte: u32) -> bool {
    // ( ) * , . : ; = & [ ] { }
    if between(byte, 40u32, 42u32) {
        return true;
    }
    if between(byte, 58u32, 59u32) {
        return true;
    }
    if eq_u32(byte, 44u32) {
        return true;
    }
    if eq_u32(byte, 46u32) {
        return true;
    }
    if eq_u32(byte, 61u32) {
        return true;
    }
    if eq_u32(byte, 38u32) {
        return true;
    }
    if eq_u32(byte, 91u32) {
        return true;
    }
    if eq_u32(byte, 93u32) {
        return true;
    }
    if eq_u32(byte, 123u32) {
        return true;
    }
    return eq_u32(byte, 125u32);
}

fn string_escape(byte: u32) -> bool {
    // Double quote, backslash, 0, n, r, t.
    if eq_u32(byte, 34u32) { return true; }
    if eq_u32(byte, 92u32) { return true; }
    if eq_u32(byte, 48u32) { return true; }
    if eq_u32(byte, 110u32) { return true; }
    if eq_u32(byte, 114u32) { return true; }
    return eq_u32(byte, 116u32);
}

fn scan_string['src, 'out](source: &'src ByteBuffer, start: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    var pos = start;
    var escaped = false;
    var valid = true;
    *kind_out = 7u32;
    loop {
        let byte = byte_at['src](source, pos);
        if eq_u32(byte, 256u32) { return pos; }
        if eq_u32(byte, 10u32) { return pos; }
        if eq_u32(byte, 13u32) { return pos; }
        pos = next(pos);
        if escaped {
            if string_escape(byte) {} else { valid = false; }
            escaped = false;
        } else {
            if eq_u32(byte, 34u32) {
                if valid { *kind_out = 10u32; }
                return pos;
            }
            escaped = eq_u32(byte, 92u32);
        }
    }
}

fn scan_token['src, 'out](source: &'src ByteBuffer, start: u32, length: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let byte = byte_at['src](source, start);
    let after = next(start);
    if ident_start(byte) {
        let end = scan_ident['src](source, after);
        if keyword['src](source, start, end) {
            *kind_out = 4u32;
        } else {
            *kind_out = 1u32;
        }
        return end;
    }
    if is_ascii_digit(byte) {
        return scan_number['src, 'out](source, start, false, move(kind_out));
    }
    let lookahead = byte_at['src](source, after);
    // //
    if eq_u32(byte, 47u32) {
        if eq_u32(lookahead, 47u32) {
            let end = scan_comment['src](source, next(after), length);
            *kind_out = 9u32;
            return end;
        }
    }
    // ->
    if eq_u32(byte, 45u32) {
        if eq_u32(lookahead, 62u32) {
            let end = next(after);
            *kind_out = 5u32;
            return end;
        }
        if is_ascii_digit(lookahead) {
            return scan_number['src, 'out](source, after, true, move(kind_out));
        }
    }
    // ::
    if eq_u32(byte, 58u32) {
        if eq_u32(lookahead, 58u32) {
            let end = next(after);
            *kind_out = 6u32;
            return end;
        }
    }
    // String literals and the "c" ABI marker.
    if eq_u32(byte, 34u32) {
        if eq_u32(lookahead, 99u32) {
            let quote = next(after);
            if eq_u32(byte_at['src](source, quote), 34u32) {
                let end = next(quote);
                *kind_out = 8u32;
                return end;
            }
        }
        return scan_string['src, 'out](source, after, move(kind_out));
    }
    // '
    if eq_u32(byte, 39u32) {
        if ident_start(lookahead) {
            let end = scan_ident['src](source, next(after));
            if keyword['src](source, after, end) {
                *kind_out = 7u32;
            } else {
                *kind_out = 2u32;
            }
            return end;
        }
    }
    if symbol(byte) {
        *kind_out = byte;
        return after;
    }
    let end = scan_utf8_tail['src](source, after);
    *kind_out = 7u32;
    return end;
}

fn emit_token['out](output: &'out Stdout, kind: u32, start: u32, end: u32) -> bool effects(block, foreign, io, nondeterministic) {
    if write_u32_to['out](output, kind) {} else {
        return false;
    }
    if write_byte_to['out](output, 32u32) {} else {
        return false;
    }
    if write_u32_to['out](output, start) {} else {
        return false;
    }
    if write_byte_to['out](output, 32u32) {} else {
        return false;
    }
    if write_u32_to['out](output, end) {} else {
        return false;
    }
    return write_byte_to['out](output, 10u32);
}

fn tokenize['src, 'out](source: &'src ByteBuffer, output: &'out Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    let length = byte_len['src](source);
    var pos = 0u32;
    var kind = 0u32;
    while less_u32(pos, length) {
        if whitespace(byte_at['src](source, pos)) {
            pos = next(pos);
            continue;
        }
        var end = 0u32;
        region 'kind {
            end = scan_token['src, 'kind](source, pos, length, borrow_mut['kind](kind));
        }
        if emit_token['out](output, kind, pos, end) {
            pos = end;
        } else {
            return false;
        }
    }
    if emit_token['out](output, 0u32, length, length) {
        return flush_output['out](output);
    } else {
        return false;
    }
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var source: own ByteBuffer = empty_byte_buffer();
    var result = ReadToEnd::Complete;
    region 'read {
        // Leave room for two bytes of lookahead in u32 offsets.
        result = read_to_end['read, 'read, 'read](borrow['read](input), borrow_mut['read](source), borrow['read](allocator), 4294967294u32);
    }
    release_stdin(move(input));
    release_allocator(move(allocator));
    var status = 0u32;
    match result {
        .Complete {
            region 'scan {
                if tokenize['scan, 'scan](borrow['scan](source), borrow['scan](output)) {} else {
                    status = 4u32;
                }
            }
        }
        .IoError {
            status = 1u32;
        }
        .LimitExceeded {
            status = 2u32;
        }
        .AllocationFailed {
            status = 3u32;
        }
    }
    release_stdout(move(output));
    release_byte_buffer(move(source));
    return status;
}
