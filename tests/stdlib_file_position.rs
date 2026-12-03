#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{fs, process::Command};

#[test]
fn seeks_buffered_files_and_rejects_pipe_seeks() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-file-position-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    assert!(Command::new("mkfifo")
        .current_dir(&directory)
        .arg("pipe")
        .status()
        .unwrap()
        .success());
    let _pipe = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(directory.join("pipe"))
        .unwrap();
    fs::write(
        directory.join("main.ak"),
        r#"
use std::bytes::AppendBytes;
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::fs::FilePosition;
use std::fs::OpenFile;
use std::fs::SeekFile;
use std::fs::WriteFileBytes;
use std::fs::close_file;
use std::fs::empty_file;
use std::fs::file_position;
use std::fs::open_read;
use std::fs::open_write;
use std::fs::read_file_bytes;
use std::fs::seek_file_from_end;
use std::fs::seek_file_to;
use std::fs::write_file_bytes;
use std::io::ReadBytes;
use std::num::eq_u32;
use std::num::eq_u64;

fn positioned_at(result: FilePosition, offset: u64) -> bool {
    match copy(result) {
        FilePosition::Offset(actual) { return eq_u64(copy(actual), copy(offset)); }
        FilePosition::NotOpen { return false; }
        FilePosition::NotSeekable { return false; }
        FilePosition::OutOfRange { return false; }
        FilePosition::IoError { return false; }
    }
}

fn seek_status(result: SeekFile) -> u32 {
    match copy(result) {
        SeekFile::Complete { return 0u32; }
        SeekFile::NotOpen { return 1u32; }
        SeekFile::NotSeekable { return 2u32; }
        SeekFile::OutOfRange { return 3u32; }
        SeekFile::IoError { return 4u32; }
    }
}

fn file_opened(result: OpenFile) -> bool {
    match copy(result) {
        OpenFile::Opened { return true; }
        OpenFile::AlreadyOpen { return false; }
        OpenFile::InvalidPath { return false; }
        OpenFile::NotFound { return false; }
        OpenFile::PermissionDenied { return false; }
        OpenFile::AllocationFailed { return false; }
        OpenFile::IoError { return false; }
    }
}

fn write_complete(result: WriteFileBytes) -> bool {
    match copy(result) {
        WriteFileBytes::Complete { return true; }
        WriteFileBytes::ShortWrite(count) { return false; }
        WriteFileBytes::OutOfBounds { return false; }
        WriteFileBytes::NotWritable { return false; }
    }
}

fn read_status(result: ReadBytes) -> u32 {
    match copy(result) {
        ReadBytes::Complete { return 0u32; }
        ReadBytes::Eof { return 1u32; }
        ReadBytes::IoError { return 2u32; }
        ReadBytes::LimitExceeded { return 3u32; }
        ReadBytes::AllocationFailed { return 4u32; }
    }
}

fn check_write['p, 'b](path: &'p ByteBuffer, data: &'b ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var file: own File = empty_file();
    var status: u32 = 0u32;
    region 'f {
        match file_position['f](borrow_mut['f](file)) {
            FilePosition::NotOpen {}
            FilePosition::Offset(offset) { status = 10u32; }
            FilePosition::NotSeekable { status = 10u32; }
            FilePosition::OutOfRange { status = 10u32; }
            FilePosition::IoError { status = 10u32; }
        }
    }
    region 'f { if eq_u32(seek_status(seek_file_to['f](borrow_mut['f](file), 0u64)), 1u32) {} else { status = 11u32; } }
    region 'f { if file_opened(open_write['f, 'p](borrow_mut['f](file), copy(path))) {} else { status = 12u32; } }
    region 'f { if write_complete(write_file_bytes['f, 'b](borrow_mut['f](file), copy(data), 0u32, 4u32)) {} else { status = 13u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 4u64) {} else { status = 14u32; } }
    region 'f { if eq_u32(seek_status(seek_file_to['f](borrow_mut['f](file), 1u64)), 0u32) {} else { status = 15u32; } }
    region 'f { if write_complete(write_file_bytes['f, 'b](borrow_mut['f](file), copy(data), 4u32, 1u32)) {} else { status = 16u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 2u64) {} else { status = 17u32; } }
    if close_file(move(file)) {} else { status = 18u32; }
    return copy(status);
}

fn check_read['p, 'a](path: &'p ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var file: own File = empty_file();
    var data: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'f { if file_opened(open_read['f, 'p](borrow_mut['f](file), copy(path))) {} else { status = 20u32; } }
    region 'f { if eq_u32(read_status(read_file_bytes['f, 'f, 'a](borrow_mut['f](file), borrow_mut['f](data), copy(allocator), 7u32)), 1u32) {} else { status = 21u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 4u64) {} else { status = 22u32; } }
    region 'f { if eq_u32(seek_status(seek_file_to['f](borrow_mut['f](file), 4294967300u64)), 0u32) {} else { status = 23u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 4294967300u64) {} else { status = 24u32; } }
    region 'f { if eq_u32(seek_status(seek_file_from_end['f](borrow_mut['f](file), 3u64)), 0u32) {} else { status = 25u32; } }
    region 'f { if eq_u32(seek_status(seek_file_to['f](borrow_mut['f](file), 18446744073709551615u64)), 3u32) {} else { status = 26u32; } }
    region 'f { if eq_u32(seek_status(seek_file_from_end['f](borrow_mut['f](file), 5u64)), 3u32) {} else { status = 27u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 1u64) {} else { status = 28u32; } }
    region 'f { clear_bytes['f](borrow_mut['f](data)); }
    region 'f { if eq_u32(read_status(read_file_bytes['f, 'f, 'a](borrow_mut['f](file), borrow_mut['f](data), copy(allocator), 1u32)), 0u32) {} else { status = 29u32; } }
    region 'f { if eq_u32(byte_at['f](borrow['f](data), 0u32), 88u32) {} else { status = 30u32; } }
    region 'f { if positioned_at(file_position['f](borrow_mut['f](file)), 2u64) {} else { status = 31u32; } }
    release_byte_buffer(move(data));
    if close_file(move(file)) {} else { status = 32u32; }
    return copy(status);
}

fn check_pipe['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var pipe: own File = empty_file();
    var status: u32 = 0u32;
    region 'f { if file_opened(open_read['f, 'p](borrow_mut['f](pipe), copy(path))) {} else { status = 40u32; } }
    region 'f { if eq_u32(seek_status(seek_file_to['f](borrow_mut['f](pipe), 0u64)), 2u32) {} else { status = 41u32; } }
    region 'f {
        match file_position['f](borrow_mut['f](pipe)) {
            FilePosition::NotSeekable {}
            FilePosition::Offset(offset) { status = 42u32; }
            FilePosition::NotOpen { status = 42u32; }
            FilePosition::OutOfRange { status = 42u32; }
            FilePosition::IoError { status = 42u32; }
        }
    }
    if close_file(move(pipe)) {} else { status = 43u32; }
    return copy(status);
}

fn append['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, text: Str) -> bool effects(allocate, foreign) {
    match append_str['b, 'a](move(buffer), copy(allocator), copy(text)) {
        AppendBytes::Complete { return true; }
        AppendBytes::OutOfBounds { return false; }
        AppendBytes::LimitExceeded { return false; }
        AppendBytes::AllocationFailed { return false; }
    }
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var path: own ByteBuffer = empty_byte_buffer();
    var data: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'b {
        if append['b, 'b](borrow_mut['b](path), borrow['b](allocator), "data") {} else { status = 1u32; }
        if append['b, 'b](borrow_mut['b](data), borrow['b](allocator), "abcdX") {} else { status = 2u32; }
    }
    region 'b {
        if eq_u32(copy(status), 0u32) { status = check_write['b, 'b](borrow['b](path), borrow['b](data)); } else {}
        if eq_u32(copy(status), 0u32) { status = check_read['b, 'b](borrow['b](path), borrow['b](allocator)); } else {}
    }
    region 'b { clear_bytes['b](borrow_mut['b](path)); }
    region 'b {
        if eq_u32(copy(status), 0u32) {
            if append['b, 'b](borrow_mut['b](path), borrow['b](allocator), "pipe") {} else { status = 3u32; }
        } else {}
    }
    region 'b {
        if eq_u32(copy(status), 0u32) { status = check_pipe['b](borrow['b](path)); } else {}
    }
    release_byte_buffer(move(data));
    release_byte_buffer(move(path));
    release_allocator(move(allocator));
    return copy(status);
}
"#,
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
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let status = Command::new(directory.join("program"))
            .current_dir(&directory)
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
        assert_eq!(fs::read(directory.join("data")).unwrap(), b"aXcd");
    }
    fs::remove_dir_all(directory).unwrap();
}
