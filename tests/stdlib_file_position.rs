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
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::fs::FilePosition;
use std::fs::close_file;
use std::fs::empty_file;
use std::fs::file_position;
use std::fs::open_read;
use std::fs::open_write;
use std::fs::read_file_bytes;
use std::fs::seek_file_from_end;
use std::fs::seek_file_to;
use std::fs::write_file_bytes;
use std::num::eq_u32;
use std::num::eq_u64;

fn positioned_at(result: FilePosition, offset: u64) -> bool {
    match result {
        .Offset(actual) { return eq_u64(actual, offset); }
        .NotOpen { return false; }
        .NotSeekable { return false; }
        .OutOfRange { return false; }
        .IoError { return false; }
    }
}

fn check_write['p, 'b](path: &'p ByteBuffer, data: &'b ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var file: own File = empty_file();
    var status: u32 = 0u32;
    if !(file_position(borrow_mut(file)) is .NotOpen) { status = 10u32; }
    if !(seek_file_to(borrow_mut(file), 0u64) is .NotOpen) { status = 11u32; }
    if !(open_write(borrow_mut(file), path) is .Opened) { status = 12u32; }
    if !(write_file_bytes(borrow_mut(file), data, 0u32, 4u32) is .Complete) { status = 13u32; }
    if !positioned_at(file_position(borrow_mut(file)), 4u64) { status = 14u32; }
    if !(seek_file_to(borrow_mut(file), 1u64) is .Complete) { status = 15u32; }
    if !(write_file_bytes(borrow_mut(file), data, 4u32, 1u32) is .Complete) { status = 16u32; }
    if !positioned_at(file_position(borrow_mut(file)), 2u64) { status = 17u32; }
    if !close_file(move(file)) { status = 18u32; }
    return status;
}

fn check_read['p, 'a](path: &'p ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var file: own File = empty_file();
    var data: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    if !(open_read(borrow_mut(file), path) is .Opened) { status = 20u32; }
    if !(read_file_bytes(borrow_mut(file), borrow_mut(data), allocator, 7u32) is .Eof) { status = 21u32; }
    if !positioned_at(file_position(borrow_mut(file)), 4u64) { status = 22u32; }
    if !(seek_file_to(borrow_mut(file), 4294967300u64) is .Complete) { status = 23u32; }
    if !positioned_at(file_position(borrow_mut(file)), 4294967300u64) { status = 24u32; }
    if !(seek_file_from_end(borrow_mut(file), 3u64) is .Complete) { status = 25u32; }
    if !(seek_file_to(borrow_mut(file), 18446744073709551615u64) is .OutOfRange) { status = 26u32; }
    if !(seek_file_from_end(borrow_mut(file), 5u64) is .OutOfRange) { status = 27u32; }
    if !positioned_at(file_position(borrow_mut(file)), 1u64) { status = 28u32; }
    clear_bytes(borrow_mut(data));
    if !(read_file_bytes(borrow_mut(file), borrow_mut(data), allocator, 1u32) is .Complete) { status = 29u32; }
    if !eq_u32(byte_at(borrow(data), 0u32), 88u32) { status = 30u32; }
    if !positioned_at(file_position(borrow_mut(file)), 2u64) { status = 31u32; }
    release_byte_buffer(move(data));
    if !close_file(move(file)) { status = 32u32; }
    return status;
}

fn check_pipe['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var pipe: own File = empty_file();
    var status: u32 = 0u32;
    if !(open_read(borrow_mut(pipe), path) is .Opened) { status = 40u32; }
    if !(seek_file_to(borrow_mut(pipe), 0u64) is .NotSeekable) { status = 41u32; }
    if !(file_position(borrow_mut(pipe)) is .NotSeekable) { status = 42u32; }
    if !close_file(move(pipe)) { status = 43u32; }
    return status;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var path: own ByteBuffer = empty_byte_buffer();
    var data: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    if !(append_str(borrow_mut(path), borrow(allocator), "data") is .Complete) { status = 1u32; }
    if !(append_str(borrow_mut(data), borrow(allocator), "abcdX") is .Complete) { status = 2u32; }
    if eq_u32(status, 0u32) { status = check_write(borrow(path), borrow(data)); }
    if eq_u32(status, 0u32) { status = check_read(borrow(path), borrow(allocator)); }
    clear_bytes(borrow_mut(path));
    if eq_u32(status, 0u32) and !(append_str(borrow_mut(path), borrow(allocator), "pipe") is .Complete) {
        status = 3u32;
    }
    if eq_u32(status, 0u32) { status = check_pipe(borrow(path)); }
    release_byte_buffer(move(data));
    release_byte_buffer(move(path));
    release_allocator(move(allocator));
    return status;
}
"#,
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
