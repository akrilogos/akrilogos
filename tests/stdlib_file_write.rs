#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn creates_truncates_and_flushes_writable_files() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-file-write-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        r#"
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::fs::OpenFile;
use std::fs::WriteFileBytes;
use std::fs::close_file;
use std::fs::empty_file;
use std::fs::flush_file;
use std::fs::open_read;
use std::fs::open_write;
use std::fs::read_file_bytes;
use std::fs::write_file_bytes;
use std::io::ReadBytes;
use std::io::read_bytes_from;
use std::io::release_stdin;
use std::num::eq_u32;

fn check_file['p, 'a](path: &'p ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var file: own File = empty_file();
    var status: u32 = 0u32;
    region 'f {
        match write_file_bytes['f, 'p](borrow_mut['f](file), copy(path), 0u32, 0u32) {
            WriteFileBytes::NotWritable {}
            WriteFileBytes::Complete { status = 1u32; }
            WriteFileBytes::ShortWrite(count) { status = 1u32; }
            WriteFileBytes::OutOfBounds { status = 1u32; }
        }
    }
    region 'f {
        match open_write['f, 'p](borrow_mut['f](file), copy(path)) {
            OpenFile::Opened {}
            OpenFile::AlreadyOpen { status = 2u32; }
            OpenFile::InvalidPath { status = 2u32; }
            OpenFile::NotFound { status = 2u32; }
            OpenFile::PermissionDenied { status = 2u32; }
            OpenFile::AllocationFailed { status = 2u32; }
            OpenFile::IoError { status = 2u32; }
        }
    }
    if eq_u32(copy(status), 0u32) {} else {
        if close_file(move(file)) {} else {}
        return copy(status);
    }

    var scratch: own ByteBuffer = empty_byte_buffer();
    region 'f {
        match read_file_bytes['f, 'f, 'a](borrow_mut['f](file), borrow_mut['f](scratch), copy(allocator), 0u32) {
            ReadBytes::IoError {}
            ReadBytes::Complete { status = 3u32; }
            ReadBytes::Eof { status = 3u32; }
            ReadBytes::LimitExceeded { status = 3u32; }
            ReadBytes::AllocationFailed { status = 3u32; }
        }
    }
    region 'f {
        match write_file_bytes['f, 'p](borrow_mut['f](file), copy(path), 1u32, 4294967295u32) {
            WriteFileBytes::OutOfBounds {}
            WriteFileBytes::Complete { status = 4u32; }
            WriteFileBytes::ShortWrite(count) { status = 4u32; }
            WriteFileBytes::NotWritable { status = 4u32; }
        }
    }
    region 'f {
        match write_file_bytes['f, 'p](borrow_mut['f](file), copy(path), 1u32, 2u32) {
            WriteFileBytes::Complete {}
            WriteFileBytes::ShortWrite(count) { status = 5u32; }
            WriteFileBytes::OutOfBounds { status = 5u32; }
            WriteFileBytes::NotWritable { status = 5u32; }
        }
    }
    region 'f {
        match open_write['f, 'p](borrow_mut['f](file), copy(path)) {
            OpenFile::AlreadyOpen {}
            OpenFile::Opened { status = 6u32; }
            OpenFile::InvalidPath { status = 6u32; }
            OpenFile::NotFound { status = 6u32; }
            OpenFile::PermissionDenied { status = 6u32; }
            OpenFile::AllocationFailed { status = 6u32; }
            OpenFile::IoError { status = 6u32; }
        }
    }
    region 'f {
        if flush_file['f](borrow_mut['f](file)) {} else { status = 7u32; }
    }
    release_byte_buffer(move(scratch));
    if close_file(move(file)) {} else {
        if eq_u32(copy(status), 0u32) { status = 8u32; } else {}
    }
    if eq_u32(copy(status), 0u32) {} else { return copy(status); }

    var reader: own File = empty_file();
    region 'r {
        match open_read['r, 'p](borrow_mut['r](reader), copy(path)) {
            OpenFile::Opened {}
            OpenFile::AlreadyOpen { status = 9u32; }
            OpenFile::InvalidPath { status = 9u32; }
            OpenFile::NotFound { status = 9u32; }
            OpenFile::PermissionDenied { status = 9u32; }
            OpenFile::AllocationFailed { status = 9u32; }
            OpenFile::IoError { status = 9u32; }
        }
    }
    region 'r {
        match write_file_bytes['r, 'p](borrow_mut['r](reader), copy(path), 0u32, 0u32) {
            WriteFileBytes::NotWritable {}
            WriteFileBytes::Complete { status = 10u32; }
            WriteFileBytes::ShortWrite(count) { status = 10u32; }
            WriteFileBytes::OutOfBounds { status = 10u32; }
        }
    }
    region 'r {
        if flush_file['r](borrow_mut['r](reader)) { status = 11u32; } else {}
    }
    if close_file(move(reader)) {} else { status = 12u32; }
    return copy(status);
}

fn main(input: own Stdin) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var path: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'r {
        match read_bytes_from['r, 'r, 'r](borrow['r](input), borrow_mut['r](path), borrow['r](allocator), 64u32) {
            ReadBytes::Eof {}
            ReadBytes::Complete { status = 13u32; }
            ReadBytes::IoError { status = 13u32; }
            ReadBytes::LimitExceeded { status = 13u32; }
            ReadBytes::AllocationFailed { status = 13u32; }
        }
    }
    region 'r {
    }
    region 'r {
        if eq_u32(copy(status), 0u32) {
            status = check_file['r, 'r](borrow['r](path), borrow['r](allocator));
        } else {}
    }
    release_byte_buffer(move(path));
    release_allocator(move(allocator));
    release_stdin(move(input));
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

    for (path, expected) in [
        (b"output".as_slice(), 0),
        (b"output", 0),
        (b"/dev/full", 7),
        (b"output\0", 2),
    ] {
        let mut child = Command::new(directory.join("program"))
            .current_dir(&directory)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(path).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(expected), "{path:?}");
        if expected == 0 {
            assert_eq!(fs::read(directory.join("output")).unwrap(), b"ut");
            fs::write(
                directory.join("output"),
                b"old contents that must be truncated",
            )
            .unwrap();
        }
    }
    fs::remove_dir_all(directory).unwrap();
}
