#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn validates_counts_and_appends_utf8() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-unicode-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let source = r#"
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::io::ReadToEnd;
use std::io::WriteBytes;
use std::io::flush_output;
use std::io::read_to_end;
use std::io::release_stdin;
use std::io::release_stdout;
use std::io::write_output_bytes;
use std::num::eq_u32;
use std::num::wrapping_add_u32;
use std::num::wrapping_sub_u32;
use std::unicode::AppendUtf8;
use std::unicode::CountUtf8;
use std::unicode::NextUtf8;
use std::unicode::ValidateUtf8;
use std::unicode::append_utf8;
use std::unicode::utf8_count;
use std::unicode::utf8_next;
use std::unicode::utf8_validate;

fn inspect['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    let len: u32 = byte_len['b](buffer);
    match utf8_validate['b](buffer, len, 0u32) {
        .Valid {}
        .InvalidUtf8(index) { return 200u32; }
        .OutOfBounds { return 201u32; }
    }
    match utf8_count['b](buffer, len, 1u32) {
        .OutOfBounds {}
        .Count(size) { return 202u32; }
        .InvalidUtf8(index) { return 203u32; }
    }
    let count: u32 = wrapping_sub_u32(len, 1u32);
    match utf8_count['b](buffer, 1u32, count) {
        .Count(size) {
            match utf8_validate['b](buffer, 1u32, count) {
                .Valid { return size; }
                .InvalidUtf8(index) { return 204u32; }
                .OutOfBounds { return 205u32; }
            }
        }
        .InvalidUtf8(index) {
            match utf8_validate['b](buffer, 1u32, count) {
                .Valid { return 206u32; }
                .InvalidUtf8(other) {
                    if eq_u32(index, other) {
                        return wrapping_add_u32(index, 100u32);
                    } else { return 207u32; }
                }
                .OutOfBounds { return 208u32; }
            }
        }
        .OutOfBounds { return 209u32; }
    }
}

fn inspect_next['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    let end: u32 = byte_len['b](buffer);
    var cursor: u32 = 1u32;
    var count: u32 = 0u32;
    loop {
        let previous: u32 = cursor;
        var step: NextUtf8 = NextUtf8::End;
        region 'step {
            step = utf8_next['b, 'step](buffer, borrow_mut['step](cursor), end);
        }
        match step {
            .Codepoint(value) {}
            .End {
                if eq_u32(cursor, previous) { return count; } else { return 237u32; }
            }
            .InvalidUtf8(index) {
                if eq_u32(index, previous) {} else { return 220u32; }
                if eq_u32(cursor, previous) {
                    return wrapping_add_u32(index, 100u32);
                } else { return 238u32; }
            }
            .OutOfBounds { return 221u32; }
        }
        count = wrapping_add_u32(count, 1u32);
        if eq_u32(cursor, previous) { return 222u32; } else {}
    }
}

fn check_decoded['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    let end: u32 = byte_len['b](buffer);
    var cursor: u32 = 0u32;
    DECODE
    region 'end {
        match utf8_next['b, 'end](buffer, borrow_mut['end](cursor), end) {
            .Codepoint(value) { return 224u32; }
            .End {}
            .InvalidUtf8(index) { return 225u32; }
            .OutOfBounds { return 226u32; }
        }
    }
    region 'bounds {
        match utf8_next['b, 'bounds](buffer, borrow_mut['bounds](cursor), 4294967295u32) {
            .Codepoint(value) { return 227u32; }
            .End { return 228u32; }
            .InvalidUtf8(index) { return 229u32; }
            .OutOfBounds {}
        }
    }
    if eq_u32(cursor, end) { return 0u32; } else { return 230u32; }
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'read {
        match read_to_end['read, 'read, 'read](borrow['read](input), borrow_mut['read](buffer), borrow['read](allocator), 100u32) {
            .Complete {}
            .IoError { status = 210u32; }
            .LimitExceeded { status = 211u32; }
            .AllocationFailed { status = 212u32; }
        }
    }
    if eq_u32(status, 0u32) {
        region 'r {
            let bytes: &'r ByteBuffer = borrow['r](buffer);
            status = inspect['r](bytes);
            if eq_u32(inspect_next['r](bytes), status) {} else { status = 231u32; }
        }
    } else {}
    var encoded: own ByteBuffer = empty_byte_buffer();
    ENCODE
    region 'decode {
        let decoded: u32 = check_decoded['decode](borrow['decode](encoded));
        if eq_u32(decoded, 0u32) {} else { status = decoded; }
    }
    region 'write {
        let bytes: &'write ByteBuffer = borrow['write](encoded);
        let out: &'write Stdout = borrow['write](output);
        match write_output_bytes['write, 'write](out, bytes, 0u32, byte_len['write](bytes)) {
            .Complete {}
            .ShortWrite(count) { status = 217u32; }
            .OutOfBounds { status = 218u32; }
        }
        if flush_output['write](out) {} else { status = 219u32; }
    }
    release_byte_buffer(move(buffer));
    release_byte_buffer(move(encoded));
    release_allocator(move(allocator));
    release_stdin(move(input));
    release_stdout(move(output));
    return status;
}
"#;
    let points = [
        0,
        0x7f,
        0x80,
        0x7ff,
        0x800,
        0xd7ff,
        0xd800,
        0xdfff,
        0xe000,
        0xffff,
        0x10000,
        0x10ffff,
        0x110000,
        u32::MAX,
    ];
    let mut encode = String::new();
    let mut expected_bytes = String::new();
    for point in points {
        use std::fmt::Write as _;
        let (complete, invalid) = match char::from_u32(point) {
            Some(character) => {
                expected_bytes.push(character);
                ("", "status = 214u32;")
            }
            None => ("status = 213u32;", ""),
        };
        writeln!(
            encode,
            "region 'encode {{
                match append_utf8['encode, 'encode](borrow_mut['encode](encoded), borrow['encode](allocator), {point}u32) {{
                    .Complete {{ {complete} }}
                    .InvalidCodepoint {{ {invalid} }}
                    .LimitExceeded {{ status = 215u32; }}
                    .AllocationFailed {{ status = 216u32; }}
                }}
            }}"
        )
        .unwrap();
    }
    let mut decode = String::new();
    let mut offset = 0;
    for character in expected_bytes.chars() {
        use std::fmt::Write as _;
        let point = u32::from(character);
        offset += character.len_utf8();
        writeln!(
            decode,
            "region 'step {{
                match utf8_next['b, 'step](buffer, borrow_mut['step](cursor), end) {{
                    .Codepoint(value) {{
                        if eq_u32(value, {point}u32) {{}} else {{ return 232u32; }}
                    }}
                    .End {{ return 233u32; }}
                    .InvalidUtf8(index) {{ return 234u32; }}
                    .OutOfBounds {{ return 235u32; }}
                }}
            }}
            if eq_u32(cursor, {offset}u32) {{}} else {{ return 236u32; }}"
        )
        .unwrap();
    }
    fs::write(
        directory.join("main.ak"),
        source.replace("ENCODE", &encode).replace("DECODE", &decode),
    )
    .unwrap();
    for flags in [&[][..], &["--release"][..]] {
        let built = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&directory)
            .arg("build")
            .args(flags)
            .args(["main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        for input in [
            &b"x"[..],
            "xAé水🦀\0".as_bytes(),
            &[b'x', 0x80],
            &[b'x', 0xc0, 0xaf],
            &[b'x', 0xe0, 0x80, 0x80],
            &[b'x', 0xed, 0xa0, 0x80],
            &[b'x', 0xf4, 0x90, 0x80, 0x80],
            &[b'x', 0xc2, b' '],
            &[b'x', b'A', 0xe2, 0x82],
        ] {
            let expected = match str::from_utf8(&input[1..]) {
                Ok(value) => value.chars().count(),
                Err(error) => 101 + error.valid_up_to(),
            };
            let mut program = Command::new(directory.join("program"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            program.stdin.take().unwrap().write_all(input).unwrap();
            let output = program.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(expected as i32), "{input:?}");
            assert_eq!(output.stdout, expected_bytes.as_bytes(), "{input:?}");
        }
    }
    fs::remove_dir_all(directory).unwrap();
}
