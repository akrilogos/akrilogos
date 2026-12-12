use std::_buffer::address;
use std::_buffer::allocation;
use std::_buffer::data;
use std::_buffer::length;
use std::_buffer::path_name;
use std::_buffer::release_name;
use std::_buffer::reserve;
use std::_buffer::set_length;
use std::_buffer::slot;
use std::_fs::os_dir_close;
use std::_fs::os_dir_next;
use std::_fs::os_dir_open;
use std::_fs::os_fstat;
use std::_fs::os_mkdir;
use std::_fs::os_remove;
use std::_fs::os_rename;
use std::_fs::os_stat;
use std::_fs::os_windows;
use std::_os::os_close;
use std::_os::os_map;
use std::_os::os_open_mode;
use std::_os::os_read;
use std::_os::os_sync;
use std::_os::os_truncate;
use std::_os::os_unmap;
use std::_os::os_write;
use std::_raw::at;
use std::_raw::error_number;
use std::_raw::failed;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::get8;
use std::_raw::low;
use std::_raw::move_bytes;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::put8;
use std::_raw::raw_stack;
use std::_stream::align_file;
use std::_stream::close_stream;
use std::_stream::descriptor;
use std::_stream::file_flush;
use std::_stream::file_read;
use std::_stream::file_write;
use std::_stream::open_stream;
use std::_stream::position;
use std::_stream::seek;
use std::_stream::writable;
use std::_stream::writing;
use std::io::ReadBytes;
use std::io::ReadToEnd;

extern "builtin" fn raw_own_directory(value: u64) -> own Directory;
extern "builtin" fn raw_addr_directory['d](directory: &'d mut Directory) -> u64;
extern "builtin" fn raw_addr_owned_directory(directory: own Directory) -> u64;
extern "builtin" fn raw_timestamp(seconds: u64, nanos: u64) -> f64;

fn kind(info: u64) -> u32 {
    return primitive_and_u32(get32(info), 0xf000);
}

fn mkdir_missing(name: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let status = os_mkdir(name);
    if !primitive_eq_u32(error_number(status), 17) { return fs_error(status); }
    let info = unsafe { raw_stack(48) };
    let result = os_stat(name, true, info);
    if failed(result) { return fs_error(result); }
    if primitive_eq_u32(kind(info), 0x4000) { return FsResult::Complete; }
    return FsResult::NotDirectory;
}

fn separator(byte: u32) -> bool {
    return primitive_eq_u32(byte, 47) or (os_windows() and primitive_eq_u32(byte, 92));
}

fn mkdir_parents(name: u64, size: u32) -> FsResult effects(block, foreign, io, nondeterministic) {
    var i = 1;
    if os_windows() and primitive_lt_u32(1, size) {
        if primitive_eq_u32(get8(at(name, 1)), 58) {
            i = 2;
            if separator(get8(at(name, i))) { i = 3; }
        } else {
            // Skip the server and share of a UNC path.
            if separator(get8(name)) and separator(get8(at(name, 1))) {
                i = 2;
                var parts = 0;
                while primitive_lt_u32(i, size) and primitive_lt_u32(parts, 2) {
                    if separator(get8(at(name, i))) { parts = primitive_add_u32(parts, 1); }
                    i = primitive_add_u32(i, 1);
                }
            }
        }
    }
    while primitive_lt_u32(i, size) {
        let p = at(name, i);
        let byte = get8(p);
        if separator(byte) and !separator(get8(at(name, primitive_sub_u32(i, 1)))) {
            put8(p, 0);
            let result = mkdir_missing(name);
            put8(p, byte);
            if !(result is .Complete) { return result; }
        }
        i = primitive_add_u32(i, 1);
    }
    return mkdir_missing(name);
}

fn transfer(input: u64, output: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let bytes = unsafe { raw_stack(2048) };
    loop {
        let n = os_read(input, bytes, 2048);
        if primitive_eq_u64(n, 0) { return FsResult::Complete; }
        if failed(n) {
            if primitive_eq_u32(error_number(n), 4) { continue; }
            return fs_error(n);
        }
        var offset = 0;
        while primitive_lt_u32(offset, low(n)) {
            let sent = os_write(output, at(bytes, offset), primitive_sub_u32(low(n), offset));
            if primitive_eq_u64(sent, 0) { return FsResult::IoError; }
            if failed(sent) {
                if primitive_eq_u32(error_number(sent), 4) { continue; }
                return fs_error(sent);
            }
            offset = primitive_add_u32(offset, low(sent));
        }
    }
}

fn copy_contents(input: u64, output: u64, src: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let dst = unsafe { raw_stack(48) };
    let stat = os_fstat(output, dst);
    if failed(stat) { return fs_error(stat); }
    // Compare device and inode before truncation, including hard-link aliases.
    if primitive_eq_u64(get64(at(src, 32)), get64(at(dst, 32))) and primitive_eq_u64(get64(at(src, 40)), get64(at(dst, 40))) {
        return FsResult::SameFile;
    }
    if !primitive_eq_u32(kind(dst), 0x8000) { return FsResult::IoError; }
    let truncated = os_truncate(output, 0);
    if failed(truncated) { return fs_error(truncated); }
    return transfer(input, output);
}

fn copy_to(input: u64, name: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let info = unsafe { raw_stack(48) };
    let stat = os_fstat(input, info);
    if failed(stat) { return fs_error(stat); }
    if primitive_eq_u32(kind(info), 0x4000) { return FsResult::IsDirectory; }
    if !primitive_eq_u32(kind(info), 0x8000) { return FsResult::IoError; }
    let output = os_open_mode(name, 0x841, primitive_and_u32(get32(info), 0o777));
    if failed(output) { return fs_error(output); }
    let status = copy_contents(input, output, info);
    let closed = os_close(output);
    if status is .Complete { return fs_error(closed); }
    return status;
}

fn copy_paths(source: u64, dest: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let input = os_open_mode(source, 0x800, 0);
    if failed(input) { return fs_error(input); }
    let status = copy_to(input, dest);
    let ignored = os_close(input);
    return status;
}

fn two_paths(source: u64, dest: u64, copy: bool) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let src = path_name(source);
    if failed(src) { return fs_error(src); }
    let dst = path_name(dest);
    if failed(dst) {
        release_name(source, src);
        return fs_error(dst);
    }
    var result = FsResult::Complete;
    if copy { result = copy_paths(src, dst); } else { result = fs_error(os_rename(src, dst)); }
    release_name(source, src);
    release_name(dest, dst);
    return result;
}

extern "builtin" fn raw_own_file(value: u64) -> own File;
extern "builtin" fn raw_addr_file['f](file: &'f mut File) -> u64;
extern "builtin" fn raw_addr_owned_file(file: own File) -> u64;

fn handle['f](file: &'f mut File) -> u64 {
    return get64(unsafe { raw_addr_file(move(file)) });
}

fn open['f, 'p](file: &'f mut File, path: &'p ByteBuffer, flags: u32) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    let status = open_stream(unsafe { raw_addr_file(move(file)) }, address(path), 0, flags);
    if primitive_eq_u32(status, 0) { return OpenFile::Opened; }
    if primitive_eq_u32(status, 6) { return OpenFile::AlreadyOpen; }
    if primitive_eq_u32(status, 7) { return OpenFile::InvalidPath; }
    if primitive_eq_u32(status, 8) { return OpenFile::NotFound; }
    if primitive_eq_u32(status, 9) { return OpenFile::PermissionDenied; }
    if primitive_eq_u32(status, 4) { return OpenFile::AllocationFailed; }
    return OpenFile::IoError;
}

fn seek_status(result: u64) -> SeekFile {
    if !failed(result) { return SeekFile::Complete; }
    let error = error_number(result);
    if primitive_eq_u32(error, 29) { return SeekFile::NotSeekable; }
    if primitive_eq_u32(error, 22) or primitive_eq_u32(error, 75) { return SeekFile::OutOfRange; }
    return SeekFile::IoError;
}

fn seek_to(stream: u64, distance: u64, backward: bool) -> SeekFile effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return SeekFile::NotOpen; }
    if primitive_lt_u64(0x7fff_ffff_ffff_ffff, distance) { return SeekFile::OutOfRange; }
    if backward { return seek_status(seek(stream, primitive_sub_u64(0, distance), 2)); }
    return seek_status(seek(stream, distance, 0));
}

fn fs_error(result: u64) -> FsResult {
    if !failed(result) { return FsResult::Complete; }
    let error = error_number(result);
    if primitive_eq_u32(error, 2) { return FsResult::NotFound; }
    if primitive_eq_u32(error, 13) or primitive_eq_u32(error, 1) { return FsResult::PermissionDenied; }
    if primitive_eq_u32(error, 17) { return FsResult::AlreadyExists; }
    if primitive_eq_u32(error, 20) { return FsResult::NotDirectory; }
    if primitive_eq_u32(error, 21) { return FsResult::IsDirectory; }
    if primitive_eq_u32(error, 39) { return FsResult::DirectoryNotEmpty; }
    if primitive_eq_u32(error, 22) or primitive_eq_u32(error, 36) or primitive_eq_u32(error, 40) { return FsResult::InvalidPath; }
    if primitive_eq_u32(error, 28) or primitive_eq_u32(error, 122) { return FsResult::NoSpace; }
    if primitive_eq_u32(error, 30) { return FsResult::ReadOnly; }
    if primitive_eq_u32(error, 18) { return FsResult::CrossDevice; }
    if primitive_eq_u32(error, 75) or primitive_eq_u32(error, 27) { return FsResult::OutOfRange; }
    if primitive_eq_u32(error, 12) { return FsResult::AllocationFailed; }
    return FsResult::IoError;
}

fn flush_error(status: u32) -> FsResult {
    if primitive_eq_u32(status, 13) { return FsResult::NoSpace; }
    if primitive_eq_u32(status, 4) { return FsResult::AllocationFailed; }
    if primitive_eq_u32(status, 9) { return FsResult::PermissionDenied; }
    return FsResult::IoError;
}

pub enum OpenFile {
    Opened, AlreadyOpen, InvalidPath, NotFound, PermissionDenied, AllocationFailed, IoError
}

pub enum WriteFileBytes { Complete, ShortWrite(u32), OutOfBounds, NotWritable }
pub enum SeekFile { Complete, NotOpen, NotSeekable, OutOfRange, IoError }
pub enum FilePosition { Offset(u64), NotOpen, NotSeekable, OutOfRange, IoError }

pub fn empty_file() -> own File effects(foreign) {
    return unsafe { raw_own_file(0) };
}

pub fn open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open(move(file), path, 0);
}

pub fn open_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open(move(file), path, 0x241);
}

pub fn close_file(file: own File) -> bool effects(block, foreign, io, nondeterministic, release) {
    let stream = unsafe { raw_addr_owned_file(move(file)) };
    return primitive_eq_u32(close_stream(stream, writing(stream)), 0);
}

pub fn write_file_bytes['f, 'b](file: &'f mut File, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteFileBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = file_write(handle(move(file)), address(buffer), offset, count, borrow_mut(written));
    if primitive_eq_u32(status, 0) {
        return WriteFileBytes::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return WriteFileBytes::ShortWrite(written);
    }
    if primitive_eq_u32(status, 2) {
        return WriteFileBytes::OutOfBounds;
    }
    return WriteFileBytes::NotWritable;
}

pub fn flush_file['f](file: &'f mut File) -> bool effects(block, foreign, io, nondeterministic) {
    let stream = handle(move(file));
    return writable(stream) and primitive_eq_u32(file_flush(stream), 0);
}

pub fn seek_file_to['f](file: &'f mut File, offset: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_to(handle(move(file)), offset, false);
}

pub fn seek_file_from_end['f](file: &'f mut File, distance: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_to(handle(move(file)), distance, true);
}

pub fn file_position['f](file: &'f mut File) -> FilePosition effects(block, foreign, io, nondeterministic) {
    let stream = handle(move(file));
    if primitive_eq_u64(stream, 0) { return FilePosition::NotOpen; }
    let offset = position(stream);
    match seek_status(offset) {
        .Complete { return FilePosition::Offset(offset); }
        .NotOpen { return FilePosition::NotOpen; }
        .NotSeekable { return FilePosition::NotSeekable; }
        .OutOfRange { return FilePosition::OutOfRange; }
        .IoError { return FilePosition::IoError; }
    }
}

pub fn read_file_bytes['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status = file_read(handle(move(file)), slot(move(buffer)), allocation(allocator), 256, count);
    if primitive_eq_u32(status, 0) {
        return ReadBytes::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return ReadBytes::IoError;
    }
    if primitive_eq_u32(status, 2) {
        return ReadBytes::LimitExceeded;
    }
    if primitive_eq_u32(status, 3) {
        return ReadBytes::AllocationFailed;
    }
    return ReadBytes::Eof;
}

pub fn read_file_to_end['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd effects(allocate, block, foreign, io, nondeterministic) {
    let status = file_read(handle(move(file)), slot(move(buffer)), allocation(allocator), 257, limit);
    if primitive_eq_u32(status, 0) {
        return ReadToEnd::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return ReadToEnd::IoError;
    }
    if primitive_eq_u32(status, 2) {
        return ReadToEnd::LimitExceeded;
    }
    return ReadToEnd::AllocationFailed;
}

pub fn open_append['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open(move(file), path, 0x441);
}

pub fn open_read_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open(move(file), path, 2);
}

pub fn open_append_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open(move(file), path, 0x442);
}

pub enum FsResult {
    Complete, NotFound, PermissionDenied, AlreadyExists, NotDirectory, IsDirectory, DirectoryNotEmpty, InvalidPath, NoSpace, ReadOnly, CrossDevice, NotOpen, NotWritable, OutOfRange, AllocationFailed, IoError, End, AlreadyOpen, SameFile
}

pub fn create_dir['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let b = address(path);
    let name = path_name(b);
    if failed(name) { return fs_error(name); }
    let status = fs_error(os_mkdir(name));
    release_name(b, name);
    return status;
}

pub fn create_dir_all['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let b = address(path);
    let name = path_name(b);
    if failed(name) { return fs_error(name); }
    let status = mkdir_parents(name, length(b));
    release_name(b, name);
    return status;
}

pub fn remove_dir['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let b = address(path);
    let name = path_name(b);
    if failed(name) { return fs_error(name); }
    let status = fs_error(os_remove(name, true));
    release_name(b, name);
    return status;
}

pub fn remove_file['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let b = address(path);
    let name = path_name(b);
    if failed(name) { return fs_error(name); }
    let status = fs_error(os_remove(name, false));
    release_name(b, name);
    return status;
}

pub fn copy_file['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return two_paths(address(source), address(destination), true);
}

pub fn rename_path['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return two_paths(address(source), address(destination), false);
}

pub fn move_file['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return rename_path(source, destination);
}

pub fn sync_file['f](file: &'f mut File) -> FsResult effects(block, foreign, io, nondeterministic) {
    let stream = handle(move(file));
    if primitive_eq_u64(stream, 0) { return FsResult::NotOpen; }
    let status = file_flush(stream);
    if !primitive_eq_u32(status, 0) { return flush_error(status); }
    return fs_error(os_sync(descriptor(stream)));
}

pub fn truncate_file['f](file: &'f mut File, length: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    let stream = handle(move(file));
    if primitive_eq_u64(stream, 0) { return FsResult::NotOpen; }
    if !writable(stream) { return FsResult::NotWritable; }
    if primitive_lt_u64(0x7fff_ffff_ffff_ffff, length) { return FsResult::OutOfRange; }
    let status = align_file(stream);
    if !primitive_eq_u32(status, 0) { return flush_error(status); }
    return fs_error(os_truncate(descriptor(stream), length));
}

pub fn empty_directory() -> own Directory effects(foreign) {
    return unsafe { raw_own_directory(0) };
}

pub fn open_directory['d, 'p](directory: &'d mut Directory, path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = unsafe { raw_addr_directory(move(directory)) };
    if !primitive_eq_u64(get64(dest), 0) { return FsResult::AlreadyOpen; }
    let b = address(path);
    let name = path_name(b);
    if failed(name) { return fs_error(name); }
    // Pending name pointer and length, then private OS iteration state.
    let state = os_map(16416);
    if primitive_eq_u64(state, 0) {
        release_name(b, name);
        return FsResult::AllocationFailed;
    }
    let result = os_dir_open(at(state, 16), name);
    release_name(b, name);
    if failed(result) {
        os_unmap(state, 16416);
        return fs_error(result);
    }
    put64(dest, state);
    return FsResult::Complete;
}

pub fn next_directory['d, 'n, 'a](directory: &'d mut Directory, name: &'n mut ByteBuffer, allocator: &'a Allocator) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    let state = get64(unsafe { raw_addr_directory(move(directory)) });
    if primitive_eq_u64(state, 0) { return FsResult::NotOpen; }
    var size = get32(at(state, 8));
    while primitive_eq_u32(size, 0) {
        let result = os_dir_next(at(state, 16), state);
        if failed(result) { return fs_error(result); }
        if primitive_eq_u64(result, 0) { return FsResult::End; }
        let entry = get64(state);
        if primitive_eq_u32(get8(entry), 46) {
            if primitive_eq_u64(result, 1) { continue; }
            if primitive_eq_u64(result, 2) and primitive_eq_u32(get8(at(entry, 1)), 46) { continue; }
        }
        size = low(result);
        put32(at(state, 8), size);
    }
    let dest = slot(move(name));
    if !reserve(dest, allocation(allocator), size, 0xffff_ffff) { return FsResult::AllocationFailed; }
    move_bytes(data(get64(dest)), get64(state), size);
    set_length(get64(dest), size);
    put32(at(state, 8), 0);
    return FsResult::Complete;
}

pub fn close_directory(directory: own Directory) -> FsResult effects(block, foreign, io, nondeterministic, release) {
    let state = unsafe { raw_addr_owned_directory(move(directory)) };
    if primitive_eq_u64(state, 0) { return FsResult::Complete; }
    let result = os_dir_close(at(state, 16));
    os_unmap(state, 16416);
    return fs_error(result);
}

pub enum PathMetadata {
    File(u64, f64), Directory(u64, f64), Symlink(u64, f64), Other(u64, f64), NotFound, PermissionDenied, NotDirectory, InvalidPath, OutOfRange, AllocationFailed, IoError
}

pub fn path_metadata['p](path: &'p ByteBuffer) -> PathMetadata effects(allocate, block, foreign, io, nondeterministic) {
    let b = address(path);
    let name = path_name(b);
    let info = unsafe { raw_stack(48) };
    var result = name;
    if !failed(name) {
        result = os_stat(name, false, info);
        release_name(b, name);
    }
    if failed(result) {
        let status = fs_error(result);
        if status is .NotFound { return PathMetadata::NotFound; }
        if status is .PermissionDenied { return PathMetadata::PermissionDenied; }
        if status is .NotDirectory { return PathMetadata::NotDirectory; }
        if status is .InvalidPath { return PathMetadata::InvalidPath; }
        if status is .OutOfRange { return PathMetadata::OutOfRange; }
        if status is .AllocationFailed { return PathMetadata::AllocationFailed; }
        return PathMetadata::IoError;
    }
    let seconds = unsafe { raw_timestamp(get64(at(info, 16)), get64(at(info, 24))) };
    let size = get64(at(info, 8));
    let ty = kind(info);
    if primitive_eq_u32(ty, 0x8000) { return PathMetadata::File(size, seconds); }
    if primitive_eq_u32(ty, 0x4000) { return PathMetadata::Directory(size, seconds); }
    if primitive_eq_u32(ty, 0xa000) { return PathMetadata::Symlink(size, seconds); }
    return PathMetadata::Other(size, seconds);
}

pub fn path_exists['p](path: &'p ByteBuffer) -> bool effects(allocate, block, foreign, io, nondeterministic) {
    let info = path_metadata(path);
    return info is .File or info is .Directory or info is .Symlink or info is .Other;
}
