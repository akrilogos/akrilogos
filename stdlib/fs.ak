use std::io::ReadBytes;
use std::io::ReadToEnd;
pub enum OpenFile {
    Opened, AlreadyOpen, InvalidPath, NotFound, PermissionDenied, AllocationFailed, IoError
}

pub enum WriteFileBytes { Complete, ShortWrite(u32), OutOfBounds, NotWritable }
pub enum SeekFile { Complete, NotOpen, NotSeekable, OutOfRange, IoError }
pub enum FilePosition { Offset(u64), NotOpen, NotSeekable, OutOfRange, IoError }

extern "c" fn ak_std_empty_file() -> own File effects(foreign);
extern "c" fn ak_std_open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_open_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_file_to_end['f, 'b, 'a](file: &'f mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_file_bytes['f, 'b, 'a](file: &'f mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_file_bytes['f, 'b, 'w](file: &'f mut File, buffer: &'b ByteBuffer, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_file['f](file: &'f mut File) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_seek_file['f](file: &'f mut File, offset: u64, from_end: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_file_position['f, 'o](file: &'f mut File, offset: &'o mut u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_close_file(file: own File) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn empty_file() -> own File effects(foreign) {
    return unsafe { ak_std_empty_file() };
}

fn open_result(status: u32) -> OpenFile {
    if primitive_eq_u32(status, 0u32) {
        return OpenFile::Opened;
    }
    if primitive_eq_u32(status, 1u32) {
        return OpenFile::AlreadyOpen;
    }
    if primitive_eq_u32(status, 2u32) {
        return OpenFile::InvalidPath;
    }
    if primitive_eq_u32(status, 3u32) {
        return OpenFile::NotFound;
    }
    if primitive_eq_u32(status, 4u32) {
        return OpenFile::PermissionDenied;
    }
    if primitive_eq_u32(status, 5u32) {
        return OpenFile::AllocationFailed;
    } else {
        return OpenFile::IoError;
    }
}

pub fn open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_read['f, 'p](move(file), path) });
}

pub fn open_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_write['f, 'p](move(file), path) });
}

pub fn close_file(file: own File) -> bool effects(block, foreign, io, nondeterministic, release) {
    return primitive_eq_u32(unsafe { ak_std_close_file(move(file)) }, 0u32);
}

pub fn write_file_bytes['f, 'b](file: &'f mut File, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteFileBytes effects(block, foreign, io, nondeterministic) {
    var written = 0u32;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_write_file_bytes['f, 'b, 'out](move(file), buffer, offset, count, borrow_mut['out](written)) };
    }
    if primitive_eq_u32(status, 0u32) {
        return WriteFileBytes::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return WriteFileBytes::ShortWrite(written);
    }
    if primitive_eq_u32(status, 2u32) {
        return WriteFileBytes::OutOfBounds;
    }
    return WriteFileBytes::NotWritable;
}

pub fn flush_file['f](file: &'f mut File) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_flush_file['f](move(file)) }, 0u32);
}

fn seek_result(status: u32) -> SeekFile {
    if primitive_eq_u32(status, 0u32) {
        return SeekFile::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return SeekFile::NotOpen;
    }
    if primitive_eq_u32(status, 2u32) {
        return SeekFile::NotSeekable;
    }
    if primitive_eq_u32(status, 3u32) {
        return SeekFile::OutOfRange;
    } else {
        return SeekFile::IoError;
    }
}

pub fn seek_file_to['f](file: &'f mut File, offset: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(unsafe { ak_std_seek_file['f](move(file), offset, 0u32) });
}

pub fn seek_file_from_end['f](file: &'f mut File, distance: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(unsafe { ak_std_seek_file['f](move(file), distance, 1u32) });
}

pub fn file_position['f](file: &'f mut File) -> FilePosition effects(block, foreign, io, nondeterministic) {
    var offset = 0u64;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_file_position['f, 'out](move(file), borrow_mut['out](offset)) };
    }
    match seek_result(status) {
        .Complete { return FilePosition::Offset(offset); }
        .NotOpen { return FilePosition::NotOpen; }
        .NotSeekable { return FilePosition::NotSeekable; }
        .OutOfRange { return FilePosition::OutOfRange; }
        .IoError { return FilePosition::IoError; }
    }
}

pub fn read_file_bytes['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status = unsafe { ak_std_read_file_bytes['s, 'b, 'a](move(file), move(buffer), allocator, count) };
    if primitive_eq_u32(status, 0u32) {
        return ReadBytes::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return ReadBytes::IoError;
    }
    if primitive_eq_u32(status, 2u32) {
        return ReadBytes::LimitExceeded;
    }
    if primitive_eq_u32(status, 3u32) {
        return ReadBytes::AllocationFailed;
    }
    return ReadBytes::Eof;
}

pub fn read_file_to_end['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd effects(allocate, block, foreign, io, nondeterministic) {
    let status = unsafe { ak_std_read_file_to_end['s, 'b, 'a](move(file), move(buffer), allocator, limit) };
    if primitive_eq_u32(status, 0u32) {
        return ReadToEnd::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return ReadToEnd::IoError;
    }
    if primitive_eq_u32(status, 2u32) {
        return ReadToEnd::LimitExceeded;
    }
    return ReadToEnd::AllocationFailed;
}
