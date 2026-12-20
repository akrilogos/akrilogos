# Standard Library Interfaces

## `std::num`

Replace `T` in the function names below with `u8`, `u16`, `u32`, `u64`, or `usize`. Both arguments have type `T`. For example, `min_u32(42u32, 7u32)` returns `7u32`.

| Function | Result |
| --- | --- |
| `eq_T`, `lt_T` | `bool`, testing equality and strict less-than, respectively |
| `min_T`, `max_T` | `T`, returning the smaller or larger value, respectively |
| `wrapping_add_T`, `wrapping_sub_T`, `wrapping_mul_T` | `T`, wrapping at the type's bit width |
| `saturating_add_T`, `saturating_sub_T` | `T`, returning the type's maximum on overflow and zero on underflow |

## `std::math`

### Unsigned integers

Replace `T` in the function names with `u8`, `u16`, `u32`, `u64`, or `usize`. Arguments use that type. The functions are effect-free.

| Function | Result |
| --- | --- |
| `clamp_T(value, lower, upper)` | Clamps to the inclusive bounds. Returns `lower` if the bounds are reversed |
| `checked_add_T(a, b)`, `checked_sub_T(a, b)`, `checked_mul_T(a, b)` | Checked sum, difference, or product. A negative difference returns `Overflow` |
| `div_trunc_T(a, b)`, `div_ceil_T(a, b)` | Quotient rounded down or up, respectively |
| `div_exact_T(a, b)` | Quotient when `b` divides `a` exactly. Returns `UnexpectedRemainder` when the remainder is nonzero |
| `rem_T(a, b)` | Unsigned remainder |
| `gcd_T(a, b)` | Greatest common divisor. Returns zero when both inputs are zero |
| `lcm_T(a, b)` | Checked least common multiple. Returns `Value(0)` if either input is zero |
| `powi_T(base, exponent)` | Checked integer power. An exponent of zero returns `Value(1)` for every base |
| `sqrt_T(value)` | Integer square root rounded down, with the same type as the input |
| `is_power_of_two_T(value)` | Returns `true` for positive powers of two and `false` for all other inputs |
| `floor_power_of_two_T(value)` | Greatest power of two at most `value`, or zero for input zero |
| `ceil_power_of_two_T(value)` | Checked smallest power of two at least `value`. Returns `Value(1)` for input zero |

Checked operations return `CheckedU8`, `CheckedU16`, `CheckedU32`, `CheckedU64`, or `CheckedUsize`, with `Value(T)` and `Overflow` variants. The division and remainder functions return the corresponding `DivisionU8`, `DivisionU16`, `DivisionU32`, `DivisionU64`, or `DivisionUsize` enum. Its variants are `Value(T)`, `DivisionByZero`, and `UnexpectedRemainder`. Import the result type to match it.

```text
use std::math::CheckedU32;
use std::math::powi_u32;

fn main() -> u32 {
    match powi_u32(2u32, 5u32) {
        .Value(result) { return result; }
        .Overflow { return 1u32; }
    }
}
```

### Floating point

Replace `T` with `f32` or `f64`. Arguments and numeric results use that type. Trigonometric functions use radians.

| Function | Result |
| --- | --- |
| `abs_T(x)` | Absolute value, with positive zero for either input zero |
| `clamp_T(x, lower, upper)` | Limits `x` to the inclusive bounds. A NaN argument propagates. Reversed bounds return `lower` |
| `round_T(x)` | Nearest integral value, with ties rounded away from zero |
| `ceil_T(x)`, `floor_T(x)`, `trunc_T(x)` | Integral value rounded toward positive infinity, negative infinity, or zero, respectively |
| `sqrt_T(x)`, `pow_T(base, exponent)` | Square root and floating-point power |
| `sin_T(x)`, `cos_T(x)`, `tan_T(x)` | Sine, cosine, and tangent |
| `asin_T(x)`, `acos_T(x)`, `atan_T(x)`, `atan2_T(y, x)` | Inverse trigonometric functions. `atan2_T` uses both signs to select the quadrant |
| `sinh_T(x)`, `cosh_T(x)`, `tanh_T(x)` | Hyperbolic sine, cosine, and tangent |
| `exp_T(x)`, `exp2_T(x)`, `expm1_T(x)` | e raised to x, 2 raised to x, and e raised to x minus 1 |
| `ln_T(x)`, `log2_T(x)`, `log10_T(x)`, `log1p_T(x)` | Natural, base-2, base-10, and natural logarithm of 1 + x |
| `log_T(base, x)` | Logarithm of `x` with a positive finite base other than 1. An invalid base returns NaN |
| `eq_T(a, b)`, `lt_T(a, b)` | IEEE equality and strict less-than. Both return false for unordered operands |
| `is_nan_T(x)`, `is_inf_T(x)`, `signbit_T(x)` | Test for NaN, either infinity, or a set sign bit, respectively |

`clamp_T`, `eq_T`, `lt_T`, and `is_nan_T` are effect-free. The other floating-point functions use the system `libm` and declare `effects(foreign)`. On Linux x86-64 and Windows x86-64 GNU, `build` links the math library automatically. Domain and range results follow `libm`. For example, `ln_T(0)` yields negative infinity and `sqrt_T` of a negative number yields NaN.

```text
use std::math::round_f64;
use std::math::sin_f64;

pub fn rounded_sine() -> f64 effects(foreign) {
    return round_f64(sin_f64(1.0f64));
}
```

## `std::ascii`

The input is a `u32` character code. The following classification functions return `bool`.

- `is_ascii` tests for codes 0 through 127.
- `is_ascii_alphabetic`, `is_ascii_uppercase`, and `is_ascii_lowercase` test for letters, uppercase letters, and lowercase letters, respectively.
- `is_ascii_digit`, `is_ascii_hexdigit`, and `is_ascii_alphanumeric` test for decimal digits, hexadecimal digits, and alphanumeric characters, respectively.
- `is_ascii_whitespace` tests for space and character codes 9 through 13.
- `is_ascii_control` tests for codes 0 through 31 and 127.
- `is_ascii_printable` tests for codes 32 through 126. `is_ascii_graphical` tests for codes 33 through 126.
- `is_ascii_punctuation` tests for graphical ASCII characters other than letters and digits.

`to_ascii_uppercase` and `to_ascii_lowercase` return `u32`. They convert ASCII letters and return all other character codes as given.

## `std::mem`

`replace['r, T](slot, value)` writes `value` through an `&'r mut T` and returns the old value. `swap['r, T](left, right)` swaps the values referenced by two `&'r mut T` borrows and returns `unit`. Both require `T: Copy`, and the compiler checks the exclusive borrows.

## `std::io`

The [stream implementation](sys/stream.ak) supports Linux and macOS on x86-64 and arm64, and Windows x86-64 GNU. Read, write, and flush functions require callers to declare `effects(block, foreign, io, nondeterministic)`. Buffered reads also require `allocate`.

The native `main` entry point can accept `own Stdin`, `own Stdout`, and `own Stderr`, at most one of each, passed in parameter order. A program passes read or write permissions to downstream functions through shared borrows, then consumes the handles with `release_stdin`, `release_stdout`, or `release_stderr`. Consumption requires `foreign`. Releasing a handle leaves the process stream open. The implicit and explicit interfaces share the same input and output buffers. Standard input and output each use an 8 KiB buffer. Standard error writes directly to the OS. Normal return from `main` attempts to flush stdout and preserves the program's exit status. Callers that need to confirm successful output should call `flush_output` or `flush_error` before consuming the handle.

| Function with an explicit handle | Corresponding prototype interface |
| --- | --- |
| `read_byte_from['s](stream: &'s Stdin)` | `read_byte()` |
| `read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32)` | `read_stdin_to_end` |
| `write_byte_to['s](stream: &'s Stdout, byte: u32)` | `write_byte` |
| `write_u32_to['s](stream: &'s Stdout, value: u32)` | `write_u32` |
| `write_u64_to['s](stream: &'s Stdout, value: u64)` | `write_u64` |
| `println_to['s](stream: &'s Stdout, text: Str)` | `println` |
| `flush_output['s](stream: &'s Stdout)` | `flush_stdout()` |

The explicit-handle interfaces use the return values and effects described below. The prototype interfaces directly access the process's standard streams and remain available for existing callers.

`println_error['s](stream: &'s Stderr, text: Str) -> bool` writes to stderr, appends an LF newline, and flushes. Like `println_to`, it returns `true` when all three operations succeed. Both preserve embedded NUL bytes.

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
| `println(text: Str) -> bool` | Writes the UTF-8 text to standard output, appends an LF newline, and flushes. Returns `true` when all three operations succeed |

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

### Typed and buffered streams

`read_line(stream, buffer, allocator, limit)` appends bytes through the newline. `read_until(stream, buffer, allocator, delimiter, limit)` takes a `u8` delimiter and includes it in the result. The limit counts the entire destination buffer. Reaching the limit preserves the next byte for a retry. `read_exact(stream, buffer, allocator, count)` attempts to append exactly `count` bytes.

These operations return `IoResult` with the number of bytes appended in `Complete(count)`, `Eof(count)`, or a partial-transfer error such as `LimitExceeded(count)`. `Eof(count)` can carry a final line without a newline or an incomplete exact read. `write_all(stream, buffer, offset, count)` writes a checked range to stdout. `copy_stream(input, output)` copies stdin to stdout through EOF and counts the bytes accepted by the output stream. Check `flush_output` for deferred write errors.

Create file-backed streams with `empty_buffered_reader` and `empty_buffered_writer`. Open them with `open_buffered_reader` or `open_buffered_writer`, passing an exclusive borrow, a path buffer, and a buffer capacity in bytes. Zero selects 8192 bytes. The writer creates or truncates the file. Use `buffered_read_line`, `buffered_read_until`, `buffered_read_exact`, `buffered_write_all` and `copy_buffered` with exclusive stream borrows. Check `flush_buffered_writer` or `close_buffered_writer` for deferred write errors. `close_buffered_reader` and `close_buffered_writer` consume the handle.

## `std::compress`

`Format` selects the zlib-wrapped DEFLATE stream, raw DEFLATE stream, or gzip stream. `compress` appends a compressed byte range to a destination buffer. `decompress` appends decoded bytes and takes a maximum output length. Both return `Result`, with `Complete`, `InvalidRange`, `InvalidData`, `LimitExceeded`, and `AllocationFailed` variants. Native builds using this module link the system zlib library.

## `std::bytes`

`Allocator` and `ByteBuffer` are opaque resources. The [system allocator](sys/buffer.ak) obtains memory through `mmap` on Linux and macOS and `VirtualAlloc` on Windows. A program holds them with `own`, accesses them through explicit borrows, and consumes the owned values with the corresponding release functions.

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

The built-in `view_bytes_mut['r]` consumes an exclusive buffer borrow and returns an `&'r mut [u8]` over the initialized bytes. Import `ByteLoad` from `std::bytes` to match the `Byte(u8)` and `OutOfBounds` results of `load_byte`. [Mutable byte views](../docs/mutable-byte-views.md)

Range interfaces use `offset` and `count` to specify a byte range. An empty range is valid when its offset equals the buffer length.

| Function | Result |
| --- | --- |
| `equal_byte_ranges(left, left_offset, right, right_offset, count) -> ByteRangeComparison` | `Equal`, `NotEqual`, or `OutOfBounds` |
| `starts_with_bytes(buffer, offset, count, needle, needle_offset, needle_count) -> ByteRangeComparison` | `Equal` if the needle range matches the beginning of the buffer range, `NotEqual` if it differs or is longer, or `OutOfBounds` if either range is invalid |
| `ends_with_bytes(buffer, offset, count, needle, needle_offset, needle_count) -> ByteRangeComparison` | Like `starts_with_bytes`, but matches at the end of the buffer range |
| `find_byte(buffer, offset, count, byte) -> FindByte` | `Found(u32)` with the absolute offset of the first match, `NotFound`, `OutOfBounds`, or `InvalidByte` |
| `find_last_byte(buffer, offset, count, byte) -> FindByte` | Like `find_byte`, but returns the absolute offset of the last match |
| `find_bytes(buffer, offset, count, needle, needle_offset, needle_count) -> FindBytes` | `Found(u32)` with the absolute offset of the first complete match, `NotFound`, or `OutOfBounds` if either range is invalid. A valid empty needle matches at `offset`. Embedded NUL bytes participate in the search |
| `find_last_bytes(buffer, offset, count, needle, needle_offset, needle_count) -> FindBytes` | Like `find_bytes`, but returns the absolute offset of the last complete match, including overlapping matches. A valid empty needle matches at `offset + count` |
| `append_bytes(destination, allocator, source, offset, count) -> AppendBytes` | `Complete`, `OutOfBounds`, `LimitExceeded`, or `AllocationFailed`. On failure, the destination retains its length and contents |
| `replace_byte_range(destination, allocator, offset, count, source, source_offset, source_count) -> AppendBytes` | Replaces the destination range with the source range and preserves the order of the remaining bytes. Returns the same variants as `append_bytes` and preserves the destination on failure |
| `append_str(destination, allocator, text: Str) -> AppendBytes` | Appends all UTF-8 bytes, including embedded NUL. Returns `Complete`, `LimitExceeded`, or `AllocationFailed`. On failure, the destination retains its length and contents |

`append_bytes` borrows the destination exclusively and the source through a shared borrow, and declares `allocate` and `foreign`. Comparison and search use shared borrows, declare `foreign`, and allocate no storage. A valid empty needle matches either edge of any valid buffer range, including an empty one. Prefix and suffix comparison include embedded NUL bytes.

`append_str` borrows the destination exclusively and declares `allocate` and `foreign`. Appending an empty string succeeds without allocating.

`replace_byte_range` uses the same borrow and effect requirements as `append_bytes`. A zero destination count inserts at `offset`. A zero source count deletes the destination range. Both ranges are validated even when empty.

`read_uint(buffer, offset, width, order) -> ReadUint` reads an unsigned integer occupying 1 through 8 bytes, using `ByteOrder::Little` or `ByteOrder::Big`. The result is `Value(u64)`, `InvalidWidth`, or `OutOfBounds`. It declares `foreign`.

`append_uint(buffer, allocator, value, width, order) -> AppendUint` uses the same widths and byte orders. It returns `Complete`, `InvalidWidth`, `ValueOutOfRange`, `LimitExceeded`, or `AllocationFailed`. It preserves the original buffer on failure and declares `allocate` and `foreign`.

### Editing and bulk operations

`byte_capacity` returns reserved capacity. `shrink_bytes` releases spare capacity and frees an empty buffer's allocation. `truncate_bytes` shortens the initialized prefix. `resize_bytes` can also extend it with a fill byte. `insert_byte` inserts before an offset, including the end, and `delete_byte_range` removes a checked range.

`copy_byte_range` copies within one buffer and accepts overlapping ranges. `fill_byte_range` and `reverse_byte_range` edit a checked range in place. `compare_bytes` returns lexicographic order over unsigned bytes. `split_bytes_off(buffer, allocator, offset, tail)` appends the suffix to `tail` and truncates the source on success. `trim_bytes(buffer, offset, count)` retains only the specified range.

`read_f32`, `read_f64`, `append_f32`, and `append_f64` preserve the IEEE 754 bits in the selected byte order. `fill_byte_view` consumes an exclusive byte view and fills it. `copy_byte_view` consumes two disjoint exclusive views and copies the complete source into the start of the destination. It returns `false` if the destination is too short.

## `std::base64`

`encode(destination, allocator, source, offset, count)` and `decode(destination, allocator, source, offset, count)` append the converted byte range to the destination. Both use the standard padded RFC 4648 alphabet. Decoding requires canonical padding and rejects whitespace and nonzero padding bits. Both return `Base64Result` with variants `Complete`, `OutOfBounds`, `InvalidEncoding` (decode), `LimitExceeded`, and `AllocationFailed`. Failure preserves the destination and a valid empty range appends nothing. Both declare `allocate` and `foreign`.

## `std::hex`

`encode(destination, allocator, source, offset, count, case)` appends two ASCII digits per input byte. Pass `HexCase::Lower` for `a` through `f` or `HexCase::Upper` for `A` through `F`. `decode(destination, allocator, source, offset, count)` accepts mixed-case digit pairs and rejects whitespace, prefixes such as `0x`, and odd-length input.

Both functions use the same borrows and effects as `std::bytes::append_bytes`. They return `HexResult` with variants `Complete`, `OutOfBounds`, `InvalidEncoding` (decode), `LimitExceeded`, and `AllocationFailed`. Failure preserves the destination. A valid empty range succeeds without allocating.

## `std::hash`

Each function takes a shared `ByteBuffer` borrow followed by `offset: u32` and `count: u32`. The result is `Value` carrying the hash or `OutOfBounds` for an invalid range. The functions declare `foreign` and allocate no storage.

| Function | Result type | Empty range value |
| --- | --- | --- |
| `crc32` (CRC-32/ISO-HDLC) | `Hash32` (`u32`) | `0` |
| `adler32` | `Hash32` (`u32`) | `1` |
| `fnv1a_64` | `Hash64` (`u64`) | `0xcbf29ce484222325` |

These are non-cryptographic algorithms for checksums and hashing. For cryptographic digests, use `std::crypto`.

## `std::crypto`

Import functions with paths such as `use std::crypto::sha256;`. Native builds that import this module require OpenSSL 3 or newer headers and `libcrypto`, which `ak build` links automatically. For an OpenSSL installation outside the default Clang search paths, set `CPATH` to its include directory and `LIBRARY_PATH` to its library directory.

| Function | Result |
| --- | --- |
| `sha256(destination, allocator, source, offset, count)` | Appends the 32 raw bytes of the SHA-256 digest |
| `sha512(destination, allocator, source, offset, count)` | Appends the 64 raw bytes of the SHA-512 digest |
| `hmac_sha256(destination, allocator, source, offset, count, key, key_offset, key_count)` | Appends the 32 raw bytes of an HMAC-SHA-256 tag |
| `append_random(destination, allocator, count)` | Appends `count` bytes from OpenSSL's cryptographically secure random generator |
| `timing_safe_equal(left, left_offset, right, right_offset, count)` | Returns `std::bytes::ByteRangeComparison`. For valid ranges, the comparison takes time independent of the byte values for a given `count` |

The append functions take an exclusive `ByteBuffer` borrow and a shared `Allocator` borrow. Input buffers and HMAC keys use shared `ByteBuffer` borrows. Each range must fit within the initialized length of its buffer. An empty range may start at the end of the buffer.

The append functions return `CryptoResult::Complete` on success. Errors preserve the destination's length and bytes. `OutOfBounds` indicates an invalid input range, `LimitExceeded` indicates that the resulting buffer length would exceed `u32`, `AllocationFailed` indicates an allocator failure, and `BackendError` indicates that OpenSSL could not complete the operation.

The hash and HMAC functions require `effects(allocate, foreign)`. Random generation requires `effects(allocate, block, foreign, io, nondeterministic)`. The timing-safe comparison requires `effects(foreign)`.

### Authenticated encryption

Both functions take `(destination, allocator, source, offset, count, key, key_offset, nonce, nonce_offset, aad, aad_offset, aad_count, algorithm)` and declare `effects(allocate, foreign)`.

| Function | Output appended on success |
| --- | --- |
| `aead_seal` | Ciphertext followed by a 16-byte authentication tag |
| `aead_open` | Plaintext from a source range that includes the tag |

| `AeadAlgorithm` variant | Key bytes read at `key_offset` |
| --- | --- |
| `Aes128Gcm` | 16 |
| `Aes192Gcm` | 24 |
| `Aes256Gcm` | 32 |
| `ChaCha20Poly1305` | 32 |

Each operation reads 12 nonce bytes at `nonce_offset`. Use a unique nonce for each seal operation under the same key and supply the same nonce and associated data when opening. The caller stores or transmits the nonce and associated data. Set `aad_count` to zero when there is no associated data. Empty plaintext is supported and produces a tag by itself.

`AeadResult` has the same variants as `CryptoResult` plus `AuthenticationFailed`. A sealed range shorter than the tag or a failed authentication returns `AuthenticationFailed`. All errors preserve the destination's length and bytes. Opening appends plaintext only after successful authentication.

### Signatures and key agreement

| Function | Result |
| --- | --- |
| `ed25519_public_key(destination, allocator, seed, seed_offset)` | Appends the 32-byte raw public key derived from a 32-byte private seed |
| `ed25519_sign(destination, allocator, source, offset, count, seed, seed_offset)` | Signs the message range with the 32-byte seed and appends a 64-byte raw signature |
| `ed25519_verify(source, offset, count, public_key, key_offset, signature, signature_offset)` | Verifies the message range using a 32-byte raw public key and a 64-byte raw signature |
| `x25519_public_key(destination, allocator, private_key, key_offset)` | Appends the 32-byte raw public key derived from a 32-byte private key |
| `x25519_derive(destination, allocator, private_key, key_offset, peer_public_key, peer_offset)` | Appends the 32-byte raw shared secret from the local private key and the peer's public key |

Use `append_random` to generate a fresh 32-byte Ed25519 seed or X25519 private key. Ed25519 uses the original message bytes, including empty messages. Verification returns `VerifyResult::Valid`, `InvalidSignature`, `OutOfBounds`, or `BackendError`. Use the X25519 shared secret as input to the key derivation function specified by your protocol. OpenSSL rejects peer keys that produce an all-zero shared secret, which is reported as `BackendError`.

These functions declare `effects(allocate, foreign)`. The functions with a destination return `CryptoResult` and preserve the destination's length and bytes on failure.

### Post-quantum key encapsulation and signatures

The post-quantum functions use an OpenSSL provider with the selected algorithm. The default provider in OpenSSL 3.5 and newer supplies all six parameter sets. An unavailable implementation returns `Unsupported`. [OpenSSL ML-KEM keys](https://docs.openssl.org/3.5/man7/EVP_PKEY-ML-KEM/) · [OpenSSL ML-DSA keys](https://docs.openssl.org/3.5/man7/EVP_PKEY-ML-DSA/)

| Algorithm variant | Private seed bytes | Raw public key bytes | Raw ciphertext or signature bytes |
| --- | ---: | ---: | ---: |
| `MlKemAlgorithm::MlKem512` | 64 | 800 | 768 |
| `MlKemAlgorithm::MlKem768` | 64 | 1184 | 1088 |
| `MlKemAlgorithm::MlKem1024` | 64 | 1568 | 1568 |
| `MlDsaAlgorithm::MlDsa44` | 32 | 1312 | 2420 |
| `MlDsaAlgorithm::MlDsa65` | 32 | 1952 | 3309 |
| `MlDsaAlgorithm::MlDsa87` | 32 | 2592 | 4627 |

| Function | Output on success |
| --- | --- |
| `ml_kem_keygen(public_key, seed, allocator, algorithm)` | Appends a fresh private seed and its corresponding public key to the two buffers |
| `ml_kem_public_key(destination, allocator, seed, seed_offset, algorithm)` | Appends the public key derived from the seed |
| `ml_kem_encapsulate(ciphertext, secret, allocator, public_key, key_offset, algorithm)` | Appends a fresh ciphertext and its 32-byte shared secret to the two buffers |
| `ml_kem_decapsulate(destination, allocator, ciphertext, ciphertext_offset, seed, seed_offset, algorithm)` | Appends a 32-byte shared secret |
| `ml_dsa_keygen(public_key, seed, allocator, algorithm)` | Appends a fresh private seed and its corresponding public key to the two buffers |
| `ml_dsa_public_key(destination, allocator, seed, seed_offset, algorithm)` | Appends the public key derived from the seed |
| `ml_dsa_sign(destination, allocator, source, offset, count, seed, seed_offset, context, context_offset, context_count, algorithm)` | Signs the message range and appends the raw signature |
| `ml_dsa_verify(source, offset, count, public_key, key_offset, signature, signature_offset, context, context_offset, context_count, algorithm)` | Returns `PqcVerifyResult::Valid` or `InvalidSignature` after checking the signature, or reports an input or backend error |

Keys, ciphertexts, and signatures occupy fixed-size ranges starting at the supplied offsets. The ML-KEM seed contains the 32-byte `d` followed by the 32-byte `z` from FIPS 203. Keep seeds and shared secrets private. Pass the shared secret to the key derivation specified by your protocol. ML-KEM uses implicit rejection. A full-length ciphertext that fails the internal check yields a different shared secret and can return `Complete`. The protocol authenticates the peer or confirms agreement as required. [NIST FIPS 203](https://csrc.nist.gov/pubs/fips/203/final)

ML-DSA signs the original message bytes in pure mode and accepts empty messages. Pass the same context byte range to signing and verification. A zero-length range selects the empty context, and the maximum context length is 255 bytes. [NIST FIPS 204](https://csrc.nist.gov/pubs/fips/204/final)

The functions that append return `PqcResult`. An error preserves the initialized bytes and lengths of all output buffers. `OutOfBounds` covers invalid ranges and contexts longer than 255 bytes. `LimitExceeded` covers a resulting length beyond `u32`, `AllocationFailed` covers allocator failures, and `BackendError` covers OpenSSL operation failures. Verification also returns `OutOfBounds`, `BackendError`, or `Unsupported` when applicable.

All ML-KEM functions and the ML-DSA key generation and signing functions declare `effects(allocate, block, foreign, io, nondeterministic)`. OpenSSL can use randomness for a consistency check when ML-KEM public key derivation and decapsulation import the seed. ML-DSA public key derivation and verification declare `effects(allocate, foreign)`.

## `std::unicode`

`utf8_validate(buffer, offset, count) -> ValidateUtf8` returns `Valid`, `InvalidUtf8(u32)`, or `OutOfBounds`. `utf8_count(buffer, offset, count) -> CountUtf8` returns `Count(u32)` on success and has the same failure variants. `InvalidUtf8` carries the absolute offset where the malformed or incomplete sequence starts. A valid empty range has zero code points. Both declare `foreign`.

`utf8_next(buffer, cursor, end) -> NextUtf8` reads one scalar from a shared `ByteBuffer` borrow. Pass the absolute byte offset through an exclusive borrow of a `u32`. `end` is the exclusive byte bound. `Codepoint(u32)` returns the scalar and advances the cursor by its encoded length. At `end`, the function returns `End`. A malformed or incomplete sequence returns `InvalidUtf8(u32)` with its starting offset. A cursor past `end` or an `end` past the buffer length returns `OutOfBounds`. Only `Codepoint` advances the cursor. The function declares `foreign`.

`append_utf8(buffer, allocator, codepoint) -> AppendUtf8` appends the UTF-8 encoding of a Unicode scalar value. It returns `Complete`, `InvalidCodepoint`, `LimitExceeded`, or `AllocationFailed`. Surrogates and values above U+10FFFF are invalid. Failure preserves the buffer. The function declares `allocate` and `foreign`.

## `std::fmt`

`parse_u64(buffer, offset, count, base) -> ParseU64` parses an unsigned integer from a byte range in a borrowed `ByteBuffer`. The base must be 2 through 36. The accepted digits are ASCII `0–9`, `a–z`, and `A–Z` when their digit values are below the base. The range must contain at least one digit and contain only digits. The result is `Value(u64)`, `OutOfBounds`, `InvalidBase`, `InvalidDigit`, or `Overflow`. Parsing declares `foreign` and uses no heap allocation.

`append_u64(buffer, allocator, value, base) -> AppendU64` appends the ASCII representation of a `u64` in base 2 through 36. It emits lowercase digits `a–z`, represents zero as `0`, and omits prefixes and padding. It returns `Complete`, `InvalidBase`, `LimitExceeded`, or `AllocationFailed`. Failure preserves the buffer length and contents. The function declares `allocate` and `foreign`.

The same integer operations are available for `u8`, `u16`, `u32`, and `usize`. Parsers check the destination type's range. `parse_bool` accepts the complete ASCII words `true` and `false`, which `append_bool` emits.

`parse_f32` and `parse_f64` consume a complete range using C-locale syntax. Underflow to zero and overflow return `OutOfRange`. `append_f32` and `append_f64` accept `FloatMode::General`, `Fixed` or `Scientific`. Fixed and scientific precision sets the number of decimal places. General precision sets the number of significant digits, with zero selecting 9 digits for `f32` or 17 for `f64`.

`append_field` pads a byte range to a minimum width with a fill byte and `Alignment::Left`, `Right` or `Center`. Center alignment puts odd padding on the right. `append_u64_field` applies the same layout to an integer and accepts optional `0b`, `0o`, or `0x` prefixes in bases 2, 8 and 16 respectively. `append_escaped` and `append_unescaped` encode and decode byte escapes for newline, carriage return, tab, backslash, double quote, and two-digit `\xHH` sequences. Formatting errors preserve the destination's contents and length.

## `std::net`

The native network library provides blocking TCP and UDP on Linux and macOS (x86-64 and arm64) and Windows x86-64 GNU. All targets use `SocketAddress` for IPv4 and IPv6 endpoints. Create empty owned handles with `empty_address`, `empty_tcp_stream`, `empty_tcp_listener`, and `empty_udp_socket`. Opening and binding require an empty socket handle. On failure it can be retried. Close consumes the handle even if closing reports an error. Use `release_address` to consume an address handle.

| Address operation | Result |
| --- | --- |
| `parse_address(address, host, port)` | Set an address from a numeric IP and a port from 0 to 65535. IPv6 literals are unbracketed and can include a scope. |
| `address_port(address)` | Return the port as `u32`. An empty address returns 0. |
| `same_address(left, right)` | Compare the address family, IP address, port, and IPv6 scope. Two empty addresses compare equal. |

| TCP operation | Result |
| --- | --- |
| `tcp_connect(stream, address)` | Connect to an endpoint with a nonzero port. |
| `tcp_connect_host(stream, host, port)` | Resolve a hostname or numeric address and try the resolved endpoints in order. The port must be nonzero. |
| `tcp_listen(listener, address)` | Bind and listen. Port 0 requests an ephemeral port. |
| `tcp_listener_local_address(listener, address)` | Store the bound endpoint, including its assigned port. |
| `tcp_accept(listener, stream)` | Wait for a connection and put it in an empty stream handle. If handle allocation fails, pending connections stay queued. |
| `tcp_read(stream, buffer, allocator, limit)` | Append up to `limit` bytes, capped at 64 KiB per call. Returns `Transferred(count)` for a read that may be shorter than the limit, or `EndOfStream` when the peer has finished sending. A zero limit returns `Transferred(0)` on an open stream without reading. |
| `tcp_write(stream, buffer, offset, length)` | Send from the specified byte range and return `Transferred(count)` with the number of bytes accepted. Retry any unwritten suffix separately. |
| `close_tcp_stream(stream)`, `close_tcp_listener(listener)` | Close and consume the handle. Closing an empty handle returns `Complete`. |

| UDP operation | Result |
| --- | --- |
| `udp_bind(socket, address)` | Bind the socket. Port 0 requests an ephemeral port. |
| `udp_local_address(socket, address)` | Store the bound endpoint, including its assigned port. |
| `udp_send_to(socket, address, buffer, offset, length)` | Send the supplied byte range as a single datagram to a nonzero port. An empty range sends an empty datagram. An oversized datagram returns `MessageTooLarge`. |
| `udp_recv_from(socket, sender, buffer, allocator, limit)` | Receive one datagram, store the sender, and append its bytes up to the supplied limit, capped at 65535. If the datagram exceeds the effective limit, return `Truncated(count)` for the bytes appended and discard the rest of that datagram. An empty datagram returns `Transferred(0)`, including with a zero limit. |
| `close_udp_socket(socket)` | Close and consume the handle. Closing an empty handle returns `Complete`. |

Socket setup, address parsing and lookup, and close return `NetResult`. TCP and UDP transfers return `NetTransfer`. Reads and receives preserve the existing buffer prefix, and allocation failures occur before data is consumed. Failed operations preserve output addresses. Blocking operations declare `block`, and close also declares `release`.

On Linux the [resolver](sys/linux_resolve.ak) recognizes dotted-decimal IPv4 and unbracketed IPv6, checks `/etc/hosts`, then uses the nameservers in `/etc/resolv.conf`. It tries A records before AAAA, follows aliases in a reply, and retries truncated UDP replies over TCP. It supports `search`, `domain`, `ndots`, `timeout`, `attempts`, `use-vc` and `no-aaaa`. It reads up to 8 KiB of resolver configuration and uses up to three nameservers. Linux name service switch plugins and custom `nsswitch.conf` policies are outside this implementation. Windows and macOS use the system resolver.

## `std::http`

The [HTTP/1.x parser](http/parser.ak) and [formatter](http/format.ak) are implemented in Akrilogos. The [client and server](http/tcp.ak) share the blocking socket implementation with `std::net`. The API parses HTTP/1.0 and HTTP/1.1, formats HTTP/1.1, and handles one exchange per connection. The multiplexed HTTPS client supports TLS over TCP for HTTP/2 and QUIC for HTTP/3.

| Interface | Behavior |
| --- | --- |
| `empty_head()`, `release_head(head)` | Create and consume an `own HttpHead`. A successful read replaces the previous head. |
| `version(head)`, `status(head)` | Return `HttpVersion::Unset`, `Http10`, `Http11`, `Http2`, or `Http3`, and the numeric status. An empty head or a request has status zero. |
| `append_method`, `append_target`, `append_reason`, `append_head_bytes` | Append a start-line field or the complete head to a destination buffer. Pass `(head, output, allocator)`. |
| `append_header(head, name, occurrence, output, allocator)` | Append a header value with surrounding optional whitespace removed. Header names are case-insensitive and duplicate fields are indexed in wire order, starting at zero. |
| `parse_request(input, head, body, allocator, limit)` | Parse one complete request from a shared `ByteBuffer` borrow. |
| `parse_response(input, head_only, head, body, allocator, limit)` | Parse one complete response. Set `head_only` when the request method was `HEAD`. |
| `format_request(output, allocator, method, target, host, headers, body)` | Append a request with `Host`, `Content-Length`, and `Connection: close`. The target is supplied in wire form, for example `"/items?limit=1"`. |
| `format_response(output, allocator, status, reason, headers, body, head_only)` | Append a final response. For a `HEAD` reply, pass the representation in `body` to compute `Content-Length` and set `head_only` to omit those bytes from the wire. Statuses 204 and 304 require an empty body. |
| `fetch(host, port, request, head, body, allocator, limit)` | Resolve the TCP peer, send the supplied request bytes, read the final response, and close the connection. `host` is the DNS name or numeric address of the peer. The wire `Host` field is supplied separately when the request is formatted. |
| `empty_listener()`, `listen(listener, host, port)`, `local_port(listener)`, `close_listener(listener)` | Create, bind, query, and consume an `own HttpListener`. Port zero requests an ephemeral port. `local_port` returns zero if querying the address fails. |
| `empty_connection()`, `accept(listener, connection)`, `receive_request(connection, head, body, allocator, limit)`, `respond(connection, response)`, `close_connection(connection)` | Accept into an empty `own HttpConnection`, read the request, send the formatted response, then consume the handle. Close the handle after a receive failure. If a response fails wire validation, it can be corrected and retried. |

Formatting takes `headers` as a `Str` with one complete CRLF-terminated line per extra field or an empty string. The formatter controls `Host`, `Content-Length`, `Transfer-Encoding`, and `Connection`, and rejects `Expect` and `Upgrade` in extra fields.

HTTP/1.x reading appends body bytes to the caller's buffer and applies `limit` to newly appended bytes. The head limit is 16 KiB including the start line and final CRLF. The reader handles content-length, chunked transfer coding, and close-delimited response bodies. It validates and discards trailers and skips informational responses before the final response. Requests without a length or transfer coding have an empty body. On failure, the saved head and byte buffer contents are preserved.

Import `HttpResult` from `std::http` to handle results. `Complete` indicates success. `InvalidMessage`, `Truncated`, `HeadTooLarge`, `BodyTooLarge`, and `Unsupported` describe protocol and size failures. `NotFound` indicates an absent field, including a field from the other message type. `InvalidState` indicates a handle that is empty, occupied, or out of sequence for the operation. `ResolutionFailed`, `IoError`, and `AllocationFailed` report native failures.

Parsing, formatting, and copying fields declare `allocate` and `foreign`. Live TCP operations declare `block`, `foreign`, `io`, and `nondeterministic`, and operations that create sockets or accumulate messages also declare `allocate`. Closing a socket also declares `release`. Creating empty handles declares `foreign`, and `release_head` declares `foreign` and `release`.

### Multiplexed HTTPS client

The [multiplexed client](http/client.ak) calls the libcurl multi API directly. Native builds that reach these calls need a linkable libcurl library. The compiler does not require curl headers. Both protocols require asynchronous DNS support (`AsynchDNS`). HTTP/2 requires libcurl 8.10.0 or later with HTTP/2 support. HTTP/3 requires libcurl 7.88.0 or later with HTTP/3 and a QUIC backend. Use `curl -V` to inspect the features of the curl installation linked against the same libcurl.

| Interface | Behavior |
| --- | --- |
| `empty_client()`, `close_client(client)` | Create an empty `own HttpClient` and consume it when finished. Closing releases connections and discards pending requests and uncollected results. |
| `open_client(client, protocol, ca_file, timeout_ms)` | Open a session with `HttpVersion::Http2` or `HttpVersion::Http3`. The protocol is mandatory and fixed for the session. An empty `ca_file` uses libcurl's default trust configuration. Pass a PEM CA bundle path for private certificates. Set a positive timeout in milliseconds for each transfer, including time spent waiting for a stream. Returns `Unsupported` if the linked library lacks the selected protocol or asynchronous DNS support. |
| `queue_request(client, url, method, headers, body, limit, id)` | Queue an HTTPS request and write its nonzero session-local ID into a mutable `u32` borrow. The request copies its inputs and limits the received body to `limit` bytes. Extra headers use CRLF-terminated lines. The URL determines the request authority. |
| `perform_requests(client)` | Drive all queued transfers to completion. Requests to the same host and port share one connection, with concurrency bounded by HTTP stream limits. Queue and perform more requests on the same session to reuse idle connections. |
| `take_response(client, id, head, body, allocator)` | Collect a completed result in any order. A successful transfer replaces the head and appends its body. An individual transfer failure returns its error and preserves the outputs. A pending request returns `InvalidState` and an unknown or collected ID returns `NotFound`. If appending a successful body fails, the completed result is available for another attempt. |

The client verifies the peer certificate and hostname. It returns the final response, including HTTP error statuses, and omits informational headers and trailers. The 16 KiB head limit applies to the textual header representation emitted by libcurl. `append_head_bytes` returns that representation, and `append_reason` returns `NotFound` for HTTP/2 and HTTP/3. Response bodies retain their content encoding.

The client uses the TLS group policy of the linked libcurl backend. With a backend that offers `X25519MLKEM768` by default and a peer that selects it, the connection uses hybrid X25519 and ML-KEM-768 key exchange. OpenSSL 3.5 offers this group by default. The HTTP/3 QUIC backend must also support the hybrid group for HTTP/3 connections. Peers can still negotiate classical groups. Hybrid key exchange protects the establishment of the session key, and certificate authentication follows the backend's separate signature policy. [OpenSSL 3.5 release notes](https://openssl-library.org/news/openssl-3.5-notes/index.html)

Run the multiplexing test with a libcurl build that supports both protocols, the OpenSSL CLI, and Python with `h2` and `aioquic` installed. Set `AK_HTTP_TEST_PYTHON` to the Python executable if the packages are installed in a virtual environment.

```sh
cargo test --locked --test stdlib_http_client multiplexes_http2_and_http3_on_a_single_connection -- --ignored
```

Run the handshake test with the OpenSSL CLI, Go 1.26 or newer, and a libcurl build with hybrid key exchange enabled for both HTTP/2 and HTTP/3. The test checks the actual group reported by each local TLS server and verifies compatibility with peers that only offer X25519.

```sh
cargo test --locked --test stdlib_http_client negotiates_hybrid_tls_and_connects_to_classical_only_peers -- --ignored
```

## `std::fs`

`empty_file() -> own File` creates an empty handle. Open, read, write, and flush the file through an exclusive borrow, then pass the handle to `close_file` to consume it. A path is the entire byte sequence in a `ByteBuffer` and resolves according to the host filesystem's rules. Empty paths and paths containing NUL return `InvalidPath`. Linux and macOS accept byte paths. Windows converts UTF-8 paths to UTF-16 and returns directory entry names as UTF-8.

| Function | Result |
| --- | --- |
| `open_read(file, path) -> OpenFile` | `Opened`, `AlreadyOpen`, `InvalidPath`, `NotFound`, `PermissionDenied`, `AllocationFailed`, or `IoError`. After an open failure, an empty handle can be retried, and an open handle retains its original file and position |
| `open_write(file, path) -> OpenFile` | Creates a file or truncates an existing file to zero bytes and opens it for writing. Uses the same open results and handle rules as `open_read` |
| `read_file_to_end(file, buffer, allocator, limit) -> ReadToEnd` | Uses the total length limit, prefix retention, and read resumption semantics of `std::io::read_to_end` |
| `read_file_bytes(file, buffer, allocator, count) -> ReadBytes` | Uses the read semantics of `std::io::read_bytes_from` |
| `write_file_bytes(file, buffer, offset, count) -> WriteFileBytes` | Returns `Complete`, `ShortWrite(u32)` with the number of bytes accepted, `OutOfBounds`, or `NotWritable`. An empty or read-only handle returns `NotWritable`; a valid empty range on a writable handle returns `Complete` |
| `flush_file(file) -> bool` | Flushes a writable handle's buffered output. Returns `false` on a flush failure or when the handle is empty or read-only |
| `seek_file_to(file, offset) -> SeekFile` | Seeks to the specified unsigned byte offset from the start of the file |
| `seek_file_from_end(file, distance) -> SeekFile` | Seeks the specified unsigned number of bytes backward from EOF. Zero selects EOF |
| `file_position(file) -> FilePosition` | Returns `Offset(u64)` with the stream's logical byte position, accounting for buffering |
| `close_file(file: own File) -> bool` | Returns `true` if it closes the file successfully or consumes an empty handle. If closing fails, it returns `false` and still consumes the handle |

Import `ReadToEnd` and `ReadBytes` from `std::io` for pattern matching. Reading from an empty or write-only handle returns `IoError`, including for a zero-length request. Buffered write counts record bytes accepted by the stream. Check the result of `flush_file` or `close_file` to detect errors writing buffered output.

`empty_file` declares `foreign`. Opening and reading declare `allocate`, `block`, `foreign`, `io`, and `nondeterministic`. Writing and flushing declare `block`, `foreign`, `io`, and `nondeterministic`. Closing also declares `release`.

Positioning operations use an exclusive borrow and declare `block`, `foreign`, `io`, and `nondeterministic`. Seek success returns `Complete`, clears EOF, and may flush pending writes. All three positioning operations can return `NotOpen`, `NotSeekable`, `OutOfRange`, or `IoError`.

### Filesystem operations

`open_append` creates a file if needed and writes at EOF. `open_read_write` requires an existing file and enables reads and writes from the current position. `open_append_read` supports reads and sends writes to EOF. `truncate_file` changes the file size while preserving the logical position. `sync_file` flushes pending writes and calls `fsync` or `FlushFileBuffers`.

`copy_file` copies a regular file into a new or existing destination. A copy to the same inode returns `SameFile`. Other copy errors can leave a partial destination. `rename_path` and `move_file` use the filesystem's rename operation and report `CrossDevice` when the paths are on different filesystems. `remove_file` unlinks a path and `remove_dir` removes an empty directory. `create_dir` creates one directory, while `create_dir_all` also creates missing parents and accepts existing directories.

`path_exists` checks whether metadata is available. `path_metadata` returns the entry type, size in bytes, and modification time as Unix seconds in an `f64`. It reports the metadata of a symbolic link itself. To enumerate a directory, use `empty_directory`, `open_directory`, `next_directory` and `close_directory`. Each successful `next_directory` replaces the destination buffer with the entry's raw name. Iteration skips `.` and `..` and reports `FsResult::End` at EOF.

## `std::collections`

Collections are owned resources that require explicit release. Collection APIs require `Scalar` because their native storage uses one 64-bit slot per key or value. This accepts `bool`, unsigned integers, `usize`, `f32`, `f64`, and `unit`. A generic wrapper that calls these APIs can use `T: Scalar` or a narrower numeric bound. For example, `empty_array_list[u32]()` creates an `own ArrayList[u32]`. Queries use shared borrows, and modifications use exclusive borrows. Creating an empty collection allocates no storage. After its first allocation, the collection retains the allocator state required for growth and release.

| Type | Creation and release | Basic operations |
| --- | --- | --- |
| `ArrayList[T]` | `empty_array_list`, `release_array_list` | `array_list_len(list)` returns the element count. `array_list_reserve(list, allocator, capacity)` reserves total capacity, and `array_list_append(list, allocator, value)` appends an element. `array_list_get(list, index, output)` reads by zero-based index, and `array_list_pop(list, output)` removes the last element. Use `len` and `get` to traverse the list in order. |
| `HashMap[K, V]` | `empty_hash_map`, `release_hash_map` | `hash_map_len(map)` returns the key count. `hash_map_put(map, allocator, key, value)` inserts or overwrites, `hash_map_get(map, key, output)` looks up an entry, `hash_map_remove(map, key)` removes an entry, and `hash_map_next(map, cursor, key, value)` reads keys and values one entry at a time. Scalar keys are compared by value. |
| `StringHashMap[V]` | `empty_string_hash_map`, `release_string_hash_map` | `string_hash_map_len`, `string_hash_map_put`, `string_hash_map_get`, and `string_hash_map_remove` follow the argument order of the scalar-key versions and use a shared borrow of a `ByteBuffer` for the key. `string_hash_map_next(map, cursor, key, allocator, value)` copies the next entry's key into the caller's buffer and writes out the value. |

Floating-point hash keys use their IEEE 754 bit patterns for equality, so positive and negative zero are distinct keys. Array list sorting and lower-bound searches order floating-point values by those bit patterns interpreted as unsigned integers.

String keys are compared by their full byte contents and can be empty or contain NUL. The map copies the bytes when inserting a new key, so the caller can modify or release the input buffer afterward. Iteration uses a caller-supplied `u32` cursor starting at zero. Iteration order is unspecified. Restart at zero after modifying the map.

| Interface | Behavior |
| --- | --- |
| `array_list_insert(list, allocator, index, value) -> bool` | Inserts before the given index and shifts later elements to the right. An index equal to the length appends. Failure preserves the list |
| `array_list_ordered_remove(list, index, output) -> bool` | Writes the removed element to `output` and shifts later elements to the left. An invalid index preserves the list and output |
| `array_list_capacity(list) -> u32` | Returns the total capacity |
| `array_list_clear(list) -> unit` | Removes all elements and retains capacity |
| `array_list_sort(list) -> unit` | Sorts in ascending order in place with heapsort and no allocation. Boolean order is false before true |
| `array_list_lower_bound(list, value) -> u32` | On an ascending list, returns the index of the first element greater than or equal to the value, or the length if every element is smaller. Runs in logarithmic time |
| `hash_map_reserve(map, allocator, capacity) -> bool`, `string_hash_map_reserve(map, allocator, capacity) -> bool` | Reserve room for at least the given total entry count. Failure preserves existing entries. Successful growth may change iteration order. Inserting a new string key may still allocate its copied bytes |

The basic operations in the table return `bool`, except for length queries and string map iteration. Depending on the operation, `false` indicates allocation or capacity failure, an out-of-bounds index, an empty collection, a missing key, or the end of iteration. String map iteration returns `StringHashMapNext::Entry`, `End`, or `AllocationFailed`. Failed operations preserve existing data and output parameters. Reaching the end of iteration preserves the cursor and output parameters.

All operations declare `foreign`. Reserving, appending, inserting, and iterating over string maps also declare `allocate`. Releasing collections and removing string keys also declare `release`.

### Additional collection operations

`array_list_set` replaces an element by index. `array_list_truncate` shortens the list and `array_list_reverse` reverses it in place. `array_list_swap_remove` returns the removed element and moves the final element into its slot in constant time. `array_list_extend` appends all elements from a second list.

Both map types provide `contains`, `clear` and `capacity` with their respective prefixes. Clearing retains space for entries and frees the copied keys in a string map. The capacity reports how many entries fit before the table must grow.

| Type | Operations |
| --- | --- |
| `HashSet[T]` | `empty_hash_set`, `release_hash_set`, `hash_set_len`, `hash_set_insert`, `hash_set_remove`, and `hash_set_contains`. Duplicate inserts succeed and retain a single element. Union, intersection and difference replace an exclusively borrowed destination on success. |
| `Deque[T]` | `empty_deque`, `release_deque`, `deque_len`, `deque_push_front`, `deque_push_back`, `deque_pop_front`, and `deque_pop_back`. Insertions take an allocator and pops write into an output parameter. |
| `BinaryHeap[T]` | `empty_binary_heap`, `release_binary_heap`, `binary_heap_len`, `binary_heap_push`, `binary_heap_peek`, and `binary_heap_pop`. Push takes a `u64` priority and a value. Peek and pop write out the largest priority and its value, with unspecified order for ties. |

## Native dependencies

`std::io`, `std::bytes`, `std::fs`, `std::net` and HTTP/1.x in `std::http` share the [platform modules](sys/) and require no C adapters. Other modules, including collections, codecs and processes, still use [runtime.c](runtime.c). `std::crypto` and `std::compress` require target-compatible OpenSSL and zlib development files. The optional HTTP/2 and HTTP/3 session functions in `std::http` use libcurl. When linking `build --emit-llvm` output manually, supply the adapters and libraries required by the imported modules. [Native I/O and linking](../docs/modules-and-abi.md#native-io-and-linking)

## `std::process`

On Linux x86-64 and Windows x86-64 with MinGW-w64, programs can start child processes by path. The first argument serves as both the executable path and `argv[0]`. Other arguments are passed in the order they were added. Empty arguments and arguments containing spaces are supported. The path resolves relative to the current working directory. The child inherits the current environment and standard streams. Arguments are passed directly to the executable. The caller controls PATH lookup and shell expansion.

| Interface | Result |
| --- | --- |
| `empty_command()` | Returns an empty `own Command` |
| `push_arg(command, allocator, arg)` | Copies the borrowed `ByteBuffer` into the command. Returns `Added`, `ContainsNul`, or `AllocationFailed`. On failure, the original argument list is preserved |
| `release_command(move(command))` | Releases the argument list. The list can be released once the spawn call returns |
| `empty_child()` | Returns an empty `own Child` |
| `spawn(command, child)` | Takes a shared borrow of the command and an exclusive borrow of the child handle. Returns `Started`, `AlreadyRunning`, `InvalidProgram`, or `Failed(u32)` with a POSIX error code on Linux or a Win32 error code on Windows. On failure, the original handle is preserved |
| `spawn_in(command, child, directory)` | Like `spawn`, with a borrowed `ByteBuffer` specifying the child's working directory. A relative executable path resolves from that directory. Returns a platform error for an empty path or a path containing NUL |
| `wait(move(child))` | Consumes the handle and waits for the child to exit. Returns `Empty`, `Exited(u32)`, `Signaled(u32)`, or `Failed(u32)` with the platform error code |
| `try_wait(child)` | Takes an exclusive borrow. Returns `ChildPoll::Running` immediately if the child is still running. Otherwise reports `Empty`, `Exited(u32)`, `Signaled(u32)`, or `Failed(u32)` |
| `kill(child)` | Takes an exclusive borrow, sends `SIGKILL` to a running child, and waits for it to exit. Returns the child's exit status as `ChildExit`, including its original exit status if it already finished |

`try_wait` and `kill` clear the handle after reaping the child. Other failures leave it available for retry. Windows reports process termination through its exit code and does not produce `Signaled`. `kill` terminates a Windows child process. An empty handle can be reused with `spawn` or `spawn_in`. `AlreadyRunning` means the handle still holds a previously started child, including a child that has exited and is awaiting collection.

`spawn` and `spawn_in` require `effects(allocate, block, foreign, io, nondeterministic, spawn)`. `wait` and `kill` require `effects(block, foreign, nondeterministic, release, sync)`. `try_wait` requires `effects(foreign, nondeterministic, release, sync)`.

## `std::thread`

On native Linux, macOS, and Windows x86-64 GNU targets, use `&worker` to turn an effect-free Akrilogos function into a thread entry point. It takes one `u32` by value and returns one `u32`. A caller can start multiple threads with independent handles before the first join.

| Interface | Result |
| --- | --- |
| `empty_thread()` | Returns an empty `own Thread` |
| `spawn(thread, allocator, entry, input)` | Takes an exclusive borrow of the thread handle and a shared borrow of the allocator. Passes the `ThreadEntry` and input by value. Returns `Started`, `AlreadyRunning`, or `Failed(u32)` with a POSIX error code. On failure, the original handle is preserved |
| `spawn_with_stack(thread, allocator, entry, input, stack_size)` | Like `spawn`, with a stack size in bytes as a `usize`. Zero selects the platform default. An invalid size returns `Failed(u32)` with the POSIX error code |
| `status(thread)` | Takes a shared borrow and returns `Empty`, `Running`, or `Finished` without blocking or consuming the handle. `Finished` means the entry function returned and the result is ready. The native thread may still be exiting |
| `join(move(thread))` | Consumes the handle and waits for the thread to finish. Returns `Empty`, `Returned(u32)`, or `Failed(u32)` with a POSIX error code |
| `detach(thread)` | Takes an exclusive borrow. Returns `Detached` and clears the handle on success. The last owner releases the thread record and any unclaimed buffer. An empty handle returns `Empty`. A failure returns `Failed(u32)` and preserves the handle |

`spawn` and `spawn_with_stack` require `effects(allocate, foreign, nondeterministic, spawn)`. `status` requires `effects(foreign, nondeterministic, sync)`. `join` requires `effects(block, foreign, nondeterministic, release, sync)`. `detach` requires `effects(foreign, nondeterministic, release)`. `AlreadyRunning` means the handle still holds a previously started thread, including when its entry function has finished. Call `join` to get its result or `detach` to let it finish independently. A cleared thread handle can be reused. See the [native concurrency specification](../docs/native-concurrency.md) for synchronization guarantees, failed joins, and release responsibilities.

### Owned buffers

`empty_buffer_thread()` creates an `own BufferThread`. Pass a `BufferThreadEntry` and an exclusive borrow of a buffer slot to `spawn_buffer` or `spawn_buffer_with_stack`. A successful start transfers ownership of the buffer to the worker and empties the slot. A failed start or `AlreadyRunning` preserves the input.

`join_buffer(move(thread), output)` takes an exclusive borrow of the output slot. On `Returned` it releases the previous buffer in that slot and stores the worker's result there. On `Empty` or `Failed(u32)` the output stays intact. `buffer_status` observes completion without consuming the handle. `detach_buffer` clears the handle on success and the runtime releases the worker's returned buffer.

### Scoped calls and shared state

`parallel_u32(entry, left, right)` passes separate exclusive `u32` borrows to a scoped entry. One invocation runs on a native worker and the other runs on the caller's thread. It returns `Completed` after both return, or `Failed(u32)` if the worker could not be started. No entry is invoked if creation fails.

`parallel_atomic_u32(entry, atomic)` runs both invocations with a shared borrow of the same `AtomicU32` and uses the same completion rules. Create the handle with `new_atomic_u32(allocator, initial)` and consume it with `release_atomic_u32`. `atomic_u32_load` returns the current value. `atomic_u32_fetch_add` adds with unsigned wraparound and returns the previous value. Both operations use sequentially consistent ordering and return `Empty` if allocation failed.

`parallel_mutex_u32(entry, mutex)` shares a `MutexU32` between the two invocations. Use `new_mutex_u32(allocator, initial)` and `release_mutex_u32` to manage the handle. `mutex_u32_with(mutex, entry)` runs a `ScopedThreadEntry` while it holds the lock. The entry takes an exclusive borrow of the protected value and returns `unit`. `mutex_u32_load` reads the value under the same lock. Operations on an unavailable handle return `Failed(ENOMEM)`.

`parallel_channel_u32(left, right, channel)` runs two independently selected callbacks with shared access to one channel. `new_channel_u32(allocator)` creates a single-slot channel. `channel_u32_try_send` returns `Sent` or `Full`. `channel_u32_try_receive` removes a value and returns `Received(u32)`, or returns `Empty` when there is no message. Both operations use sequentially consistent atomic operations and return `Unavailable` if allocation failed. `release_channel_u32` consumes the handle.

## `std::math` vector, matrix, and geometry APIs

Construct `Vec2f32`, `Vec3f32`, and `Vec4f32` with `vec2`, `vec3`, and `vec4`. Arithmetic accepts two vectors of the same type or a vector and a matching scalar in either order. See [operators and precedence](../docs/syntax.md#operators-and-precedence).

| Operation | Result |
| --- | --- |
| `dot2(a, b)`, `dot3(a, b)`, `dot4(a, b)` | Sum of component products as an `f32` |
| `cross3(a, b)` | Right-handed three-dimensional cross product |
| `length2(v)`, `length3(v)`, `length4(v)` | Euclidean length, with `effects(foreign)` |
| `normalize2(v)`, `normalize3(v)`, `normalize4(v)` | `v / length` or a zero vector for zero length, with `effects(foreign)` |
| `lerp2(a, b, t)`, `lerp3(a, b, t)`, `lerp4(a, b, t)` | `a + (b - a) * t` |

`matrix2(m00, m01, m10, m11)` takes the entries of a `Matrix2f32` in row order. `matrix2_mul(a, b)` and `a @ b` compute the same matrix product. Use `a * b` for component multiplication. Given a `Vec2f32` named `v`, `a @ v` multiplies by a column vector and `v @ a` multiplies by a row vector.

The module also exports points, segments, planes, and AABBs. The `std::vec`, `std::matrix`, and `std::geometry` paths remain available for compatibility. Use constructors and operations from the same module because their struct types have separate declarations.

## `std::slice` and `std::array`

Use `&[T]` and `&mut [T]` to borrow contiguous elements. Borrow an array with `borrow` or `borrow_mut`. The built-ins `slice_from_ref`, `slice_from_mut`, `slice_len`, `slice_subslice`, `split_slice_at`, `slice_fill` and `slice_copy` need no import. See the [slice guide](../docs/slices.md) and [runnable example](../examples/slices.ak).

Import `slice_is_empty` and `slice_chunk_count` from `std::slice` for queries on shared slices of any element type. The chunk count includes the final partial chunk. An empty view or a chunk size of zero yields zero. The legacy `SliceU32` helpers manipulate integer descriptors only.

## `std::result`
Provides `Option`, `Result`, and the common `Error` variants, together with query and fallback helpers.

## `std::alloc`
Provides arena and object-pool bookkeeping values, alignment rounding, and batch-release hooks.
