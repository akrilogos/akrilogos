use std::bytes::append_str;
use std::bytes::byte_len;
use std::bytes::byte_at;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::fs::create_dir_all;
use std::fs::path_exists;
use std::fs::path_metadata;
use std::fs::copy_file;
use std::fs::rename_path;
use std::fs::empty_directory;
use std::fs::open_directory;
use std::fs::next_directory;
use std::fs::close_directory;
use std::fs::remove_file;
use std::fs::remove_dir;
use std::fs::empty_file;
use std::fs::close_file;
use std::fs::open_read_write;
use std::fs::open_append_read;
use std::fs::read_file_bytes;
use std::fs::write_file_bytes;
use std::fs::flush_file;
use std::fs::sync_file;
use std::fs::truncate_file;
use std::fs::seek_file_to;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let a = system_allocator();
    var source = empty_byte_buffer();
    var dir = empty_byte_buffer();
    var dest = empty_byte_buffer();
    var work = empty_byte_buffer();
    var data = empty_byte_buffer();
    var status = 0;
    let s = append_str(borrow_mut(source), borrow(a), "input.bin");
    let d = append_str(borrow_mut(dir), borrow(a), "work/目录");
    let p = append_str(borrow_mut(dest), borrow(a), "work/目录/test");
    let w = append_str(borrow_mut(work), borrow(a), "work");
    if !(create_dir_all(borrow(dir)) is .Complete) { status = 1; }
    if !(create_dir_all(borrow(dir)) is .Complete) { status = 2; }
    if !(path_metadata(borrow(dir)) is .Directory) { status = 3; }
    if !(copy_file(borrow(source), borrow(source)) is .SameFile) { status = 4; }
    if !(copy_file(borrow(source), borrow(dest)) is .Complete) { status = 5; }
    if !(path_metadata(borrow(dest)) is .File) { status = 6; }

    var entries = empty_directory();
    if !(open_directory(borrow_mut(entries), borrow(dir)) is .Complete) { status = 7; }
    if !(open_directory(borrow_mut(entries), borrow(dir)) is .AlreadyOpen) { status = 8; }
    if !(next_directory(borrow_mut(entries), borrow_mut(data), borrow(a)) is .Complete) { status = 9; }
    if !eq_u32(byte_len(borrow(data)), 4) or !eq_u32(byte_at(borrow(data), 0), 116) { status = 10; }
    if !(next_directory(borrow_mut(entries), borrow_mut(data), borrow(a)) is .End) { status = 11; }
    if !(close_directory(move(entries)) is .Complete) { status = 12; }

    // Read ahead, then overwrite at the logical position. Truncation must
    // discard stale input and keep the cursor where it was.
    var file = empty_file();
    if !(open_read_write(borrow_mut(file), borrow(dest)) is .Opened) { status = 13; }
    if !(read_file_bytes(borrow_mut(file), borrow_mut(data), borrow(a), 1) is .Complete) { status = 14; }
    if !(write_file_bytes(borrow_mut(file), borrow(data), 0, 4) is .Complete) { status = 15; }
    if !(sync_file(borrow_mut(file)) is .Complete) { status = 16; }
    if !(seek_file_to(borrow_mut(file), 0) is .Complete) { status = 17; }
    if !(read_file_bytes(borrow_mut(file), borrow_mut(data), borrow(a), 1) is .Complete) { status = 18; }
    if !(truncate_file(borrow_mut(file), 5) is .Complete) { status = 19; }
    if !(read_file_bytes(borrow_mut(file), borrow_mut(data), borrow(a), 7) is .Eof) { status = 20; }
    if !eq_u32(byte_len(borrow(data)), 10) { status = 21; }
    if !close_file(move(file)) { status = 22; }

    var append = empty_file();
    if !(open_append_read(borrow_mut(append), borrow(dest)) is .Opened) { status = 23; }
    if !(seek_file_to(borrow_mut(append), 0) is .Complete) { status = 24; }
    if !(write_file_bytes(borrow_mut(append), borrow(data), 1, 2) is .Complete) { status = 25; }
    if !flush_file(borrow_mut(append)) { status = 26; }
    if !close_file(move(append)) { status = 26; }
    var renamed = empty_byte_buffer();
    let out = append_str(borrow_mut(renamed), borrow(a), "renamed.bin");
    if !(rename_path(borrow(dest), borrow(renamed)) is .Complete) { status = 27; }
    if path_exists(borrow(dest)) or !path_exists(borrow(renamed)) { status = 28; }
    if !(remove_file(borrow(dest)) is .NotFound) { status = 29; }
    if !(remove_dir(borrow(dir)) is .Complete) { status = 30; }
    if !(remove_dir(borrow(work)) is .Complete) { status = 31; }
    release_byte_buffer(move(renamed));
    release_byte_buffer(move(data));
    release_byte_buffer(move(work));
    release_byte_buffer(move(dest));
    release_byte_buffer(move(dir));
    release_byte_buffer(move(source));
    release_allocator(move(a));
    return status;
}
