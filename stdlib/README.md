# Standard Library Interfaces

## `std::num`

Replace `T` in the function names below with `u8`, `u16`, `u32`, `u64`, or `usize`. Both arguments have type `T`. For example, `min_u32(42u32, 7u32)` returns `7u32`.

| Function | Result |
| --- | --- |
| `eq_T`, `lt_T` | `bool`, testing equality and strict less-than, respectively |
| `min_T`, `max_T` | `T`, returning the smaller or larger value, respectively |
| `wrapping_add_T`, `wrapping_sub_T`, `wrapping_mul_T` | `T`, wrapping at the type's bit width |
| `saturating_add_T`, `saturating_sub_T` | `T`, returning the type's maximum on overflow and zero on underflow |

## `std::ascii`

The input is a `u32` character code. The following classification functions return `bool`.

- `is_ascii` tests for codes 0 through 127.
- `is_ascii_alphabetic`, `is_ascii_uppercase`, and `is_ascii_lowercase` test for letters, uppercase letters, and lowercase letters, respectively.
- `is_ascii_digit`, `is_ascii_hexdigit`, and `is_ascii_alphanumeric` test for decimal digits, hexadecimal digits, and alphanumeric characters, respectively.
- `is_ascii_whitespace` tests for space and character codes 9 through 13.

`to_ascii_uppercase` and `to_ascii_lowercase` return `u32`. They convert ASCII letters and return all other character codes as given.

## `std::mem`

`replace['r, T](slot, value)` writes `value` through an `&'r mut T` and returns the old value. `swap['r, T](left, right)` swaps the values referenced by two `&'r mut T` borrows and returns `unit`. Both require `T: Copy`, and the compiler checks the exclusive borrows.

## `std::io`

Native builds support Linux x86-64. Read, write, and flush functions require callers to declare `effects(block, foreign, io, nondeterministic)`. Buffered reads also require `allocate`.

The native `main` entry point can accept `own Stdin`, `own Stdout`, and `own Stderr`, at most one of each, passed in parameter order. A program passes read or write permissions to downstream functions through shared borrows, then consumes the handles with `release_stdin`, `release_stdout`, or `release_stderr`. Consumption requires `foreign`. The C runtime manages the underlying streams. Callers that need to confirm successful output should call `flush_output` or `flush_error` before consuming the handle.

| Function with an explicit handle | Corresponding prototype interface |
| --- | --- |
| `read_byte_from['s](stream: &'s Stdin)` | `read_byte()` |
| `read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32)` | `read_stdin_to_end` |
| `write_byte_to['s](stream: &'s Stdout, byte: u32)` | `write_byte` |
| `write_u32_to['s](stream: &'s Stdout, value: u32)` | `write_u32` |
| `write_u64_to['s](stream: &'s Stdout, value: u64)` | `write_u64` |
| `flush_output['s](stream: &'s Stdout)` | `flush_stdout()` |

The explicit-handle interfaces use the return values and effects described below. The prototype interfaces directly access the process's standard streams and remain available for existing callers.

| Interface returning an enum | Variants |
| --- | --- |
| `read_byte_result['s](stream: &'s Stdin) -> ReadByte` | `Byte(u32)` carries a byte value from 0 through 255, `Eof` indicates end of stream, and `IoError` indicates a read failure |
| `read_to_end['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd` | `Complete`, `IoError`, `LimitExceeded`, and `AllocationFailed` correspond to codes 0 through 3 below, respectively |

Import the functions and their result types from `std::io`, for example with `use std::io::ReadByte;`. Use `match` to handle each variant. Prefix retention and retry semantics for bounded reads apply to both return forms. [Enums and exhaustive branching](../docs/syntax.md#enums-and-exhaustive-branching)

| Function | Result |
| --- | --- |
| `read_byte() -> u32` | Reads one byte from standard input. Values 0 through 255 represent bytes, 256 indicates end of stream, and 257 indicates a read error |
| `read_is_eof(result: u32) -> bool` | Tests whether the result indicates end of stream |
| `read_is_error(result: u32) -> bool` | Tests whether the result indicates a read error |
| `write_byte(byte: u32) -> bool` | Writes a byte valued 0 through 255 to standard output. Returns `false` if the value is out of range or the write fails |
| `write_u32(value: u32) -> bool` | Writes the value in decimal to standard output. Returns `true` on success |
| `write_u64(value: u64) -> bool` | Writes the value in decimal to standard output. Returns `true` on success |
| `flush_stdout() -> bool` | Flushes the standard output buffer. Returns `true` on success |

`read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32` appends standard input to the buffer. The limit applies to the total byte count after appending, including bytes already in the buffer.

| Return value | Meaning |
| --- | --- |
| 0 | EOF reached. Reaching it at exactly the limit also counts as success |
| 1 | Standard input read error |
| 2 | The existing buffer length exceeds the limit, or data remains when the limit is reached |
| 3 | Buffer growth failed |

On failure, the original bytes and appended prefix are retained. If the limit is reached or growth fails, the next byte that has yet to be appended remains available to read.

`write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32` writes the specified range to standard output and returns the number of bytes the stream accepted. An invalid or empty range returns 0.

`read_bytes_from(stream, buffer, allocator, count) -> ReadBytes` appends up to `count` bytes and may block until it reads that many bytes, reaches EOF, or encounters an error. `Complete` indicates a full read, and `Eof` indicates an early EOF. A read failure or early EOF preserves the appended prefix. Callers can calculate the byte count from the change in buffer length. `LimitExceeded` means the requested total length exceeds the maximum `u32` value and the input position is preserved. `IoError` and `AllocationFailed` report read and buffer growth failures, respectively. If growth fails, the next byte remains available to read. A zero-length request returns `Complete`.

`write_output_bytes(stream, buffer, offset, count) -> WriteBytes` writes to stdout. `write_error_bytes` takes the same arguments, returns the same results, and writes to stderr. The result is `Complete`, `ShortWrite(u32)`, or `OutOfBounds`. The short-write payload is the length of the prefix accepted by the call and can be zero. A valid empty range returns `Complete`.

Output may be buffered. Check the return value of `flush_output`, `flush_error`, or `flush_stdout` to detect write errors during a flush. A bulk write reports only the prefix the stream accepted during that call. If a later flush fails, the number of bytes actually delivered is unknown.

If standard output is connected to a pipe whose read end is closed, writes and flushes follow the process's `SIGPIPE` handling policy. The default policy terminates the process. If the process ignores the signal, write failures are reported through return values.

## `std::bytes`

`Allocator` and `ByteBuffer` are opaque resources. A program holds them with `own`, accesses them through explicit borrows, and consumes the owned values with the corresponding release functions.

| Function | Behavior and result |
| --- | --- |
| `system_allocator() -> own Allocator` | Acquires a handle to the system allocator |
| `release_allocator(allocator: own Allocator) -> unit` | Consumes the allocator handle |
| `empty_byte_buffer() -> own ByteBuffer` | Creates a zero-length buffer. Storage is first allocated on write |
| `release_byte_buffer(buffer: own ByteBuffer) -> unit` | Consumes the buffer and frees its storage |
| `byte_len['r](buffer: &'r ByteBuffer) -> u32` | Returns the byte count |
| `get_byte['r](buffer: &'r ByteBuffer, offset: u32) -> ByteAt` | Returns `ByteAt::Byte(u32)` or `ByteAt::OutOfBounds`. Explicitly import `ByteAt` from `std::bytes` to match it |
| `byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32` | Returns a byte value from 0 through 255, or 256 if the offset is out of bounds |
| `append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool` | Appends one byte. If the value is out of range, the buffer is already at maximum length, or growth fails, the function returns `false` and preserves existing bytes and length |
| `reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> bool` | Ensures total capacity is at least the specified byte count and preserves length and contents. Returns `false` if growth fails |
| `clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit` | Sets the length to zero and retains capacity for future writes |

All functions require `foreign`. `append_byte` and `reserve_bytes` also require `allocate`, and `release_byte_buffer` also requires `release`. On first allocation, the buffer acquires the system allocator state it needs for later growth and release. The allocator handle can be released before the buffer.

Range interfaces use `offset` and `count` to specify a byte range. An empty range is valid when its offset equals the buffer length.

| Function | Result |
| --- | --- |
| `equal_byte_ranges(left, left_offset, right, right_offset, count) -> ByteRangeComparison` | `Equal`, `NotEqual`, or `OutOfBounds` |
| `find_byte(buffer, offset, count, byte) -> FindByte` | `Found(u32)` with the absolute offset of the first match, `NotFound`, `OutOfBounds`, or `InvalidByte` |
| `append_bytes(destination, allocator, source, offset, count) -> AppendBytes` | `Complete`, `OutOfBounds`, `LimitExceeded`, or `AllocationFailed`. On failure, the destination retains its length and contents |

`append_bytes` borrows the destination exclusively and the source through a shared borrow, and declares `allocate` and `foreign`. Comparison and search declare `foreign`.

## `std::fs`

`empty_file() -> own File` creates an empty handle. Open and read the file through an exclusive borrow, then pass the handle to `close_file` to consume it. A path is the entire byte sequence in a `ByteBuffer` and resolves according to the host filesystem's rules. Empty paths and paths containing NUL return `InvalidPath`.

| Function | Result |
| --- | --- |
| `open_read(file, path) -> OpenFile` | `Opened`, `AlreadyOpen`, `InvalidPath`, `NotFound`, `PermissionDenied`, `AllocationFailed`, or `IoError`. After an open failure, an empty handle can be retried, and an open handle retains its original file and position |
| `read_file_to_end(file, buffer, allocator, limit) -> ReadToEnd` | Uses the total length limit, prefix retention, and read resumption semantics of `std::io::read_to_end` |
| `read_file_bytes(file, buffer, allocator, count) -> ReadBytes` | Uses the read semantics of `std::io::read_bytes_from` |
| `close_file(file: own File) -> bool` | Returns `true` if it closes the file successfully or consumes an empty handle. If closing fails, it returns `false` and still consumes the handle |

Import `ReadToEnd` and `ReadBytes` from `std::io` for pattern matching. Reading from an empty handle returns `IoError`. `empty_file` declares `foreign`. Opening and reading declare `allocate`, `block`, `foreign`, `io`, and `nondeterministic`. Closing declares `block`, `foreign`, `io`, `nondeterministic`, and `release`.

## `std::collections`

Collections are owned resources that require explicit release. Type arguments use the types currently supported by `Copy` generics, including `bool`, unsigned integers, `usize`, and `unit`. For example, `empty_array_list[u32]()` creates an `own ArrayList[u32]`. Queries use shared borrows, and modifications use exclusive borrows. Creating an empty collection allocates no storage. After its first allocation, the collection retains the allocator state required for growth and release.

| Type | Creation and release | Basic operations |
| --- | --- | --- |
| `ArrayList[T]` | `empty_array_list`, `release_array_list` | `array_list_len(list)` returns the element count. `array_list_reserve(list, allocator, capacity)` reserves total capacity, and `array_list_append(list, allocator, value)` appends an element. `array_list_get(list, index, output)` reads by zero-based index, and `array_list_pop(list, output)` removes the last element. Use `len` and `get` to traverse the list in order. |
| `HashMap[K, V]` | `empty_hash_map`, `release_hash_map` | `hash_map_len(map)` returns the key count. `hash_map_put(map, allocator, key, value)` inserts or overwrites, `hash_map_get(map, key, output)` looks up an entry, `hash_map_remove(map, key)` removes an entry, and `hash_map_next(map, cursor, key, value)` reads keys and values one entry at a time. Scalar keys are compared by value. |
| `StringHashMap[V]` | `empty_string_hash_map`, `release_string_hash_map` | `string_hash_map_len`, `string_hash_map_put`, `string_hash_map_get`, and `string_hash_map_remove` follow the argument order of the scalar-key versions and use a shared borrow of a `ByteBuffer` for the key. `string_hash_map_next(map, cursor, key, allocator, value)` copies the next entry's key into the caller's buffer and writes out the value. |

String keys are compared by their full byte contents and can be empty or contain NUL. The map copies the bytes when inserting a new key, so the caller can modify or release the input buffer afterward. Iteration uses a caller-supplied `u32` cursor starting at zero. Iteration order is unspecified. Restart at zero after modifying the map.

The basic operations in the table return `bool`, except for length queries and string map iteration. Depending on the operation, `false` indicates allocation or capacity failure, an out-of-bounds index, an empty collection, a missing key, or the end of iteration. String map iteration returns `StringHashMapNext::Entry`, `End`, or `AllocationFailed`. Failed operations preserve existing data and output parameters. Reaching the end of iteration preserves the cursor and output parameters.

All operations declare `foreign`. Reserving, appending, inserting, and iterating over string maps also declare `allocate`. Releasing collections and removing string keys also declare `release`.

Native builds support Linux x86-64. When manually linking a program that uses `std::bytes`, `std::collections`, `std::fs`, or `std::io` and was generated with `build --emit-llvm`, pass the C adapter to Clang as well. [io.c](io.c)

## `std::process`

On Linux x86-64, programs can start child processes by path. The first argument serves as both the executable path and `argv[0]`. Other arguments are passed in the order they were added. Empty arguments and arguments containing spaces are supported. The path resolves relative to the current working directory. The child inherits the current environment and standard streams. Arguments are passed directly to the executable. The caller controls PATH lookup and shell expansion.

| Interface | Result |
| --- | --- |
| `empty_command()` | Returns an empty `own Command` |
| `push_arg(command, allocator, arg)` | Copies the borrowed `ByteBuffer` into the command. Returns `Added`, `ContainsNul`, or `AllocationFailed`. On failure, the original argument list is preserved |
| `release_command(move(command))` | Releases the argument list. The list can be released once the spawn call returns |
| `empty_child()` | Returns an empty `own Child` |
| `spawn(command, child)` | Takes a shared borrow of the command and an exclusive borrow of the child handle. Returns `Started`, `AlreadyRunning`, `InvalidProgram`, or `Failed(u32)` with a POSIX error code. On failure, the original handle is preserved |
| `wait(move(child))` | Consumes the handle and waits for the child to exit. Returns `Empty`, `Exited(u32)`, `Signaled(u32)`, or `Failed(u32)` with a POSIX error code |

`spawn` requires `effects(allocate, block, foreign, io, nondeterministic, spawn)`, and `wait` requires `effects(block, foreign, nondeterministic, release, sync)`. `AlreadyRunning` means the handle still holds the previously started child. Use `wait` to reap it even if it has already exited.

## `std::thread`

On Linux x86-64, use `&worker` to turn an effect-free Akrilogos function into a thread entry point. It takes one `u32` by value and returns one `u32`. A caller can start multiple threads with independent handles before the first join.

| Interface | Result |
| --- | --- |
| `empty_thread()` | Returns an empty `own Thread` |
| `spawn(thread, allocator, entry, input)` | Takes an exclusive borrow of the thread handle and a shared borrow of the allocator. Passes the `ThreadEntry` and input by value. Returns `Started`, `AlreadyRunning`, or `Failed(u32)` with a POSIX error code. On failure, the original handle is preserved |
| `join(move(thread))` | Consumes the handle and waits for the thread to finish. Returns `Empty`, `Returned(u32)`, or `Failed(u32)` with a POSIX error code |

`spawn` requires `effects(allocate, foreign, nondeterministic, spawn)`, and `join` requires `effects(block, foreign, nondeterministic, release, sync)`. `AlreadyRunning` means the handle still holds the previously started thread. Use `join` to reclaim it even if it has already returned.
