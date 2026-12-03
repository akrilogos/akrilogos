use std::ascii::is_ascii_alphabetic;
use std::ascii::is_ascii_alphanumeric;
use std::ascii::is_ascii_digit;
use std::bytes::byte_at;
use std::bytes::ByteAt;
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
    if less_u32(copy(byte), copy(first)) {
        return false;
    } else {
        if less_u32(copy(last), copy(byte)) {
            return false;
        } else {
            return true;
        }
    }
}

fn next(offset: u32) -> u32 {
    return add_wrapping_u32(copy(offset), 1u32);
}

fn ident_continue(byte: u32) -> bool {
    if eq_u32(copy(byte), 95u32) {
        return true;
    } else {
        return is_ascii_alphanumeric(copy(byte));
    }
}

fn ident_start(byte: u32) -> bool {
    if eq_u32(copy(byte), 95u32) {
        return true;
    } else {
        return is_ascii_alphabetic(copy(byte));
    }
}

fn scan_ident['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    loop {
        let byte: u32 = byte_at['src](copy(source), copy(pos));
        if ident_continue(copy(byte)) {
            pos = next(copy(pos));
            continue;
        } else {}
        if is_ascii_digit(copy(byte)) {
            pos = next(copy(pos));
            continue;
        } else {}
        return copy(pos);
    }
}

fn scan_digits['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    loop {
        match get_byte['src](copy(source), copy(pos)) {
            ByteAt::Byte(byte) {
                if is_ascii_digit(copy(byte)) {
                    pos = next(copy(pos));
                } else {
                    return copy(pos);
                }
            }
            ByteAt::OutOfBounds {
                return copy(pos);
            }
        }
    }
}

fn scan_comment['src](source: &'src ByteBuffer, start: u32, length: u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    loop {
        if less_u32(copy(pos), copy(length)) {
            let byte: u32 = byte_at['src](copy(source), copy(pos));
            if eq_u32(copy(byte), 10u32) {
                return copy(pos);
            } else {}
            if eq_u32(copy(byte), 13u32) {
                return copy(pos);
            } else {}
            pos = next(copy(pos));
        } else {
            return copy(pos);
        }
    }
}

fn scan_utf8_tail['src](source: &'src ByteBuffer, start: u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    loop {
        if between(byte_at['src](copy(source), copy(pos)), 128u32, 191u32) {
            pos = next(copy(pos));
        } else {
            return copy(pos);
        }
    }
}
// Encodes up to five bytes from [a-z0-9_] in base 64. All digits are nonzero,
// so different words have different codes even when their lengths differ.
fn word_code['src](source: &'src ByteBuffer, start: u32, end: u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    var code: u32 = 0u32;
    var count: u32 = 0u32;
    loop {
        if less_u32(copy(pos), copy(end)) {
            if eq_u32(copy(count), 5u32) {
                return 0u32;
            } else {}
            count = next(copy(count));
            let byte: u32 = byte_at['src](copy(source), copy(pos));
            var value: u32 = 0u32;
            if between(copy(byte), 97u32, 122u32) {
                // Subtract 96 to produce 1 through 26.
                value = add_wrapping_u32(copy(byte), 4294967200u32);
            } else {
                if is_ascii_digit(copy(byte)) {
                    // Subtract 21 to produce 27 through 36.
                    value = add_wrapping_u32(copy(byte), 4294967275u32);
                } else {
                    if eq_u32(copy(byte), 95u32) {
                        value = 37u32;
                    } else {
                        return 0u32;
                    }
                }
            }
            let twice: u32 = add_wrapping_u32(copy(code), copy(code));
            let four: u32 = add_wrapping_u32(copy(twice), copy(twice));
            let eight: u32 = add_wrapping_u32(copy(four), copy(four));
            let sixteen: u32 = add_wrapping_u32(copy(eight), copy(eight));
            let thirty_two: u32 = add_wrapping_u32(copy(sixteen), copy(sixteen));
            let sixty_four: u32 = add_wrapping_u32(copy(thirty_two), copy(thirty_two));
            code = add_wrapping_u32(copy(sixty_four), copy(value));
            pos = next(copy(pos));
        } else {
            return copy(code);
        }
    }
}

fn long_keyword['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let split: u32 = add_wrapping_u32(copy(start), 5u32);
    if less_u32(copy(split), copy(start)) {
        return false;
    } else {}
    if less_u32(copy(split), copy(end)) {
        let prefix: u32 = word_code['src](copy(source), copy(start), copy(split));
        let suffix: u32 = word_code['src](copy(source), copy(split), copy(end));
        // extern
        if eq_u32(copy(prefix), 90259794u32) {
            return eq_u32(copy(suffix), 14u32);
        } else {}
        // effects
        if eq_u32(copy(prefix), 85483843u32) {
            return eq_u32(copy(suffix), 1299u32);
        } else {}
        // comptime
        if eq_u32(copy(prefix), 54318100u32) {
            return eq_u32(copy(suffix), 37701u32);
        } else {}
        // continue
        if eq_u32(copy(prefix), 54322441u32) {
            return eq_u32(copy(suffix), 58693u32);
        } else {}
        // return
        if eq_u32(copy(prefix), 303383890u32) {
            return eq_u32(copy(suffix), 14u32);
        } else {}
        // region
        if eq_u32(copy(prefix), 303329871u32) {
            return eq_u32(copy(suffix), 14u32);
        } else {}
        // borrow and borrow_mut share the first five bytes.
        if eq_u32(copy(prefix), 37561487u32) {
            if eq_u32(copy(suffix), 23u32) {
                return true;
            } else {
                return eq_u32(copy(suffix), 395629908u32);
            }
        } else {}
    } else {}
    return false;
}

fn keyword['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code: u32 = word_code['src](copy(source), copy(start), copy(end));
    // enum
    if eq_u32(copy(code), 1369421u32) {
        return true;
    } else {}
    // match
    if eq_u32(copy(code), 218448072u32) {
        return true;
    } else {}
    // pub
    if eq_u32(copy(code), 66882u32) {
        return true;
    } else {}
    // fn
    if eq_u32(copy(code), 398u32) {
        return true;
    } else {}
    // mod
    if eq_u32(copy(code), 54212u32) {
        return true;
    } else {}
    // use
    if eq_u32(copy(code), 87237u32) {
        return true;
    } else {}
    // crate
    if eq_u32(copy(code), 55055621u32) {
        return true;
    } else {}
    // from
    if eq_u32(copy(code), 1647565u32) {
        return true;
    } else {}
    // own
    if eq_u32(copy(code), 62926u32) {
        return true;
    } else {}
    // mut
    if eq_u32(copy(code), 54612u32) {
        return true;
    } else {}
    // unit
    if eq_u32(copy(code), 5562964u32) {
        return true;
    } else {}
    // let
    if eq_u32(copy(code), 49492u32) {
        return true;
    } else {}
    // var
    if eq_u32(copy(code), 90194u32) {
        return true;
    } else {}
    // if
    if eq_u32(copy(code), 582u32) {
        return true;
    } else {}
    // else
    if eq_u32(copy(code), 1361093u32) {
        return true;
    } else {}
    // loop
    if eq_u32(copy(code), 3208144u32) {
        return true;
    } else {}
    // break
    if eq_u32(copy(code), 38293579u32) {
        return true;
    } else {}
    // copy
    if eq_u32(copy(code), 848921u32) {
        return true;
    } else {}
    // move
    if eq_u32(copy(code), 3470725u32) {
        return true;
    } else {}
    // true
    if eq_u32(copy(code), 5317957u32) {
        return true;
    } else {}
    // false
    if eq_u32(copy(code), 100975813u32) {
        return true;
    } else {}
    return long_keyword['src](copy(source), copy(start), copy(end));
}

fn integer_suffix['src](source: &'src ByteBuffer, start: u32, end: u32) -> bool effects(foreign) {
    let code: u32 = word_code['src](copy(source), copy(start), copy(end));
    // u8
    if eq_u32(copy(code), 1379u32) {
        return true;
    } else {}
    // u16
    if eq_u32(copy(code), 87841u32) {
        return true;
    } else {}
    // u32
    if eq_u32(copy(code), 87965u32) {
        return true;
    } else {}
    // u64
    if eq_u32(copy(code), 88159u32) {
        return true;
    } else {}
    // usize
    return eq_u32(copy(code), 357340805u32);
}

fn integer_kind['src](source: &'src ByteBuffer, first: u32, after: u32, suffix: u32, end: u32) -> u32 effects(foreign) {
    if eq_u32(copy(first), 48u32) {
        if less_u32(copy(after), copy(suffix)) {
            return 7u32;
        } else {}
    } else {}
    if integer_suffix['src](copy(source), copy(suffix), copy(end)) {
        return 3u32;
    } else {
        return 7u32;
    }
}

fn scan_number['src, 'out](source: &'src ByteBuffer, start: u32, negative: bool, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let after: u32 = next(copy(start));
    let integer_end: u32 = scan_digits['src](copy(source), copy(after));
    var suffix: u32 = copy(integer_end);
    var valid_float: bool = true;
    if eq_u32(byte_at['src](copy(source), copy(suffix)), 46u32) {
        let fraction: u32 = next(copy(suffix));
        suffix = scan_digits['src](copy(source), copy(fraction));
        valid_float = less_u32(copy(fraction), copy(suffix));
    } else {}
    let marker: u32 = byte_at['src](copy(source), copy(suffix));
    var has_exponent: bool = eq_u32(copy(marker), 101u32);
    if eq_u32(copy(marker), 69u32) { has_exponent = true; } else {}
    if copy(has_exponent) {
        var exponent: u32 = next(copy(suffix));
        let sign: u32 = byte_at['src](copy(source), copy(exponent));
        if eq_u32(copy(sign), 43u32) {
            exponent = next(copy(exponent));
        } else {
            if eq_u32(copy(sign), 45u32) { exponent = next(copy(exponent)); } else {}
        }
        suffix = scan_digits['src](copy(source), copy(exponent));
        if eq_u32(copy(suffix), copy(exponent)) { valid_float = false; } else {}
    } else {}
    let end: u32 = scan_ident['src](copy(source), copy(suffix));
    if copy(valid_float) {
        let code: u32 = word_code['src](copy(source), copy(suffix), copy(end));
        // f32 and f64
        if eq_u32(copy(code), 26525u32) { *kind_out = 11u32; return copy(end); } else {}
        if eq_u32(copy(code), 26719u32) { *kind_out = 11u32; return copy(end); } else {}
    } else {}
    *kind_out = 7u32;
    if copy(negative) {} else {
        if eq_u32(copy(integer_end), copy(suffix)) {
            let first: u32 = byte_at['src](copy(source), copy(start));
            *kind_out = integer_kind['src](copy(source), copy(first), copy(after), copy(suffix), copy(end));
        } else {}
    }
    return copy(end);
}

fn whitespace(byte: u32) -> bool {
    if eq_u32(copy(byte), 32u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 9u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 10u32) {
        return true;
    } else {}
    return eq_u32(copy(byte), 13u32);
}

fn symbol(byte: u32) -> bool {
    // ( ) * , : ; = & [ ] { }
    if between(copy(byte), 40u32, 42u32) {
        return true;
    } else {}
    if between(copy(byte), 58u32, 59u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 44u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 61u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 38u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 91u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 93u32) {
        return true;
    } else {}
    if eq_u32(copy(byte), 123u32) {
        return true;
    } else {}
    return eq_u32(copy(byte), 125u32);
}

fn string_escape(byte: u32) -> bool {
    // Double quote, backslash, 0, n, r, t.
    if eq_u32(copy(byte), 34u32) { return true; } else {}
    if eq_u32(copy(byte), 92u32) { return true; } else {}
    if eq_u32(copy(byte), 48u32) { return true; } else {}
    if eq_u32(copy(byte), 110u32) { return true; } else {}
    if eq_u32(copy(byte), 114u32) { return true; } else {}
    return eq_u32(copy(byte), 116u32);
}

fn scan_string['src, 'out](source: &'src ByteBuffer, start: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    var pos: u32 = copy(start);
    var escaped: bool = false;
    var valid: bool = true;
    *kind_out = 7u32;
    loop {
        let byte: u32 = byte_at['src](copy(source), copy(pos));
        if eq_u32(copy(byte), 256u32) { return copy(pos); } else {}
        if eq_u32(copy(byte), 10u32) { return copy(pos); } else {}
        if eq_u32(copy(byte), 13u32) { return copy(pos); } else {}
        pos = next(copy(pos));
        if copy(escaped) {
            if string_escape(copy(byte)) {} else { valid = false; }
            escaped = false;
        } else {
            if eq_u32(copy(byte), 34u32) {
                if copy(valid) { *kind_out = 10u32; } else {}
                return copy(pos);
            } else {}
            escaped = eq_u32(copy(byte), 92u32);
        }
    }
}

fn scan_token['src, 'out](source: &'src ByteBuffer, start: u32, length: u32, kind_out: &'out mut u32) -> u32 effects(foreign) {
    let byte: u32 = byte_at['src](copy(source), copy(start));
    let after: u32 = next(copy(start));
    if ident_start(copy(byte)) {
        let end: u32 = scan_ident['src](copy(source), copy(after));
        if keyword['src](copy(source), copy(start), copy(end)) {
            *kind_out = 4u32;
        } else {
            *kind_out = 1u32;
        }
        return copy(end);
    } else {}
    if is_ascii_digit(copy(byte)) {
        return scan_number['src, 'out](copy(source), copy(start), false, move(kind_out));
    } else {}
    let lookahead: u32 = byte_at['src](copy(source), copy(after));
    // //
    if eq_u32(copy(byte), 47u32) {
        if eq_u32(copy(lookahead), 47u32) {
            let end: u32 = scan_comment['src](copy(source), next(copy(after)), copy(length));
            *kind_out = 9u32;
            return copy(end);
        } else {}
    } else {}
    // ->
    if eq_u32(copy(byte), 45u32) {
        if eq_u32(copy(lookahead), 62u32) {
            let end: u32 = next(copy(after));
            *kind_out = 5u32;
            return copy(end);
        } else {}
        if is_ascii_digit(copy(lookahead)) {
            return scan_number['src, 'out](copy(source), copy(after), true, move(kind_out));
        } else {}
    } else {}
    // ::
    if eq_u32(copy(byte), 58u32) {
        if eq_u32(copy(lookahead), 58u32) {
            let end: u32 = next(copy(after));
            *kind_out = 6u32;
            return copy(end);
        } else {}
    } else {}
    // String literals and the "c" ABI marker.
    if eq_u32(copy(byte), 34u32) {
        if eq_u32(copy(lookahead), 99u32) {
            let quote: u32 = next(copy(after));
            if eq_u32(byte_at['src](copy(source), copy(quote)), 34u32) {
                let end: u32 = next(copy(quote));
                *kind_out = 8u32;
                return copy(end);
            } else {}
        } else {}
        return scan_string['src, 'out](copy(source), copy(after), move(kind_out));
    } else {}
    // '
    if eq_u32(copy(byte), 39u32) {
        if ident_start(copy(lookahead)) {
            let end: u32 = scan_ident['src](copy(source), next(copy(after)));
            if keyword['src](copy(source), copy(after), copy(end)) {
                *kind_out = 7u32;
            } else {
                *kind_out = 2u32;
            }
            return copy(end);
        } else {}
    } else {}
    if symbol(copy(byte)) {
        *kind_out = copy(byte);
        return copy(after);
    } else {}
    let end: u32 = scan_utf8_tail['src](copy(source), copy(after));
    *kind_out = 7u32;
    return copy(end);
}

fn emit_token['out](output: &'out Stdout, kind: u32, start: u32, end: u32) -> bool effects(block, foreign, io, nondeterministic) {
    if write_u32_to['out](copy(output), copy(kind)) {} else {
        return false;
    }
    if write_byte_to['out](copy(output), 32u32) {} else {
        return false;
    }
    if write_u32_to['out](copy(output), copy(start)) {} else {
        return false;
    }
    if write_byte_to['out](copy(output), 32u32) {} else {
        return false;
    }
    if write_u32_to['out](copy(output), copy(end)) {} else {
        return false;
    }
    return write_byte_to['out](copy(output), 10u32);
}

fn tokenize['src, 'out](source: &'src ByteBuffer, output: &'out Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    let length: u32 = byte_len['src](copy(source));
    var pos: u32 = 0u32;
    var kind: u32 = 0u32;
    loop {
        if less_u32(copy(pos), copy(length)) {} else {
            if emit_token['out](copy(output), 0u32, copy(length), copy(length)) {
                return flush_output['out](copy(output));
            } else {
                return false;
            }
        }
        if whitespace(byte_at['src](copy(source), copy(pos))) {
            pos = next(copy(pos));
            continue;
        } else {}
        var end: u32 = 0u32;
        region 'kind {
            end = scan_token['src, 'kind](copy(source), copy(pos), copy(length), borrow_mut['kind](kind));
        }
        if emit_token['out](copy(output), copy(kind), copy(pos), copy(end)) {
            pos = copy(end);
        } else {
            return false;
        }
    }
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var source: own ByteBuffer = empty_byte_buffer();
    var result: ReadToEnd = ReadToEnd::Complete;
    region 'read {
        // Leave room for two bytes of lookahead in u32 offsets.
        result = read_to_end['read, 'read, 'read](borrow['read](input), borrow_mut['read](source), borrow['read](allocator), 4294967294u32);
    }
    release_stdin(move(input));
    release_allocator(move(allocator));
    var status: u32 = 0u32;
    match copy(result) {
        ReadToEnd::Complete {
            region 'scan {
                if tokenize['scan, 'scan](borrow['scan](source), borrow['scan](output)) {} else {
                    status = 4u32;
                }
            }
        }
        ReadToEnd::IoError {
            status = 1u32;
        }
        ReadToEnd::LimitExceeded {
            status = 2u32;
        }
        ReadToEnd::AllocationFailed {
            status = 3u32;
        }
    }
    release_stdout(move(output));
    release_byte_buffer(move(source));
    return copy(status);
}
