use std::io::ReadBytes;
use std::io::ReadToEnd;
pub enum OpenFile {
    Opened, AlreadyOpen, InvalidPath, NotFound, PermissionDenied, AllocationFailed, IoError
}

extern "c" fn ak_std_empty_file() -> own File effects(foreign);
extern "c" fn ak_std_open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_file_to_end['f, 'b, 'a](file: &'f mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_file_bytes['f, 'b, 'a](file: &'f mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_close_file(file: own File) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn empty_file() -> own File effects(foreign) {
    return ak_std_empty_file();
}

pub fn open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    let status: u32 = ak_std_open_read['f, 'p](move(file), copy(path));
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

pub fn close_file(file: own File) -> bool effects(block, foreign, io, nondeterministic, release) {
    return primitive_eq_u32(ak_std_close_file(move(file)), 0u32);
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
