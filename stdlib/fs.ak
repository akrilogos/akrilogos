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
    if primitive_eq_u32(status, 0) {
        return OpenFile::Opened;
    }
    if primitive_eq_u32(status, 1) {
        return OpenFile::AlreadyOpen;
    }
    if primitive_eq_u32(status, 2) {
        return OpenFile::InvalidPath;
    }
    if primitive_eq_u32(status, 3) {
        return OpenFile::NotFound;
    }
    if primitive_eq_u32(status, 4) {
        return OpenFile::PermissionDenied;
    }
    if primitive_eq_u32(status, 5) {
        return OpenFile::AllocationFailed;
    } else {
        return OpenFile::IoError;
    }
}

pub fn open_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_read(move(file), path) });
}

pub fn open_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_write(move(file), path) });
}

pub fn close_file(file: own File) -> bool effects(block, foreign, io, nondeterministic, release) {
    return primitive_eq_u32(unsafe { ak_std_close_file(move(file)) }, 0);
}

pub fn write_file_bytes['f, 'b](file: &'f mut File, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteFileBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = unsafe { ak_std_write_file_bytes(move(file), buffer, offset, count, borrow_mut(written)) };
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
    return primitive_eq_u32(unsafe { ak_std_flush_file(move(file)) }, 0);
}

fn seek_result(status: u32) -> SeekFile {
    if primitive_eq_u32(status, 0) {
        return SeekFile::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return SeekFile::NotOpen;
    }
    if primitive_eq_u32(status, 2) {
        return SeekFile::NotSeekable;
    }
    if primitive_eq_u32(status, 3) {
        return SeekFile::OutOfRange;
    } else {
        return SeekFile::IoError;
    }
}

pub fn seek_file_to['f](file: &'f mut File, offset: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(unsafe { ak_std_seek_file(move(file), offset, 0) });
}

pub fn seek_file_from_end['f](file: &'f mut File, distance: u64) -> SeekFile effects(block, foreign, io, nondeterministic) {
    return seek_result(unsafe { ak_std_seek_file(move(file), distance, 1) });
}

pub fn file_position['f](file: &'f mut File) -> FilePosition effects(block, foreign, io, nondeterministic) {
    var offset = 0u64;
    let status = unsafe { ak_std_file_position(move(file), borrow_mut(offset)) };
    match seek_result(status) {
        .Complete { return FilePosition::Offset(offset); }
        .NotOpen { return FilePosition::NotOpen; }
        .NotSeekable { return FilePosition::NotSeekable; }
        .OutOfRange { return FilePosition::OutOfRange; }
        .IoError { return FilePosition::IoError; }
    }
}

pub fn read_file_bytes['s, 'b, 'a](file: &'s mut File, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status = unsafe { ak_std_read_file_bytes(move(file), move(buffer), allocator, count) };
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
    let status = unsafe { ak_std_read_file_to_end(move(file), move(buffer), allocator, limit) };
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

extern "c" fn ak_std_open_append['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_append['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_append(move(file), path) });
}

extern "c" fn ak_std_open_read_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_read_write['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_read_write(move(file), path) });
}

extern "c" fn ak_std_open_append_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_append_read['f, 'p](file: &'f mut File, path: &'p ByteBuffer) -> OpenFile effects(allocate, block, foreign, io, nondeterministic) {
    return open_result(unsafe { ak_std_open_append_read(move(file), path) });
}

pub enum FsResult {
    Complete, NotFound, PermissionDenied, AlreadyExists, NotDirectory, IsDirectory, DirectoryNotEmpty, InvalidPath, NoSpace, ReadOnly, CrossDevice, NotOpen, NotWritable, OutOfRange, AllocationFailed, IoError, End, AlreadyOpen, SameFile
}

fn fs_result(status: u32) -> FsResult {
    if primitive_eq_u32(status, 0) {
        return FsResult::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return FsResult::NotFound;
    }
    if primitive_eq_u32(status, 2) {
        return FsResult::PermissionDenied;
    }
    if primitive_eq_u32(status, 3) {
        return FsResult::AlreadyExists;
    }
    if primitive_eq_u32(status, 4) {
        return FsResult::NotDirectory;
    }
    if primitive_eq_u32(status, 5) {
        return FsResult::IsDirectory;
    }
    if primitive_eq_u32(status, 6) {
        return FsResult::DirectoryNotEmpty;
    }
    if primitive_eq_u32(status, 7) {
        return FsResult::InvalidPath;
    }
    if primitive_eq_u32(status, 8) {
        return FsResult::NoSpace;
    }
    if primitive_eq_u32(status, 9) {
        return FsResult::ReadOnly;
    }
    if primitive_eq_u32(status, 10) {
        return FsResult::CrossDevice;
    }
    if primitive_eq_u32(status, 11) {
        return FsResult::NotOpen;
    }
    if primitive_eq_u32(status, 12) {
        return FsResult::NotWritable;
    }
    if primitive_eq_u32(status, 13) {
        return FsResult::OutOfRange;
    }
    if primitive_eq_u32(status, 14) {
        return FsResult::AllocationFailed;
    }
    if primitive_eq_u32(status, 16) {
        return FsResult::End;
    }
    if primitive_eq_u32(status, 17) {
        return FsResult::AlreadyOpen;
    }
    if primitive_eq_u32(status, 18) {
        return FsResult::SameFile;
    }
    return FsResult::IoError;
}

extern "c" fn ak_std_create_dir['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn create_dir['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_create_dir(path) });
}

extern "c" fn ak_std_create_dir_all['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn create_dir_all['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_create_dir_all(path) });
}

extern "c" fn ak_std_remove_dir['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn remove_dir['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_remove_dir(path) });
}

extern "c" fn ak_std_remove_file['p](path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn remove_file['p](path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_remove_file(path) });
}

extern "c" fn ak_std_copy_file['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn copy_file['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_copy_file(source, destination) });
}

extern "c" fn ak_std_rename_path['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn rename_path['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_rename_path(source, destination) });
}

pub fn move_file['s, 'd](source: &'s ByteBuffer, destination: &'d ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return rename_path(source, destination);
}

extern "c" fn ak_std_sync_file['f](file: &'f mut File) -> u32 effects(block, foreign, io, nondeterministic);
pub fn sync_file['f](file: &'f mut File) -> FsResult effects(block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_sync_file(move(file)) });
}

extern "c" fn ak_std_truncate_file['f](file: &'f mut File, length: u64) -> u32 effects(block, foreign, io, nondeterministic);
pub fn truncate_file['f](file: &'f mut File, length: u64) -> FsResult effects(block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_truncate_file(move(file), length) });
}

extern "c" fn ak_std_empty_directory() -> own Directory effects(foreign);
pub fn empty_directory() -> own Directory effects(foreign) {
    return unsafe { ak_std_empty_directory() };
}

extern "c" fn ak_std_open_directory['d, 'p](directory: &'d mut Directory, path: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_directory['d, 'p](directory: &'d mut Directory, path: &'p ByteBuffer) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_open_directory(move(directory), path) });
}

extern "c" fn ak_std_next_directory['d, 'n, 'a](directory: &'d mut Directory, name: &'n mut ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn next_directory['d, 'n, 'a](directory: &'d mut Directory, name: &'n mut ByteBuffer, allocator: &'a Allocator) -> FsResult effects(allocate, block, foreign, io, nondeterministic) {
    return fs_result(unsafe { ak_std_next_directory(move(directory), move(name), allocator) });
}

extern "c" fn ak_std_close_directory(directory: own Directory) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn close_directory(directory: own Directory) -> FsResult effects(block, foreign, io, nondeterministic, release) {
    return fs_result(unsafe { ak_std_close_directory(move(directory)) });
}

pub enum PathMetadata {
    File(u64, f64), Directory(u64, f64), Symlink(u64, f64), Other(u64, f64), NotFound, PermissionDenied, NotDirectory, InvalidPath, OutOfRange, AllocationFailed, IoError
}

extern "c" fn ak_std_path_metadata['p, 'k, 's, 't](path: &'p ByteBuffer, kind: &'k mut u32, size: &'s mut u64, modified: &'t mut u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn path_metadata['p](path: &'p ByteBuffer) -> PathMetadata effects(allocate, block, foreign, io, nondeterministic) {
    var kind = 0u32;
    var size = 0u64;
    var modified = 0u64;
    let status = unsafe { ak_std_path_metadata(path, borrow_mut(kind), borrow_mut(size), borrow_mut(modified)) };
    if primitive_eq_u32(status, 0) {
        let seconds = primitive_unpack_scalar[f64](modified);
        if primitive_eq_u32(kind, 0) {
            return PathMetadata::File(size, seconds);
        }
        if primitive_eq_u32(kind, 1) {
            return PathMetadata::Directory(size, seconds);
        }
        if primitive_eq_u32(kind, 2) {
            return PathMetadata::Symlink(size, seconds);
        }
        return PathMetadata::Other(size, seconds);
    }
    if primitive_eq_u32(status, 1) {
        return PathMetadata::NotFound;
    }
    if primitive_eq_u32(status, 2) {
        return PathMetadata::PermissionDenied;
    }
    if primitive_eq_u32(status, 4) {
        return PathMetadata::NotDirectory;
    }
    if primitive_eq_u32(status, 7) {
        return PathMetadata::InvalidPath;
    }
    if primitive_eq_u32(status, 13) {
        return PathMetadata::OutOfRange;
    }
    if primitive_eq_u32(status, 14) {
        return PathMetadata::AllocationFailed;
    }
    return PathMetadata::IoError;
}

pub fn path_exists['p](path: &'p ByteBuffer) -> bool effects(allocate, block, foreign, io, nondeterministic) {
    var kind = 0u32;
    var size = 0u64;
    var modified = 0u64;
    return primitive_eq_u32(unsafe { ak_std_path_metadata(path, borrow_mut(kind), borrow_mut(size), borrow_mut(modified)) }, 0);
}
