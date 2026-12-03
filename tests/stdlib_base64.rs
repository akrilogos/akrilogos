#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn encodes_and_strictly_decodes_base64_ranges() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-base64-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        r#"
use std::base64::Base64Result;
use std::base64::decode;
use std::base64::encode;
use std::bytes::append_byte;
use std::bytes::byte_at;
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
use std::num::wrapping_sub_u32;

fn transform['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer) -> Base64Result effects(allocate, foreign) {
    let length: u32 = byte_len['s](copy(source));
    let operation: u32 = byte_at['s](copy(source), 0u32);
    let count: u32 = wrapping_sub_u32(copy(length), 2u32);
    if eq_u32(copy(operation), 45u32) {
        return decode['d, 'a, 's](move(destination), copy(allocator), copy(source), 1u32, copy(count));
    } else {}
    if eq_u32(copy(operation), 33u32) {
        return encode['d, 'a, 's](move(destination), copy(allocator), copy(source), 1u32, copy(length));
    } else {
        return encode['d, 'a, 's](move(destination), copy(allocator), copy(source), 1u32, copy(count));
    }
}

fn main(input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var destination: own ByteBuffer = empty_byte_buffer();
    var source: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'load {
        match read_to_end['load, 'load, 'load](borrow['load](input), borrow_mut['load](source), borrow['load](allocator), 8192u32) {
            ReadToEnd::Complete {}
            ReadToEnd::IoError { status = 10u32; }
            ReadToEnd::AllocationFailed { status = 11u32; }
            ReadToEnd::LimitExceeded { status = 12u32; }
        }
    }
    region 'prefix {
        if append_byte['prefix, 'prefix](borrow_mut['prefix](destination), borrow['prefix](allocator), 58u32) {} else { status = 13u32; }
    }
    if eq_u32(copy(status), 0u32) {
        region 'transform {
            match transform['transform, 'transform, 'transform](borrow_mut['transform](destination), borrow['transform](allocator), borrow['transform](source)) {
                Base64Result::Complete {}
                Base64Result::OutOfBounds { status = 1u32; }
                Base64Result::InvalidEncoding { status = 2u32; }
                Base64Result::LimitExceeded { status = 3u32; }
                Base64Result::AllocationFailed { status = 4u32; }
            }
        }
        region 'write {
            let buffer: &'write ByteBuffer = borrow['write](destination);
            let stream: &'write Stdout = borrow['write](output);
            match write_output_bytes['write, 'write](copy(stream), copy(buffer), 0u32, byte_len['write](copy(buffer))) {
                WriteBytes::Complete {}
                WriteBytes::ShortWrite(count) { status = 14u32; }
                WriteBytes::OutOfBounds { status = 15u32; }
            }
            if flush_output['write](copy(stream)) {} else { status = 16u32; }
        }
    } else {}
    release_stdin(move(input));
    release_stdout(move(output));
    release_byte_buffer(move(source));
    release_byte_buffer(move(destination));
    release_allocator(move(allocator));
    return copy(status);
}
"#,
    )
    .unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_akrilogos"))
        .current_dir(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = |program: &str, operation: u8, input: &[u8], expected_code, expected_bytes: &[u8]| {
        let mut child = Command::new(directory.join(program))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stream = child.stdin.take().unwrap();
        stream.write_all(&[operation]).unwrap();
        stream.write_all(input).unwrap();
        stream.write_all(b"*").unwrap();
        drop(stream);
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(expected_code), "{input:?}");
        assert_eq!(result.stdout, [b":".as_slice(), expected_bytes].concat());
    };
    let vectors: &[(&[u8], &[u8])] = &[
        (b"", b""),
        (b"f", b"Zg=="),
        (b"fo", b"Zm8="),
        (b"foo", b"Zm9v"),
        (b"foob", b"Zm9vYg=="),
        (b"fooba", b"Zm9vYmE="),
        (b"foobar", b"Zm9vYmFy"),
        (b"\x00\xff\x80\xfb\xff", b"AP+A+/8="),
    ];
    for (raw, encoded) in vectors {
        run("program", b'+', raw, 0, encoded);
        run("program", b'-', encoded, 0, raw);
    }
    for invalid in [
        b"Zg".as_slice(),
        b"AB==",
        b"AAB=",
        b"Zg=Z",
        b"A===",
        b"Zg==AAAA",
        b"AAAAZ\n==",
        b"AA-A",
        b"AA_A",
        b"Zm9v\x00m8=",
    ] {
        run("program", b'-', invalid, 2, b"");
    }
    run("program", b'!', b"x", 1, b"");

    let emitted = Command::new(env!("CARGO_BIN_EXE_akrilogos"))
        .current_dir(&directory)
        .args(["build", "--emit-llvm", "main.ak", "-o", "program.ll"])
        .output()
        .unwrap();
    assert!(emitted.status.success(), "{emitted:?}");
    fs::write(
        directory.join("allocator.c"),
        r#"
#include <stdlib.h>
void *__real_realloc(void *pointer, size_t size);
void *__wrap_realloc(void *pointer, size_t size) {
    if (pointer != NULL && size > 5000) {
        return NULL;
    }
    return __real_realloc(pointer, size);
}
"#,
    )
    .unwrap();
    let linked = Command::new("clang")
        .current_dir(&directory)
        .args(["-Wno-override-module", "program.ll", "allocator.c"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("stdlib/io.c"))
        .args(["-Wl,--wrap=realloc", "-o", "program-fail-alloc"])
        .output()
        .unwrap();
    assert!(linked.status.success(), "{linked:?}");
    let input = vec![b'f'; 3501];
    run("program", b'+', &input, 0, &b"ZmZm".repeat(1167));
    run("program-fail-alloc", b'+', &input, 4, b"");
    fs::remove_dir_all(directory).unwrap();
}
