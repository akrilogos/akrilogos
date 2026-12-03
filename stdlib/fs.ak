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
    return ak_std_empty_file();
}

fn open_result(status: u32) -> OpenFile {
    if primitive_eq_u32(copy(status), 0u32) {
        return OpenFile::Opened;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return OpenFile::AlreadyOpen;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return OpenFile::InvalidPath;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return OpenFile::NotFound;
    } else {}
    if primitive_eq_u32(copy(status), 4u32) {
        return OpenFile::PermissionDenied;
    } else {}
    if primitive_eq_u32(copy(status), 5u32) {
        return OpenFile::AllocationFailed;
    } else {
        return OpenFile::IoError;
    }
}

pub fn open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(ak_std_open_read['f, 'p](move(file), copy(path)));
}

pub fn open_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(ak_std_open_write['f, 'p](move(file), copy(path)));
}

pub fn close_file(file: own File) -> bool effects(block, foreign, io, nondeterministic, release) {
    return primitive_eq_u32(ak_std_close_file(move(file)), 0u32);
}

pub fn write_file_bytes['f, 'b](file: &'f mut File, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteFileBytes effects(block, foreign, io, nondeterministic) {
    var written: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_write_file_bytes['f, 'b, 'out](move(file), copy(buffer), copy(offset), copy(count), borrow_mut['out](written));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return WriteFileBytes::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return WriteFileBytes::ShortWrite(copy(written));
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return WriteFileBytes::OutOfBounds;
    } else {}
    return WriteFileBytes::NotWritable;
}

pub fn flush_file['f](file: &'f mut File) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_flush_file['f](move(file)), 0u32);
}

fn seek_result(status: u32) -> SeekFile {
    if primitive_eq_u32(copy(status), 0u32) {
        return SeekFile::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return SeekFile::NotOpen;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return SeekFile::NotSeekable;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return SeekFile::OutOfRange;
    } else {
        return SeekFile::IoError;
    }
}

pub fn seek_file_to['f](file: &'f mut File, offset: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(ak_std_seek_file['f](move(file), copy(offset), 0u32));
}

pub fn seek_file_from_end['f](file: &'f mut File, distance: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(ak_std_seek_file['f](move(file), copy(distance), 1u32));
}

pub fn file_position['f](file: &'f mut File) -> FilePosition effects(block, foreign, io, nondeterministic) {
    var offset: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_file_position['f, 'out](move(file), borrow_mut['out](offset));
    }
    match seek_result(copy(status)) {
        SeekFile::Complete { return FilePosition::Offset(copy(offset)); }
        SeekFile::NotOpen { return FilePosition::NotOpen; }
        SeekFile::NotSeekable { return FilePosition::NotSeekable; }
        SeekFile::OutOfRange { return FilePosition::OutOfRange; }
        SeekFile::IoError { return FilePosition::IoError; }
    }
}

pub fn read_file_bytes['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status: u32 = ak_std_read_file_bytes['s, 'b, 'a](move(file), move(buffer), copy(allocator), copy(count));
    if primitive_eq_u32(copy(status), 0u32) {
        return ReadBytes::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ReadBytes::IoError;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return ReadBytes::LimitExceeded;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return ReadBytes::AllocationFailed;
    } else {}
    return ReadBytes::Eof;
}

pub fn read_file_to_end['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd effects(allocate, block, foreign, io, nondeterministic) {
    let status: u32 = ak_std_read_file_to_end['s, 'b, 'a](move(file), move(buffer), copy(allocator), copy(limit));
    if primitive_eq_u32(copy(status), 0u32) {
        return ReadToEnd::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ReadToEnd::IoError;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return ReadToEnd::LimitExceeded;
    } else {}
    return ReadToEnd::AllocationFailed;
}
