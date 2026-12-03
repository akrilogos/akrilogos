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
    let len: u32 = byte_len['b](copy(buffer));
    match utf8_validate['b](copy(buffer), copy(len), 0u32) {
        ValidateUtf8::Valid {}
        ValidateUtf8::InvalidUtf8(index) { return 200u32; }
        ValidateUtf8::OutOfBounds { return 201u32; }
    }
    match utf8_count['b](copy(buffer), copy(len), 1u32) {
        CountUtf8::OutOfBounds {}
        CountUtf8::Count(size) { return 202u32; }
        CountUtf8::InvalidUtf8(index) { return 203u32; }
    }
    let count: u32 = wrapping_sub_u32(copy(len), 1u32);
    match utf8_count['b](copy(buffer), 1u32, copy(count)) {
        CountUtf8::Count(size) {
            match utf8_validate['b](copy(buffer), 1u32, copy(count)) {
                ValidateUtf8::Valid { return copy(size); }
                ValidateUtf8::InvalidUtf8(index) { return 204u32; }
                ValidateUtf8::OutOfBounds { return 205u32; }
            }
        }
        CountUtf8::InvalidUtf8(index) {
            match utf8_validate['b](copy(buffer), 1u32, copy(count)) {
                ValidateUtf8::Valid { return 206u32; }
                ValidateUtf8::InvalidUtf8(other) {
                    if eq_u32(copy(index), copy(other)) {
                        return wrapping_add_u32(copy(index), 100u32);
                    } else { return 207u32; }
                }
                ValidateUtf8::OutOfBounds { return 208u32; }
            }
        }
        CountUtf8::OutOfBounds { return 209u32; }
    }
}

fn inspect_next['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    let end: u32 = byte_len['b](copy(buffer));
    var cursor: u32 = 1u32;
    var count: u32 = 0u32;
    loop {
        let previous: u32 = copy(cursor);
        var step: NextUtf8 = NextUtf8::End;
        region 'step {
            step = utf8_next['b, 'step](copy(buffer), borrow_mut['step](cursor), copy(end));
        }
        match copy(step) {
            NextUtf8::Codepoint(value) {}
            NextUtf8::End {
                if eq_u32(copy(cursor), copy(previous)) { return copy(count); } else { return 237u32; }
            }
            NextUtf8::InvalidUtf8(index) {
                if eq_u32(copy(index), copy(previous)) {} else { return 220u32; }
                if eq_u32(copy(cursor), copy(previous)) {
                    return wrapping_add_u32(copy(index), 100u32);
                } else { return 238u32; }
            }
            NextUtf8::OutOfBounds { return 221u32; }
        }
        count = wrapping_add_u32(copy(count), 1u32);
        if eq_u32(copy(cursor), copy(previous)) { return 222u32; } else {}
    }
}

fn check_decoded['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    let end: u32 = byte_len['b](copy(buffer));
    var cursor: u32 = 0u32;
    DECODE
    region 'end {
        match utf8_next['b, 'end](copy(buffer), borrow_mut['end](cursor), copy(end)) {
            NextUtf8::Codepoint(value) { return 224u32; }
            NextUtf8::End {}
            NextUtf8::InvalidUtf8(index) { return 225u32; }
            NextUtf8::OutOfBounds { return 226u32; }
        }
    }
    region 'bounds {
        match utf8_next['b, 'bounds](copy(buffer), borrow_mut['bounds](cursor), 4294967295u32) {
            NextUtf8::Codepoint(value) { return 227u32; }
            NextUtf8::End { return 228u32; }
            NextUtf8::InvalidUtf8(index) { return 229u32; }
            NextUtf8::OutOfBounds {}
        }
    }
    if eq_u32(copy(cursor), copy(end)) { return 0u32; } else { return 230u32; }
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'read {
        match read_to_end['read, 'read, 'read](borrow['read](input), borrow_mut['read](buffer), borrow['read](allocator), 100u32) {
            ReadToEnd::Complete {}
            ReadToEnd::IoError { status = 210u32; }
            ReadToEnd::LimitExceeded { status = 211u32; }
            ReadToEnd::AllocationFailed { status = 212u32; }
        }
    }
    if eq_u32(copy(status), 0u32) {
        region 'r {
            let bytes: &'r ByteBuffer = borrow['r](buffer);
            status = inspect['r](copy(bytes));
            if eq_u32(inspect_next['r](copy(bytes)), copy(status)) {} else { status = 231u32; }
        }
    } else {}
    var encoded: own ByteBuffer = empty_byte_buffer();
    ENCODE
    region 'decode {
        let decoded: u32 = check_decoded['decode](borrow['decode](encoded));
        if eq_u32(copy(decoded), 0u32) {} else { status = copy(decoded); }
    }
    region 'write {
        let bytes: &'write ByteBuffer = borrow['write](encoded);
        let out: &'write Stdout = borrow['write](output);
        match write_output_bytes['write, 'write](copy(out), copy(bytes), 0u32, byte_len['write](copy(bytes))) {
            WriteBytes::Complete {}
            WriteBytes::ShortWrite(count) { status = 217u32; }
            WriteBytes::OutOfBounds { status = 218u32; }
        }
        if flush_output['write](copy(out)) {} else { status = 219u32; }
    }
    release_byte_buffer(move(buffer));
    release_byte_buffer(move(encoded));
    release_allocator(move(allocator));
    release_stdin(move(input));
    release_stdout(move(output));
    return copy(status);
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
                    AppendUtf8::Complete {{ {complete} }}
                    AppendUtf8::InvalidCodepoint {{ {invalid} }}
                    AppendUtf8::LimitExceeded {{ status = 215u32; }}
                    AppendUtf8::AllocationFailed {{ status = 216u32; }}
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
                match utf8_next['b, 'step](copy(buffer), borrow_mut['step](cursor), copy(end)) {{
                    NextUtf8::Codepoint(value) {{
                        if eq_u32(copy(value), {point}u32) {{}} else {{ return 232u32; }}
                    }}
                    NextUtf8::End {{ return 233u32; }}
                    NextUtf8::InvalidUtf8(index) {{ return 234u32; }}
                    NextUtf8::OutOfBounds {{ return 235u32; }}
                }}
            }}
            if eq_u32(copy(cursor), {offset}u32) {{}} else {{ return 236u32; }}"
        )
        .unwrap();
    }
    fs::write(
        directory.join("main.ak"),
        source.replace("ENCODE", &encode).replace("DECODE", &decode),
    )
    .unwrap();
    for flags in [&[][..], &["--release"][..]] {
        let built = Command::new(env!("CARGO_BIN_EXE_akrilogos"))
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
