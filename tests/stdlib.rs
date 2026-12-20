#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "support/sanitizers.rs"]
mod sanitizers;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "support/allocator.rs"]
mod allocator;

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const COMPILER: &str = env!("CARGO_BIN_EXE_ak");

fn compiler(directory: &Path) -> Command {
    let mut command = Command::new(COMPILER);
    command.current_dir(directory);
    command
}

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn searches_byte_ranges_backwards_and_matches_their_edges() {
    use std::fmt::Write as _;

    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory = std::env::temp_dir().join(format!(
        "akrilogos-stdlib-byte-search-{}",
        std::process::id()
    ));
    fs::create_dir(&directory).unwrap();
    let source = r#"
use std::bytes::AppendBytes;
use std::bytes::ByteRangeComparison;
use std::bytes::FindByte;
use std::bytes::FindBytes;
use std::bytes::append_str;
use std::bytes::empty_byte_buffer;
use std::bytes::ends_with_bytes;
use std::bytes::find_last_byte;
use std::bytes::find_last_bytes;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::starts_with_bytes;
use std::bytes::system_allocator;
use std::num::eq_u32;

fn byte_result(result: FindByte) -> u32 {
    match result {
        .Found(offset) { return offset; }
        .NotFound { return 10u32; }
        .OutOfBounds { return 11u32; }
        .InvalidByte { return 12u32; }
    }
}

fn bytes_result(result: FindBytes) -> u32 {
    match result {
        .Found(offset) { return offset; }
        .NotFound { return 10u32; }
        .OutOfBounds { return 11u32; }
    }
}

fn compare_result(result: ByteRangeComparison) -> u32 {
    match result {
        .Equal { return 0u32; }
        .NotEqual { return 1u32; }
        .OutOfBounds { return 2u32; }
    }
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    let empty: own ByteBuffer = empty_byte_buffer();
    var status = 0u32;
    region 'write {
        match append_str['write, 'write](borrow_mut['write](buffer), borrow['write](allocator), "xaaa\0a\0z") {
            .Complete {}
            .OutOfBounds { status = 1u32; }
            .LimitExceeded { status = 1u32; }
            .AllocationFailed { status = 1u32; }
        }
    }
    region 'r {
        let b = borrow['r](buffer);
        let e = borrow['r](empty);
        CHECKS
    }
    release_byte_buffer(move(empty));
    release_byte_buffer(move(buffer));
    release_allocator(move(allocator));
    return status;
}
"#;
    let mut checks = String::new();
    for (index, (function, result, args, expected)) in [
        ("find_last_byte", "byte_result", "b, 1, 5, 97", 5),
        ("find_last_byte", "byte_result", "b, 1, 5, 0", 4),
        ("find_last_byte", "byte_result", "b, 0, 8, 120", 0),
        ("find_last_byte", "byte_result", "e, 0, 0, 0", 10),
        ("find_last_byte", "byte_result", "b, 1, 2, 0", 10),
        ("find_last_byte", "byte_result", "b, 1, 2, 256", 12),
        ("find_last_byte", "byte_result", "b, 8, 1, 256", 11),
        ("find_last_bytes", "bytes_result", "b, 1, 3, b, 1, 2", 2),
        ("find_last_bytes", "bytes_result", "b, 1, 6, b, 3, 2", 5),
        ("find_last_bytes", "bytes_result", "b, 0, 3, b, 0, 2", 0),
        ("find_last_bytes", "bytes_result", "b, 1, 5, e, 0, 0", 6),
        ("find_last_bytes", "bytes_result", "e, 0, 0, e, 0, 0", 0),
        ("find_last_bytes", "bytes_result", "b, 0, 1, b, 1, 2", 10),
        ("find_last_bytes", "bytes_result", "b, 1, 3, b, 4, 2", 10),
        (
            "find_last_bytes",
            "bytes_result",
            "b, 8, 4294967295, e, 0, 0",
            11,
        ),
        ("find_last_bytes", "bytes_result", "b, 0, 8, b, 9, 0", 11),
        ("starts_with_bytes", "compare_result", "b, 4, 3, b, 4, 2", 0),
        ("starts_with_bytes", "compare_result", "b, 4, 3, b, 5, 2", 1),
        ("starts_with_bytes", "compare_result", "b, 4, 1, b, 4, 2", 1),
        ("starts_with_bytes", "compare_result", "e, 0, 0, e, 0, 0", 0),
        ("starts_with_bytes", "compare_result", "b, 9, 0, e, 0, 0", 2),
        ("ends_with_bytes", "compare_result", "b, 4, 3, b, 3, 2", 0),
        ("ends_with_bytes", "compare_result", "b, 4, 3, b, 4, 2", 1),
        ("ends_with_bytes", "compare_result", "b, 1, 1, b, 4, 2", 1),
        ("ends_with_bytes", "compare_result", "b, 4, 3, e, 0, 0", 0),
        ("ends_with_bytes", "compare_result", "b, 4, 3, b, 8, 1", 2),
    ]
    .into_iter()
    .enumerate()
    {
        let args = args
            .split(", ")
            .map(|arg| match arg {
                "b" | "e" => arg.into(),
                _ => format!("{arg}u32"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let regions = if function == "find_last_byte" {
            "'r"
        } else {
            "'r, 'r"
        };
        writeln!(checks,
            "if eq_u32({result}({function}[{regions}]({args})), {expected}u32) {{}} else {{ status = {}u32; }}",
            index + 2
        ).unwrap();
    }
    fs::write(directory.join("main.ak"), source.replace("CHECKS", &checks)).unwrap();
    let built = compiler(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let status = Command::new(directory.join("program")).status().unwrap();
    assert!(status.success(), "{status}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn appends_text_and_handles_textual_and_binary_integers() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-fmt-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let source = r#"
use std::bytes::AppendBytes;
use std::bytes::AppendUint;
use std::bytes::ByteOrder;
use std::bytes::FindBytes;
use std::bytes::ReadUint;
use std::bytes::append_str;
use std::bytes::append_uint;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::find_bytes;
use std::bytes::read_uint;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::fmt::AppendU64;
use std::fmt::ParseU64;
use std::fmt::append_u64;
use std::fmt::parse_u64;
use std::num::eq_u32;
use std::num::eq_u64;

fn result_code(result: ParseU64, expected: u64) -> u32 {
    match result {
        .Value(value) {
            if eq_u64(value, expected) { return 0u32; } else { return 5u32; }
        }
        .OutOfBounds { return 1u32; }
        .InvalidBase { return 2u32; }
        .InvalidDigit { return 3u32; }
        .Overflow { return 4u32; }
    }
}

fn check_find['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    match find_bytes['b, 'b](buffer, 1u32, 25u32, buffer, 2u32, 2u32) {
        .Found(offset) {
            if eq_u32(offset, 2u32) {} else { return 30u32; }
        }
        .NotFound { return 31u32; }
        .OutOfBounds { return 32u32; }
    }
    match find_bytes['b, 'b](buffer, 26u32, 0u32, buffer, 26u32, 0u32) {
        .Found(offset) {
            if eq_u32(offset, 26u32) {} else { return 33u32; }
        }
        .NotFound { return 34u32; }
        .OutOfBounds { return 35u32; }
    }
    match find_bytes['b, 'b](buffer, 1u32, 2u32, buffer, 2u32, 2u32) {
        .Found(offset) { return 36u32; }
        .NotFound {}
        .OutOfBounds { return 37u32; }
    }
    match find_bytes['b, 'b](buffer, 0u32, 26u32, buffer, 26u32, 4294967295u32) {
        .Found(offset) { return 38u32; }
        .NotFound { return 39u32; }
        .OutOfBounds { return 0u32; }
    }
}

fn check_binary['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    var buffer: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'w {
        match append_uint['w, 'a](borrow_mut['w](buffer), allocator, 66051u64, 3u32, ByteOrder::Big) {
            .Complete {}
            .InvalidWidth { status = 1u32; }
            .LimitExceeded { status = 1u32; }
            .AllocationFailed { status = 1u32; }
            .ValueOutOfRange { status = 1u32; }
        }
    }
    region 'w {
        match append_uint['w, 'a](borrow_mut['w](buffer), allocator, 256u64, 1u32, ByteOrder::Little) {
            .Complete { status = 2u32; }
            .InvalidWidth { status = 2u32; }
            .LimitExceeded { status = 2u32; }
            .AllocationFailed { status = 2u32; }
            .ValueOutOfRange {}
        }
    }
    region 'r {
        let view: &'r ByteBuffer = borrow['r](buffer);
        if eq_u32(byte_len['r](view), 3u32) {} else { status = 3u32; }
        if eq_u32(byte_at['r](view, 0u32), 1u32) {} else { status = 4u32; }
        match read_uint['r](view, 0u32, 3u32, ByteOrder::Little) {
            .Value(value) {
                if eq_u64(value, 197121u64) {} else { status = 5u32; }
            }
            .InvalidWidth { status = 6u32; }
            .OutOfBounds { status = 7u32; }
        }
        match read_uint['r](view, 1u32, 3u32, ByteOrder::Big) {
            .Value(value) { status = 8u32; }
            .InvalidWidth { status = 9u32; }
            .OutOfBounds {}
        }
        match read_uint['r](view, 0u32, 0u32, ByteOrder::Big) {
            .Value(value) { status = 15u32; }
            .InvalidWidth {}
            .OutOfBounds { status = 16u32; }
        }
    }
    region 'w {
        match append_uint['w, 'a](borrow_mut['w](buffer), allocator, 72623859790382856u64, 8u32, ByteOrder::Little) {
            .Complete {}
            .InvalidWidth { status = 17u32; }
            .LimitExceeded { status = 17u32; }
            .AllocationFailed { status = 17u32; }
            .ValueOutOfRange { status = 17u32; }
        }
    }
    region 'r {
        let view: &'r ByteBuffer = borrow['r](buffer);
        if eq_u32(byte_at['r](view, 3u32), 8u32) {} else { status = 18u32; }
        match read_uint['r](view, 3u32, 8u32, ByteOrder::Little) {
            .Value(value) {
                if eq_u64(value, 72623859790382856u64) {} else { status = 19u32; }
            }
            .InvalidWidth { status = 19u32; }
            .OutOfBounds { status = 19u32; }
        }
    }
    release_byte_buffer(move(buffer));
    return status;
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'append {
        match append_str['append, 'append](borrow_mut['append](buffer), borrow['append](allocator), "é\0fF18446744073709551616z") {
            .Complete {}
            .OutOfBounds { status = 10u32; }
            .LimitExceeded { status = 11u32; }
            .AllocationFailed { status = 12u32; }
        }
    }
    region 'read {
        let input: &'read ByteBuffer = borrow['read](buffer);
        if eq_u32(byte_at['read](input, 0u32), 195u32) {} else { status = 13u32; }
        if eq_u32(byte_at['read](input, 2u32), 0u32) {} else { status = 14u32; }
        CHECKS
        if eq_u32(status, 0u32) {
            status = check_find['read](input);
        } else {}
    }
    FORMAT_CHECKS
    release_byte_buffer(move(buffer));
    if eq_u32(status, 0u32) {
        region 'binary {
            status = check_binary['binary](borrow['binary](allocator));
        }
    } else {}
    release_allocator(move(allocator));
    return status;
}
"#;
    let mut checks = String::new();
    for (index, (offset, count, base, value, code)) in [
        (3, 2, 16, 255, 0),
        (5, 19, 10, 1_844_674_407_370_955_161u64, 0),
        (5, 20, 10, 0, 4),
        (25, 1, 36, 35, 0),
        (25, 1, 35, 0, 3),
        (25, 2, 10, 0, 1),
        (26, 0, 10, 0, 3),
        (3, 2, 37, 0, 2),
        (2, 1, 10, 0, 3),
    ]
    .into_iter()
    .enumerate()
    {
        use std::fmt::Write as _;
        writeln!(
            checks,
            "if eq_u32(result_code(parse_u64['read](input, {offset}u32, {count}u32, {base}u32), {value}u64), {code}u32) {{}} else {{ status = {}u32; }}",
            index + 20
        )
        .unwrap();
    }
    let mut format_checks = String::new();
    let mut offset = 26;
    let max_binary = "1".repeat(64);
    for (base, value, digits) in [
        (2, u64::MAX, Some(max_binary.as_str())),
        (10, u64::MAX, Some("18446744073709551615")),
        (16, 0, Some("0")),
        (36, u64::MAX, Some("3w5e11264sgsf")),
        (1, 9, None),
        (37, 9, None),
    ] {
        use std::fmt::Write as _;
        let (complete, invalid) = if digits.is_some() {
            ("", "status = 40u32;")
        } else {
            ("status = 41u32;", "")
        };
        writeln!(
            format_checks,
            "region 'w {{
                match append_u64['w, 'w](borrow_mut['w](buffer), borrow['w](allocator), {value}u64, {base}u32) {{
                    .Complete {{ {complete} }}
                    .InvalidBase {{ {invalid} }}
                    .LimitExceeded {{ status = 42u32; }}
                    .AllocationFailed {{ status = 43u32; }}
                }}
            }}
            region 'r {{
                let view: &'r ByteBuffer = borrow['r](buffer);"
        )
        .unwrap();
        if let Some(digits) = digits {
            writeln!(format_checks, "if eq_u32(result_code(parse_u64['r](view, {offset}u32, {}u32, {base}u32), {value}u64), 0u32) {{}} else {{ status = 44u32; }}", digits.len()).unwrap();
            for byte in digits.bytes() {
                writeln!(format_checks, "if eq_u32(byte_at['r](view, {offset}u32), {byte}u32) {{}} else {{ status = 45u32; }}").unwrap();
                offset += 1;
            }
        }
        writeln!(
            format_checks,
            "if eq_u32(byte_len['r](view), {offset}u32) {{}} else {{ status = 46u32; }}\n}}"
        )
        .unwrap();
    }
    fs::write(
        directory.join("main.ak"),
        source
            .replace("FORMAT_CHECKS", &format_checks)
            .replace("CHECKS", &checks),
    )
    .unwrap();
    let built = compiler(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let status = Command::new(directory.join("program")).status().unwrap();
    assert!(status.success(), "{status}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn resolves_standard_imports_and_checks_their_contracts() {
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-check-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("std.ak"),
        "pub fn answer() -> u32 { return 42u32; }",
    )
    .unwrap();
    fs::write(
        directory.join("child.ak"),
        "use std::num::max_u32; pub fn value() -> u32 { return max_u32(0u32, 42u32); }",
    )
    .unwrap();
    fs::write(directory.join("main.ak"), "mod std; mod child; use std::answer; use child::value; fn main() -> u32 { return add_wrapping_u32(answer(), value()); }").unwrap();
    let checked = compiler(&directory)
        .args(["check", "main.ak"])
        .output()
        .unwrap();
    assert!(checked.status.success(), "{checked:?}");

    for (source, diagnostic) in [
        (
            "use std::io::read_byte; fn main() -> u32 { return read_byte(); }",
            "E001",
        ),
        (
            r#"
use std::crypto::MlKemAlgorithm;
use std::crypto::PqcResult;
use std::crypto::ml_kem_public_key;
fn derive['d, 'a, 's](out: &'d mut ByteBuffer, allocator: &'a Allocator, seed: &'s ByteBuffer) -> PqcResult effects(allocate, foreign) {
    return ml_kem_public_key(move(out), allocator, seed, 0, MlKemAlgorithm::MlKem768);
}
"#,
            "call to `ml_kem_public_key` requires effects(block, io, nondeterministic) beyond the caller's declared effects",
        ),
        (
            r#"
use std::crypto::MlKemAlgorithm;
use std::crypto::PqcResult;
use std::crypto::ml_kem_decapsulate;
fn decapsulate['d, 'a, 'c, 's](out: &'d mut ByteBuffer, allocator: &'a Allocator, ciphertext: &'c ByteBuffer, seed: &'s ByteBuffer) -> PqcResult effects(allocate, foreign) {
    return ml_kem_decapsulate(move(out), allocator, ciphertext, 0, seed, 0, MlKemAlgorithm::MlKem768);
}
"#,
            "call to `ml_kem_decapsulate` requires effects(block, io, nondeterministic) beyond the caller's declared effects",
        ),
        ("use std::io::standard_byte;", "is private"),
        ("use std::_os::os_write;", "is private"),
        ("use std::_raw::get64;", "is private"),
        ("extern \"builtin\" fn syscall6() -> u64;", "private to the bundled standard library"),
        ("extern \"system\" fn native() -> u64 effects(foreign);", "private to the bundled standard library"),
        (
            "use std::missing::read_byte;",
            "unknown standard library module",
        ),
        (
            "fn main() -> bool { return primitive_eq_u32(0u32, 0u32); }",
            "unknown function",
        ),
        (
            "use std::mem::swap; fn main() -> unit { var x: u32 = 0u32; region 'r { swap['r, u32](borrow_mut['r](x), borrow_mut['r](x)); } return unit; }",
            "B002",
        ),
        (
            "use std::bytes::empty_byte_buffer; fn main() -> unit effects(foreign) { let buffer: own ByteBuffer = empty_byte_buffer(); return unit; }",
            "O003",
        ),
        (
            "use std::io::read_byte_from; fn main(input: own Stdin) -> unit { return unit; }",
            "O003",
        ),
        (
            "use std::io::read_byte_from; extern \"c\" fn forge() -> own Stdin effects(foreign);",
            "C002",
        ),
        (
            "use std::io::read_byte_from; use std::io::release_stdout; fn main(output: own Stdout) -> u32 effects(block, foreign, io, nondeterministic) { var byte: u32 = 0u32; region 'r { byte = read_byte_from['r](borrow['r](output)); } release_stdout(move(output)); return byte; }",
            "T001",
        ),
        (
            "use std::bytes::byte_len; extern \"c\" fn forge() -> own ByteBuffer effects(foreign);",
            "C002",
        ),
        (
            "use std::fs::empty_file; fn main() -> unit effects(foreign) { let file: own File = empty_file(); return unit; }",
            "O003",
        ),
        (
            "use std::fs::empty_file; extern \"c\" fn forge() -> own File effects(foreign);",
            "C002",
        ),
        (
            "use std::io::release_stderr; extern \"c\" fn set['r](value: &'r mut u16) -> unit effects(foreign);",
            "C002",
        ),
    ] {
        fs::write(directory.join("main.ak"), source).unwrap();
        let checked = compiler(&directory)
            .args(["check", "--json", "main.ak"])
            .output()
            .unwrap();
        assert_eq!(checked.status.code(), Some(1), "{checked:?}");
        assert!(
            String::from_utf8_lossy(&checked.stdout).contains(diagnostic),
            "{checked:?}"
        );
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn builds_and_runs_standard_library_calls() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-run-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("main.ak"), r#"
use std::num::eq_u8;
use std::num::saturating_add_u8;
use std::num::saturating_sub_u16;
use std::num::eq_u16;
use std::num::wrapping_mul_u32;
use std::num::eq_u32;
use std::num::wrapping_add_u64;
use std::num::eq_u64;
use std::num::wrapping_sub_usize;
use std::num::max_usize;
use std::num::eq_usize;
use std::ascii::is_ascii_hexdigit;
use std::ascii::to_ascii_uppercase;
use std::mem::swap;
use std::mem::replace;
use std::bytes::append_byte;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::io::read_byte;
use std::io::read_is_eof;
use std::io::read_is_error;
use std::io::read_stdin_to_end;
use std::io::write_byte;
use std::io::write_u64;
use std::io::flush_stdout;

fn check_stdin() -> bool effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var appended: bool = false;
    var rejected: bool = false;
    var limited: bool = false;
    var finished: bool = false;
    var bytes_ok: bool = false;
    region 'append {
        appended = append_byte['append, 'append](borrow_mut['append](buffer), borrow['append](allocator), 0u32);
    }
    region 'invalid {
        if append_byte['invalid, 'invalid](borrow_mut['invalid](buffer), borrow['invalid](allocator), 256u32) {} else {
            rejected = true;
        }
    }
    region 'partial {
        limited = eq_u32(read_stdin_to_end['partial, 'partial](borrow_mut['partial](buffer), borrow['partial](allocator), 3u32), 2u32);
    }
    region 'finish {
        finished = eq_u32(read_stdin_to_end['finish, 'finish](borrow_mut['finish](buffer), borrow['finish](allocator), 4u32), 0u32);
    }
    release_allocator(move(allocator));
    region 'inspect {
        let view: &'inspect ByteBuffer = borrow['inspect](buffer);
        if eq_u32(byte_len['inspect](view), 4u32) {
            if eq_u32(byte_at['inspect](view, 0u32), 0u32) {
                if eq_u32(byte_at['inspect](view, 3u32), 90u32) {
                    bytes_ok = eq_u32(byte_at['inspect](view, 4u32), 256u32);
                } else {}
            } else {}
        } else {}
    }
    release_byte_buffer(move(buffer));
    if appended {} else { return false; }
    if rejected {} else { return false; }
    if limited {} else { return false; }
    if finished {} else { return false; }
    return bytes_ok;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    if eq_u8(saturating_add_u8(255u8, 1u8), 255u8) {} else { return 1u32; }
    if eq_u16(saturating_sub_u16(0u16, 1u16), 0u16) {} else { return 2u32; }
    if eq_u32(wrapping_mul_u32(2147483648u32, 2u32), 0u32) {} else { return 3u32; }
    if eq_u64(wrapping_add_u64(18446744073709551615u64, 1u64), 0u64) {} else { return 4u32; }
    if eq_usize(max_usize(wrapping_sub_usize(0usize, 1usize), 1usize), 18446744073709551615usize) {} else { return 5u32; }
    var left: u32 = read_byte();
    var right: u32 = 255u32;
    if read_is_error(left) { return 10u32; } else {}
    region 'r {
        swap['r, u32](borrow_mut['r](left), borrow_mut['r](right));
    }
    if eq_u32(left, 255u32) {} else { return 6u32; }
    if is_ascii_hexdigit(right) {} else { return 7u32; }
    if write_byte(to_ascii_uppercase(right)) {} else { return 8u32; }
    region 'r {
        if eq_u32(replace['r, u32](borrow_mut['r](right), 10u32), 97u32) {} else { return 9u32; }
    }
    if check_stdin() {} else { return 16u32; }
    if read_is_eof(read_byte()) {} else { return 11u32; }
    if write_byte(256u32) { return 12u32; } else {}
    if write_u64(18446744073709551615u64) {} else { return 13u32; }
    if write_byte(right) {} else { return 14u32; }
    if flush_stdout() { return 0u32; } else { return 15u32; }
}
"#).unwrap();
    for flags in [&[][..], &["--release"][..]] {
        let built = compiler(&directory)
            .arg("build")
            .args(flags)
            .args(["main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        let mut process = Command::new(directory.join("program"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        process.stdin.take().unwrap().write_all(b"aXYZ").unwrap();
        let result = process.wait_with_output().unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, b"A18446744073709551615\n");
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn writes_and_reuses_reserved_bytes_through_explicit_stdout() {
    use std::os::{fd::OwnedFd, unix::process::ExitStatusExt};

    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-stream-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("main.ak"), r#"
use std::bytes::append_byte;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::reserve_bytes;
use std::bytes::system_allocator;
use std::io::flush_output;
use std::io::release_stdout;
use std::io::write_bytes_to;
use std::num::eq_u32;

fn write_buffer['s](output: &'s Stdout) -> bool effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var ok: bool = false;
    region 'reserve {
        ok = reserve_bytes['reserve, 'reserve](borrow_mut['reserve](buffer), borrow['reserve](allocator), 8193u32);
    }
    region 'first {
        if append_byte['first, 'first](borrow_mut['first](buffer), borrow['first](allocator), 88u32) {} else { ok = false; }
    }
    region 'clear {
        clear_bytes['clear](borrow_mut['clear](buffer));
    }
    region 'empty {
        let view: &'empty ByteBuffer = borrow['empty](buffer);
        if eq_u32(byte_len['empty](view), 0u32) {} else { ok = false; }
        if eq_u32(byte_at['empty](view, 0u32), 256u32) {} else { ok = false; }
    }
    region 'second {
        if append_byte['second, 'second](borrow_mut['second](buffer), borrow['second](allocator), 65u32) {} else { ok = false; }
    }
    region 'third {
        if append_byte['third, 'third](borrow_mut['third](buffer), borrow['third](allocator), 66u32) {} else { ok = false; }
    }
    release_allocator(move(allocator));
    region 'write {
        let view: &'write ByteBuffer = borrow['write](buffer);
        if eq_u32(write_bytes_to['s, 'write](output, view, 4294967295u32, 2u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](output, view, 1u32, 2u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](output, view, 2u32, 0u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](output, view, 1u32, 1u32), 1u32) {} else { ok = false; }
    }
    release_byte_buffer(move(buffer));
    return ok;
}

fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var status: u32 = 0u32;
    region 's {
        let stream: &'s Stdout = borrow['s](output);
        if write_buffer['s](stream) {
            if flush_output['s](stream) {} else { status = 11u32; }
        } else {
            status = 10u32;
        }
    }
    release_stdout(move(output));
    return status;
}
"#).unwrap();

    let program = directory.join("program");
    for flags in [&[][..], &["--release"][..]] {
        let built = compiler(&directory)
            .arg("build")
            .args(flags)
            .args(["main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        let output = Command::new(&program).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"B");

        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let status = Command::new(&program).stdout(full).status().unwrap();
        assert_eq!(status.code(), Some(11));

        let (read_end, write_end) = std::os::unix::net::UnixStream::pair().unwrap();
        drop(read_end);
        let status = Command::new(&program)
            .stdout(Stdio::from(OwnedFd::from(write_end)))
            .status()
            .unwrap();
        assert_eq!(status.signal(), Some(13));
    }

    fs::write(
        directory.join("main.ak"),
        "use std::io::release_stdin; fn main(first: own Stdin, second: own Stdin) -> unit effects(foreign) { release_stdin(move(first)); release_stdin(move(second)); return unit; }",
    ).unwrap();
    let built = compiler(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1), "{built:?}");
    assert!(
        String::from_utf8_lossy(&built.stderr).contains("C001"),
        "{built:?}"
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn buffered_read_preserves_input_after_failed_growth() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-grow-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("main.ak"), r#"
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::byte_len;
use std::bytes::byte_at;
use std::io::read_stdin_to_end;
use std::io::read_byte;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var buffer = empty_byte_buffer();
    let failed = eq_u32(read_stdin_to_end(borrow_mut(buffer), borrow(allocator), 5001), 3);
    let prefix = eq_u32(byte_len(borrow(buffer)), 4096) and eq_u32(byte_at(borrow(buffer), 4095), 120);
    let next = eq_u32(read_byte(), 121);
    let complete = eq_u32(read_stdin_to_end(borrow_mut(buffer), borrow(allocator), 5000), 0);
    let suffix = eq_u32(byte_len(borrow(buffer)), 5000) and eq_u32(byte_at(borrow(buffer), 4096), 122);
    release_byte_buffer(move(buffer));
    release_allocator(move(allocator));
    return if failed and prefix and next and complete and suffix { 0 } else { 1 };
}
"#).unwrap();
    let emitted = compiler(&directory)
        .args(["build", "--emit-llvm", "main.ak", "-o", "program.ll"])
        .output()
        .unwrap();
    assert!(emitted.status.success(), "{emitted:?}");
    allocator::use_wrapped_allocator(&directory.join("program.ll"));
    fs::write(
        directory.join("fixture.c"),
        r#"
#include <stdlib.h>
static unsigned allocation_attempts;
void *__real_realloc(void *, size_t);
void *__wrap_realloc(void *pointer, size_t size) {
    return ++allocation_attempts == 2 ? NULL : __real_realloc(pointer, size);
}
"#,
    )
    .unwrap();
    let mut input = vec![b'x'; 4096];
    input.push(b'y');
    input.resize(5001, b'z');
    fs::write(directory.join("input"), input).unwrap();
    for level in ["-O0", "-O2"] {
        let built = Command::new("clang")
            .current_dir(&directory)
            .args([
                level,
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wno-override-module",
            ])
            .args([
                "program.ll",
                "fixture.c",
                "-Wl,--wrap=realloc",
                "-o",
                "program",
            ])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        let result = Command::new(directory.join("program"))
            .stdin(fs::File::open(directory.join("input")).unwrap())
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn numeric_and_ascii_operations_match_reference_results() {
    use std::fmt::Write as _;

    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-scalars-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();

    let mut imports = String::new();
    let mut body = String::from("fn main() -> u32 {\n");
    let mut group = 0;
    macro_rules! check_integer {
        ($ty:ty) => {{
            group += 1;
            let suffix = stringify!($ty);
            let operations = [
                "eq", "lt", "min", "max", "wrapping_add", "wrapping_sub", "wrapping_mul",
                "saturating_add", "saturating_sub",
            ];
            for operation in operations {
                writeln!(imports, "use std::num::{operation}_{suffix};").unwrap();
            }
            let max = <$ty>::MAX;
            let edges: [$ty; 7] = [0, 1, 2, max / 2, max / 2 + 1, max - 1, max];
            for left in edges {
                for right in edges {
                    for (operation, expected) in [("eq", left == right), ("lt", left < right)] {
                        let call = format!("{operation}_{suffix}({left}{suffix}, {right}{suffix})");
                        if expected {
                            writeln!(body, "    if {call} {{}} else {{ return {group}u32; }}").unwrap();
                        } else {
                            writeln!(body, "    if {call} {{ return {group}u32; }} else {{}}").unwrap();
                        }
                    }
                    for (operation, expected) in [
                        ("min", left.min(right)),
                        ("max", left.max(right)),
                        ("wrapping_add", left.wrapping_add(right)),
                        ("wrapping_sub", left.wrapping_sub(right)),
                        ("wrapping_mul", left.wrapping_mul(right)),
                        ("saturating_add", left.saturating_add(right)),
                        ("saturating_sub", left.saturating_sub(right)),
                    ] {
                        writeln!(body, "    if eq_{suffix}({operation}_{suffix}({left}{suffix}, {right}{suffix}), {expected}{suffix}) {{}} else {{ return {group}u32; }}").unwrap();
                    }
                }
            }
        }};
    }
    check_integer!(u8);
    check_integer!(u16);
    check_integer!(u32);
    check_integer!(u64);
    check_integer!(usize);

    type AsciiPredicate = fn(u8) -> bool;
    let classes: [(&str, AsciiPredicate); 12] = [
        ("is_ascii", |byte| byte.is_ascii()),
        ("is_ascii_control", |byte| byte.is_ascii_control()),
        ("is_ascii_printable", |byte| {
            byte == b' ' || byte.is_ascii_graphic()
        }),
        ("is_ascii_graphical", |byte| byte.is_ascii_graphic()),
        ("is_ascii_punctuation", |byte| byte.is_ascii_punctuation()),
        ("is_ascii_alphabetic", |byte| byte.is_ascii_alphabetic()),
        ("is_ascii_uppercase", |byte| byte.is_ascii_uppercase()),
        ("is_ascii_lowercase", |byte| byte.is_ascii_lowercase()),
        ("is_ascii_digit", |byte| byte.is_ascii_digit()),
        ("is_ascii_hexdigit", |byte| byte.is_ascii_hexdigit()),
        ("is_ascii_alphanumeric", |byte| byte.is_ascii_alphanumeric()),
        ("is_ascii_whitespace", |byte| {
            byte.is_ascii_whitespace() || byte == 0x0b
        }),
    ];
    for (function, predicate) in classes {
        group += 1;
        writeln!(imports, "use std::ascii::{function};").unwrap();
        for value in (0..=256).chain([257, 0x10ffff, u32::MAX]) {
            let expected = u8::try_from(value).is_ok_and(predicate);
            if expected {
                writeln!(
                    body,
                    "    if {function}({value}u32) {{}} else {{ return {group}u32; }}"
                )
                .unwrap();
            } else {
                writeln!(
                    body,
                    "    if {function}({value}u32) {{ return {group}u32; }} else {{}}"
                )
                .unwrap();
            }
        }
    }

    type AsciiConversion = fn(u8) -> u8;
    let conversions: [(&str, AsciiConversion); 2] = [
        ("to_ascii_uppercase", |byte| byte.to_ascii_uppercase()),
        ("to_ascii_lowercase", |byte| byte.to_ascii_lowercase()),
    ];
    for (function, conversion) in conversions {
        group += 1;
        writeln!(imports, "use std::ascii::{function};").unwrap();
        for value in (0..=256).chain([257, 0x10ffff, u32::MAX]) {
            let expected = u8::try_from(value).map_or(value, |byte| u32::from(conversion(byte)));
            writeln!(body, "    if eq_u32({function}({value}u32), {expected}u32) {{}} else {{ return {group}u32; }}").unwrap();
        }
    }
    body.push_str("    return 0u32;\n}\n");
    fs::write(directory.join("main.ak"), imports + &body).unwrap();
    let built = compiler(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let status = Command::new(directory.join("program")).status().unwrap();
    assert!(status.success(), "scalar test group failed: {status}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn handles_typed_read_and_index_results() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-results-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("main.ak"), r#"
use std::bytes::ByteAt;
use std::bytes::empty_byte_buffer;
use std::bytes::get_byte;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::io::ReadByte;
use std::io::ReadToEnd;
use std::io::read_byte_result;
use std::io::read_to_end;
use std::io::release_stdin;
use std::num::eq_u32;

fn check_input['s](input: &'s Stdin) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    match read_byte_result['s](input) {
        .Byte(byte) {
            if eq_u32(byte, 255u32) {} else { return 11u32; }
        }
        .Eof { return 12u32; }
        .IoError { return 13u32; }
    }

    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var result: ReadToEnd = ReadToEnd::Complete;
    region 'read {
        result = read_to_end['s, 'read, 'read](input, borrow_mut['read](buffer), borrow['read](allocator), 1u32);
    }
    release_allocator(move(allocator));
    var status: u32 = 0u32;
    match result {
        .Complete {}
        .IoError {
            release_byte_buffer(move(buffer));
            return 21u32;
        }
        .LimitExceeded { status = 22u32; }
        .AllocationFailed {
            release_byte_buffer(move(buffer));
            return 23u32;
        }
    }
    region 'inspect {
        let view: &'inspect ByteBuffer = borrow['inspect](buffer);
        match get_byte['inspect](view, 0u32) {
            .Byte(byte) {
                if eq_u32(byte, 0u32) {} else { status = 31u32; }
            }
            .OutOfBounds { status = 32u32; }
        }
        match get_byte['inspect](view, 1u32) {
            .Byte(byte) { status = 33u32; }
            .OutOfBounds {}
        }
    }
    release_byte_buffer(move(buffer));
    return status;
}

fn main(input: own Stdin) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var status: u32 = 0u32;
    region 'read {
        status = check_input['read](borrow['read](input));
    }
    release_stdin(move(input));
    return status;
}
"#).unwrap();

    let input = directory.join("input");
    let program = directory.join("program");
    for flags in [&[][..], &["--release"][..]] {
        let built = compiler(&directory)
            .arg("build")
            .args(flags)
            .args(["main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        for (bytes, expected) in [(&b""[..], 12), (&b"\xff\0"[..], 0), (&b"\xff\0x"[..], 22)] {
            fs::write(&input, bytes).unwrap();
            let status = Command::new(&program)
                .stdin(fs::File::open(&input).unwrap())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(expected), "input {bytes:?}");
        }
        let status = Command::new(&program)
            .stdin(fs::File::open(&directory).unwrap())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(13));
    }

    let emitted = compiler(&directory)
        .args(["build", "--emit-llvm", "main.ak", "-o", "program.ll"])
        .output()
        .unwrap();
    assert!(emitted.status.success(), "{emitted:?}");
    allocator::use_wrapped_allocator(&directory.join("program.ll"));
    fs::write(
        directory.join("allocator.c"),
        "#include <stdlib.h>\nvoid *__wrap_realloc(void *p, size_t n) { (void)p; (void)n; return NULL; }\n",
    )
    .unwrap();
    let built = Command::new("clang")
        .current_dir(&directory)
        .args(["-Wno-override-module", "program.ll", "allocator.c"])
        .args(["-Wl,--wrap=realloc", "-o", "program"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    fs::write(&input, b"\xff\0").unwrap();
    let status = Command::new(&program)
        .stdin(fs::File::open(&input).unwrap())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(23));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn reads_file_by_path_and_writes_checked_byte_ranges() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-stdlib-file-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("input"), b"ababa").unwrap();
    fs::write(
        directory.join("main.ak"),
        r#"
use std::bytes::AppendBytes;
use std::bytes::ByteRangeComparison;
use std::bytes::FindByte;
use std::bytes::append_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::equal_byte_ranges;
use std::bytes::find_byte;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::fs::OpenFile;
use std::fs::close_file;
use std::fs::empty_file;
use std::fs::open_read;
use std::fs::read_file_bytes;
use std::fs::read_file_to_end;
use std::io::ReadBytes;
use std::io::ReadToEnd;
use std::io::WriteBytes;
use std::io::flush_error;
use std::io::flush_output;
use std::io::read_bytes_from;
use std::io::release_stderr;
use std::io::release_stdin;
use std::io::release_stdout;
use std::io::write_error_bytes;
use std::io::write_output_bytes;
use std::num::eq_u32;

fn read_source['i, 'a, 's](input: &'i Stdin, allocator: &'a Allocator, source: &'s mut ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var path: own ByteBuffer = empty_byte_buffer();
    var file: own File = empty_file();
    var status: u32 = 0u32;
    region 'p {
        match read_bytes_from['i, 'p, 'a](input, borrow_mut['p](path), allocator, 32u32) {
            .Eof {}
            .Complete { status = 21u32; }
            .IoError { status = 22u32; }
            .LimitExceeded { status = 23u32; }
            .AllocationFailed { status = 24u32; }
        }
    }
    if eq_u32(status, 0u32) {
        region 'f {
            match open_read['f, 'f](borrow_mut['f](file), borrow['f](path)) {
                .Opened {}
                .AlreadyOpen { status = 25u32; }
                .InvalidPath { status = 26u32; }
                .NotFound { status = 27u32; }
                .PermissionDenied { status = 28u32; }
                .AllocationFailed { status = 29u32; }
                .IoError { status = 30u32; }
            }
        }
    } else {}
    release_byte_buffer(move(path));
    if eq_u32(status, 0u32) {
        region 'limit {
            match read_file_to_end['limit, 's, 'a](borrow_mut['limit](file), move(source), allocator, 2u32) {
                .Complete { status = 31u32; }
                .IoError { status = 32u32; }
                .LimitExceeded {}
                .AllocationFailed { status = 33u32; }
            }
        }
    } else {
        if close_file(move(file)) {} else { status = 34u32; }
        return status;
    }
    // Reborrow a fresh buffer to check that the file still starts at the unconsumed byte.
    var tail: own ByteBuffer = empty_byte_buffer();
    region 'tail {
        match read_file_bytes['tail, 'tail, 'a](borrow_mut['tail](file), borrow_mut['tail](tail), allocator, 3u32) {
            .Complete {}
            .Eof { status = 35u32; }
            .IoError { status = 36u32; }
            .LimitExceeded { status = 37u32; }
            .AllocationFailed { status = 38u32; }
        }
    }
    region 'find {
        match find_byte['find](borrow['find](tail), 1u32, 2u32, 97u32) {
            .Found(offset) {
                if eq_u32(offset, 2u32) {} else { status = 39u32; }
            }
            .NotFound { status = 40u32; }
            .OutOfBounds { status = 41u32; }
            .InvalidByte { status = 42u32; }
        }
    }
    release_byte_buffer(move(tail));
    if close_file(move(file)) {} else { status = 43u32; }
    return status;
}

fn write_source['o, 'e, 'b, 'a](output: &'o Stdout, error: &'e Stderr, source: &'b ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var destination: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'append {
        match append_bytes['append, 'a, 'b](borrow_mut['append](destination), allocator, source, 0u32, 2u32) {
            .Complete {}
            .OutOfBounds { status = 50u32; }
            .LimitExceeded { status = 51u32; }
            .AllocationFailed { status = 52u32; }
        }
    }
    region 'output {
        let buffer: &'output ByteBuffer = borrow['output](destination);
        match equal_byte_ranges['b, 'output](source, 0u32, buffer, 0u32, 2u32) {
            .Equal {}
            .NotEqual { status = 53u32; }
            .OutOfBounds { status = 54u32; }
        }
        match equal_byte_ranges['b, 'output](source, 4294967295u32, buffer, 0u32, 2u32) {
            .Equal { status = 55u32; }
            .NotEqual { status = 56u32; }
            .OutOfBounds {}
        }
        match write_output_bytes['o, 'output](output, buffer, 2u32, 1u32) {
            .Complete { status = 57u32; }
            .ShortWrite(count) { status = 58u32; }
            .OutOfBounds {}
        }
        match write_output_bytes['o, 'output](output, buffer, 0u32, 2u32) {
            .Complete {}
            .ShortWrite(count) { status = 59u32; }
            .OutOfBounds { status = 60u32; }
        }
        match write_error_bytes['e, 'output](error, buffer, 1u32, 1u32) {
            .Complete {}
            .ShortWrite(count) {
                if eq_u32(count, 0u32) { status = 61u32; } else { status = 62u32; }
            }
            .OutOfBounds { status = 63u32; }
        }
        if flush_output['o](output) {} else { status = 64u32; }
        if flush_error['e](error) {} else { status = 65u32; }
    }
    release_byte_buffer(move(destination));
    return status;
}

fn main(error: own Stderr, input: own Stdin, output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var source: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'read {
        status = read_source['read, 'read, 'read](borrow['read](input), borrow['read](allocator), borrow_mut['read](source));
    }
    if eq_u32(status, 0u32) {
        region 'write {
            status = write_source['write, 'write, 'write, 'write](borrow['write](output), borrow['write](error), borrow['write](source), borrow['write](allocator));
        }
    } else {}
    release_byte_buffer(move(source));
    release_allocator(move(allocator));
    release_stdin(move(input));
    release_stdout(move(output));
    release_stderr(move(error));
    return status;
}
"#,
    )
    .unwrap();

    let program = directory.join("program");
    for flags in [&[][..], &["--release"][..]] {
        let built = compiler(&directory)
            .arg("build")
            .args(flags)
            .args(["main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");

        for (path, expected) in [(b"input".as_slice(), 0), (b"missing", 27), (b"input\0", 26)] {
            let mut child = Command::new(&program)
                .current_dir(&directory)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(path).unwrap();
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(expected), "{output:?}");
            if expected == 0 {
                assert_eq!(output.stdout, b"ab");
                assert_eq!(output.stderr, b"b");
            }
        }

        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let mut child = Command::new(&program)
            .current_dir(&directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(full)
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"input").unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(61));
    }

    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn builds_and_runs_generic_collections() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-collections-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let source = r#"
use std::bytes::append_byte;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::collections::StringHashMapNext;
use std::collections::array_list_append;
use std::collections::array_list_capacity;
use std::collections::array_list_clear;
use std::collections::array_list_get;
use std::collections::array_list_insert;
use std::collections::array_list_len;
use std::collections::array_list_lower_bound;
use std::collections::array_list_ordered_remove;
use std::collections::array_list_pop;
use std::collections::array_list_reserve;
use std::collections::array_list_sort;
use std::collections::empty_array_list;
use std::collections::empty_hash_map;
use std::collections::empty_string_hash_map;
use std::collections::hash_map_get;
use std::collections::hash_map_len;
use std::collections::hash_map_next;
use std::collections::hash_map_put;
use std::collections::hash_map_remove;
use std::collections::hash_map_reserve;
use std::collections::release_array_list;
use std::collections::release_hash_map;
use std::collections::release_string_hash_map;
use std::collections::string_hash_map_get;
use std::collections::string_hash_map_len;
use std::collections::string_hash_map_next;
use std::collections::string_hash_map_put;
use std::collections::string_hash_map_remove;
use std::collections::string_hash_map_reserve;
use std::num::eq_u32;
use std::num::eq_u64;

fn check_list['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    var list: own ArrayList[u64] = empty_array_list();
    var output: u64 = 42u64;
    var status: u32 = 0u32;
    var capacity: u32 = 0u32;
    region 'r {
        array_list_clear['r, u64](borrow_mut['r](list));
    }
    region 'r {
        if eq_u32(array_list_capacity['r, u64](borrow['r](list)), 0u32) {} else { status = 42u32; }
    }
    region 'r {
        if array_list_pop['r, 'r, u64](borrow_mut['r](list), borrow_mut['r](output)) { status = 1u32; } else {}
    }
    if eq_u64(output, 42u64) {} else { status = 2u32; }
    region 'r {
        if array_list_reserve['r, 'a, u64](borrow_mut['r](list), allocator, 3u32) {} else { status = 3u32; }
    }
    region 'r {
        if array_list_append['r, 'a, u64](borrow_mut['r](list), allocator, 18446744073709551615u64) {} else { status = 4u32; }
    }
    region 'r {
        let view: &'r ArrayList[u64] = borrow['r](list);
        if eq_u32(array_list_len['r, u64](view), 1u32) {} else { status = 5u32; }
        if array_list_get['r, 'r, u64](view, 0u32, borrow_mut['r](output)) {} else { status = 6u32; }
    }
    if eq_u64(output, 18446744073709551615u64) {} else { status = 7u32; }
    region 'r {
        if array_list_insert['r, 'a, u64](borrow_mut['r](list), allocator, 2u32, 9u64) { status = 29u32; } else {}
    }
    region 'r {
        if array_list_insert['r, 'a, u64](borrow_mut['r](list), allocator, 0u32, 7u64) {} else { status = 30u32; }
    }
    region 'r {
        if array_list_insert['r, 'a, u64](borrow_mut['r](list), allocator, 2u32, 9u64) {} else { status = 31u32; }
    }
    region 'r {
        if array_list_ordered_remove['r, 'r, u64](borrow_mut['r](list), 3u32, borrow_mut['r](output)) { status = 32u32; } else {}
    }
    if eq_u64(output, 18446744073709551615u64) {} else { status = 33u32; }
    region 'r {
        if array_list_ordered_remove['r, 'r, u64](borrow_mut['r](list), 1u32, borrow_mut['r](output)) {} else { status = 34u32; }
    }
    if eq_u64(output, 18446744073709551615u64) {} else { status = 35u32; }
    region 'r {
        if array_list_get['r, 'r, u64](borrow['r](list), 0u32, borrow_mut['r](output)) {} else { status = 36u32; }
    }
    if eq_u64(output, 7u64) {} else { status = 37u32; }
    region 'r {
        if array_list_append['r, 'a, u64](borrow_mut['r](list), allocator, 7u64) {} else { status = 48u32; }
    }
    region 'r {
        array_list_sort['r, u64](borrow_mut['r](list));
    }
    region 'r {
        let view: &'r ArrayList[u64] = borrow['r](list);
        if eq_u32(array_list_lower_bound(view, 7), 0u32) {} else { status = 49u32; }
        if eq_u32(array_list_lower_bound['r, u64](view, 8u64), 2u32) {} else { status = 50u32; }
        if eq_u32(array_list_lower_bound['r, u64](view, 18446744073709551615u64), 3u32) {} else { status = 51u32; }
    }
    region 'r {
        if array_list_pop['r, 'r, u64](borrow_mut['r](list), borrow_mut['r](output)) {} else { status = 8u32; }
    }
    if eq_u64(output, 9u64) {} else { status = 38u32; }
    region 'r {
        capacity = array_list_capacity['r, u64](borrow['r](list));
        if less_u32(capacity, 3u32) { status = 43u32; } else {}
    }
    region 'r {
        array_list_clear['r, u64](borrow_mut['r](list));
    }
    region 'r {
        let view: &'r ArrayList[u64] = borrow['r](list);
        if eq_u32(array_list_len['r, u64](view), 0u32) {} else { status = 44u32; }
        if eq_u32(array_list_lower_bound['r, u64](view, 7u64), 0u32) {} else { status = 52u32; }
        if eq_u32(array_list_capacity['r, u64](view), capacity) {} else { status = 45u32; }
    }
    region 'r {
        if array_list_append['r, 'a, u64](borrow_mut['r](list), allocator, 99u64) {} else { status = 46u32; }
    }
    region 'r {
        if array_list_get['r, 'r, u64](borrow['r](list), 0u32, borrow_mut['r](output)) {} else { status = 47u32; }
    }
    if eq_u64(output, 99u64) {} else { status = 48u32; }
    release_array_list[u64](move(list));
    return status;
}

fn check_map['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    var map: own HashMap[u32, bool] = empty_hash_map();
    var status: u32 = 0u32;
    var index: u32 = 0u32;
    loop {
        if less_u32(index, 32u32) {} else { break; }
        region 'r {
            if hash_map_put['r, 'a, u32, bool](borrow_mut['r](map), allocator, index, true) {} else { status = 9u32; }
        }
        index = add_wrapping_u32(index, 1u32);
    }
    region 'r {
        if hash_map_reserve['r, 'a, u32, bool](borrow_mut['r](map), allocator, 200u32) {} else { status = 39u32; }
    }
    region 'r {
        if hash_map_reserve['r, 'a, u32, bool](borrow_mut['r](map), allocator, 4294967295u32) { status = 40u32; } else {}
    }
    region 'r {
        if hash_map_remove['r, u32, bool](borrow_mut['r](map), 0u32) {} else { status = 10u32; }
    }
    region 'r {
        if hash_map_put['r, 'a, u32, bool](borrow_mut['r](map), allocator, 1u32, false) {} else { status = 11u32; }
    }
    var value: bool = true;
    region 'r {
        let view: &'r HashMap[u32, bool] = borrow['r](map);
        if eq_u32(hash_map_len['r, u32, bool](view), 31u32) {} else { status = 12u32; }
        if hash_map_get['r, 'r, u32, bool](view, 0u32, borrow_mut['r](value)) { status = 13u32; } else {}
    }
    if value {} else { status = 14u32; }
    region 'r {
        if hash_map_get['r, 'r, u32, bool](borrow['r](map), 1u32, borrow_mut['r](value)) {} else { status = 26u32; }
    }
    if value { status = 27u32; } else {}
    var cursor: u32 = 0u32;
    var key: u32 = 0u32;
    var count: u32 = 0u32;
    loop {
        var found: bool = false;
        region 'r {
            found = hash_map_next['r, 'r, 'r, 'r, u32, bool](borrow['r](map), borrow_mut['r](cursor), borrow_mut['r](key), borrow_mut['r](value));
        }
        if found {} else { break; }
        if eq_u32(key, 1u32) {
            if value { status = 15u32; } else {}
        } else {
            if value {} else { status = 16u32; }
        }
        count = add_wrapping_u32(count, 1u32);
    }
    if eq_u32(count, 31u32) {} else { status = 17u32; }
    release_hash_map[u32, bool](move(map));
    return status;
}

fn check_strings['a](allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    var map: own StringHashMap[u8] = empty_string_hash_map[u8]();
    var key: own ByteBuffer = empty_byte_buffer();
    var status: u32 = 0u32;
    region 'r {
        if append_byte['r, 'a](borrow_mut['r](key), allocator, 0u32) {} else { status = 18u32; }
    }
    region 'r {
        if string_hash_map_put['r, 'a, 'r, u8](borrow_mut['r](map), allocator, borrow['r](key), 255u8) {} else { status = 19u32; }
    }
    region 'r {
        if string_hash_map_reserve['r, 'a, u8](borrow_mut['r](map), allocator, 200u32) {} else { status = 41u32; }
    }
    region 'r {
        clear_bytes['r](borrow_mut['r](key));
    }
    var value: u8 = 0u8;
    region 'r {
        if string_hash_map_get['r, 'r, 'r, u8](borrow['r](map), borrow['r](key), borrow_mut['r](value)) { status = 20u32; } else {}
    }
    var cursor: u32 = 0u32;
    region 'r {
        match string_hash_map_next['r, 'r, 'r, 'a, 'r, u8](borrow['r](map), borrow_mut['r](cursor), borrow_mut['r](key), allocator, borrow_mut['r](value)) {
            .Entry {}
            .End { status = 21u32; }
            .AllocationFailed { status = 22u32; }
        }
    }
    region 'r {
        if eq_u32(byte_len['r](borrow['r](key)), 1u32) {} else { status = 23u32; }
        if string_hash_map_get['r, 'r, 'r, u8](borrow['r](map), borrow['r](key), borrow_mut['r](value)) {} else { status = 28u32; }
    }
    region 'r {
        if string_hash_map_remove['r, 'r, u8](borrow_mut['r](map), borrow['r](key)) {} else { status = 24u32; }
    }
    region 'r {
        if eq_u32(string_hash_map_len['r, u8](borrow['r](map)), 0u32) {} else { status = 25u32; }
    }
    release_byte_buffer(move(key));
    release_string_hash_map[u8](move(map));
    return status;
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator: own Allocator = system_allocator();
    var status: u32 = 0u32;
    region 'a {
        let view: &'a Allocator = borrow['a](allocator);
        status = check_list['a](view);
        if eq_u32(status, 0u32) { status = check_map['a](view); } else {}
        if eq_u32(status, 0u32) { status = check_strings['a](view); } else {}
    }
    release_allocator(move(allocator));
    return status;
}
"#;
    fs::write(directory.join("main.ak"), source).unwrap();
    for flags in [&[][..], &["--release"][..]] {
        let built = compiler(&directory)
            .args(["build", "main.ak", "-o", "main"])
            .args(flags)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let result = Command::new(directory.join("main")).output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }

    let invalid = r#"
use std::collections::empty_array_list;
use std::collections::release_array_list;
fn wrong_element_type() -> unit effects(foreign, release) {
    let list: own ArrayList[u8] = empty_array_list[u8]();
    release_array_list[u32](move(list));
    return unit;
}
"#;
    fs::write(directory.join("main.ak"), invalid).unwrap();
    let checked = compiler(&directory)
        .args(["check", "--json", "main.ak"])
        .output()
        .unwrap();
    assert_eq!(checked.status.code(), Some(1), "{checked:?}");
    assert!(String::from_utf8_lossy(&checked.stdout).contains("T001"));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn spawns_and_joins_native_threads_and_processes() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-concurrency-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::create_dir(directory.join("child-dir")).unwrap();
    fs::write(directory.join("child-dir/child-marker"), "").unwrap();
    fs::create_dir(directory.join("wait-dir")).unwrap();
    fs::write(directory.join("wait-dir/wait-marker"), "").unwrap();

    fs::write(
        directory.join("worker.ak"),
        r#"
pub fn worker(value: u32) -> u32 { return add_wrapping_u32(value, 1u32); }
"#,
    )
    .unwrap();
    fs::write(directory.join("threads.ak"), r#"
mod worker;
use worker::worker;
use std::num::eq_u32;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::thread::empty_thread;
use std::thread::spawn;
use std::thread::spawn_with_stack;
use std::thread::status;
use std::thread::join;
use std::thread::detach;
use std::thread::DetachThread;
use std::thread::SpawnThread;
use std::thread::ThreadExit;
use std::thread::ThreadStatus;

fn main() -> u32 effects(allocate, block, foreign, nondeterministic, release, spawn, sync) {
    var thread: own Thread = empty_thread();
    var background: own Thread = empty_thread();
    let allocator: own Allocator = system_allocator();
    let entry: ThreadEntry = &worker;
    var started: SpawnThread = SpawnThread::Failed(0u32);
    var retry: SpawnThread = SpawnThread::Failed(0u32);
    var bad_stack: SpawnThread = SpawnThread::Started;
    var background_started: SpawnThread = SpawnThread::Failed(0u32);
    var detached: DetachThread = DetachThread::Empty;
    region 'start {
        started = spawn['start, 'start](borrow_mut['start](thread), borrow['start](allocator), entry, 4294967294u32);
    }
    region 'retry {
        retry = spawn['retry, 'retry](borrow_mut['retry](thread), borrow['retry](allocator), &worker, 0u32);
    }
    region 'bad {
        bad_stack = spawn_with_stack['bad, 'bad](borrow_mut['bad](background), borrow['bad](allocator), entry, 1u32, 1usize);
    }
    region 'background {
        background_started = spawn_with_stack['background, 'background](borrow_mut['background](background), borrow['background](allocator), entry, 1u32, 1048576usize);
    }
    region 'detach {
        detached = detach['detach](borrow_mut['detach](background));
    }
    var background_empty: bool = false;
    region 'check_background {
        match status['check_background](borrow['check_background](background)) {
            .Empty { background_empty = true; }
            .Running {}
            .Finished {}
        }
    }
    var worker_finished: bool = false;
    loop {
        region 'poll_thread {
            match status['poll_thread](borrow['poll_thread](thread)) {
                .Empty {}
                .Running { continue; }
                .Finished { worker_finished = true; }
            }
        }
        break;
    }
    release_allocator(move(allocator));
    let result: ThreadExit = join(move(thread));
    let background_result: ThreadExit = join(move(background));
    if background_empty {} else { return 17u32; }
    if worker_finished {} else { return 18u32; }
    match bad_stack {
        .Failed(error) {
            if eq_u32(error, 22u32) {} else { return 8u32; }
        }
        .Started { return 9u32; }
        .AlreadyRunning { return 10u32; }
    }
    match background_started {
        .Started {}
        .AlreadyRunning { return 11u32; }
        .Failed(error) { return 12u32; }
    }
    match detached {
        .Detached {}
        .Empty { return 13u32; }
        .Failed(error) { return 14u32; }
    }
    match background_result {
        .Empty {}
        .Returned(value) { return 15u32; }
        .Failed(error) { return 16u32; }
    }
    match started {
        .Started {}
        .AlreadyRunning { return 1u32; }
        .Failed(error) { return 2u32; }
    }
    match retry {
        .AlreadyRunning {}
        .Started { return 3u32; }
        .Failed(error) { return 4u32; }
    }
    match result {
        .Returned(value) {
            if eq_u32(value, 4294967295u32) { return 0u32; } else { return 5u32; }
        }
        .Empty { return 6u32; }
        .Failed(error) { return 7u32; }
    }
}
"#).unwrap();
    let mut process_source = String::from(
        r#"
use std::num::eq_u32;
use std::bytes::append_byte;
use std::bytes::append_str;
use std::bytes::AppendBytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::process::empty_command;
use std::process::push_arg;
use std::process::release_command;
use std::process::empty_child;
use std::process::spawn;
use std::process::spawn_in;
use std::process::try_wait;
use std::process::kill;
use std::process::wait;
use std::process::CommandArg;
use std::process::SpawnChild;
use std::process::ChildExit;
use std::process::ChildPoll;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release, spawn, sync) {
    var command: own Command = empty_command();
    var child: own Child = empty_child();
    let allocator: own Allocator = system_allocator();
    var args_ok: bool = true;
"#,
    );
    for (index, arg) in [
        "/bin/sh",
        "-c",
        "if test -f wait-marker; then exec /bin/sleep 30; fi; if test -f child-marker; then exit 43; fi; test \"$1\" = 'a b' && exit 42",
        "sh",
        "a b",
    ]
    .into_iter()
    .enumerate()
    {
        use std::fmt::Write;
        writeln!(
            process_source,
            "var arg{index}: own ByteBuffer = empty_byte_buffer();"
        )
        .unwrap();
        for (offset, byte) in arg.bytes().enumerate() {
            writeln!(process_source, "region 'b{index}_{offset} {{
                if append_byte['b{index}_{offset}, 'b{index}_{offset}](borrow_mut['b{index}_{offset}](arg{index}), borrow['b{index}_{offset}](allocator), {byte}u32) {{}} else {{ args_ok = false; }}
            }}").unwrap();
        }
        writeln!(process_source, "region 'arg{index} {{
            match push_arg['arg{index}, 'arg{index}, 'arg{index}](borrow_mut['arg{index}](command), borrow['arg{index}](allocator), borrow['arg{index}](arg{index})) {{
                .Added {{}}
                .ContainsNul {{ args_ok = false; }}
                .AllocationFailed {{ args_ok = false; }}
            }}
        }}
        release_byte_buffer(move(arg{index}));").unwrap();
    }
    process_source.push_str(
        r#"
    var directory: own ByteBuffer = empty_byte_buffer();
    var wait_directory: own ByteBuffer = empty_byte_buffer();
    var invalid_directory: SpawnChild = SpawnChild::Started;
    region 'invalid {
        invalid_directory = spawn_in['invalid, 'invalid, 'invalid](borrow['invalid](command), borrow_mut['invalid](child), borrow['invalid](directory));
    }
    region 'directory {
        match append_str['directory, 'directory](borrow_mut['directory](directory), borrow['directory](allocator), "child-dir") {
            .Complete {}
            .OutOfBounds { args_ok = false; }
            .LimitExceeded { args_ok = false; }
            .AllocationFailed { args_ok = false; }
        }
        match append_str['directory, 'directory](borrow_mut['directory](wait_directory), borrow['directory](allocator), "wait-dir") {
            .Complete {}
            .OutOfBounds { args_ok = false; }
            .LimitExceeded { args_ok = false; }
            .AllocationFailed { args_ok = false; }
        }
    }
    release_allocator(move(allocator));
    var started: SpawnChild = SpawnChild::InvalidProgram;
    region 'start {
        started = spawn['start, 'start](borrow['start](command), borrow_mut['start](child));
    }
    let result: ChildExit = wait(move(child));
    var background: own Child = empty_child();
    var directory_started: SpawnChild = SpawnChild::InvalidProgram;
    region 'with_directory {
        directory_started = spawn_in['with_directory, 'with_directory, 'with_directory](borrow['with_directory](command), borrow_mut['with_directory](background), borrow['with_directory](directory));
    }
    release_byte_buffer(move(directory));
    match directory_started {
        .Started {}
        .AlreadyRunning { args_ok = false; }
        .InvalidProgram { args_ok = false; }
        .Failed(error) { args_ok = false; }
    }
    loop {
        var polled: ChildPoll = ChildPoll::Empty;
        region 'try {
            polled = try_wait['try](borrow_mut['try](background));
        }
        match polled {
            .Running { continue; }
            .Empty { args_ok = false; }
            .Exited(code) {
                if eq_u32(code, 43u32) {} else { args_ok = false; }
            }
            .Signaled(signal) { args_ok = false; }
            .Failed(error) { args_ok = false; }
        }
        break;
    }
    var background_started: SpawnChild = SpawnChild::InvalidProgram;
    region 'background {
        background_started = spawn_in['background, 'background, 'background](borrow['background](command), borrow_mut['background](background), borrow['background](wait_directory));
    }
    release_byte_buffer(move(wait_directory));
    release_command(move(command));
    var running: ChildPoll = ChildPoll::Empty;
    region 'poll {
        running = try_wait['poll](borrow_mut['poll](background));
    }
    var killed: ChildExit = ChildExit::Empty;
    region 'kill {
        killed = kill['kill](borrow_mut['kill](background));
    }
    let after_kill: ChildExit = wait(move(background));
    if args_ok {} else { return 8u32; }
    match invalid_directory {
        .Failed(error) {
            if eq_u32(error, 22u32) {} else { return 9u32; }
        }
        .Started { return 10u32; }
        .AlreadyRunning { return 11u32; }
        .InvalidProgram { return 12u32; }
    }
    match background_started {
        .Started {}
        .AlreadyRunning { return 13u32; }
        .InvalidProgram { return 14u32; }
        .Failed(error) { return 15u32; }
    }
    match running {
        .Running {}
        .Empty { return 16u32; }
        .Exited(code) { return 17u32; }
        .Signaled(signal) { return 18u32; }
        .Failed(error) { return 19u32; }
    }
    match killed {
        .Signaled(signal) {
            if eq_u32(signal, 9u32) {} else { return 20u32; }
        }
        .Empty { return 21u32; }
        .Exited(code) { return 22u32; }
        .Failed(error) { return 23u32; }
    }
    match after_kill {
        .Empty {}
        .Exited(code) { return 24u32; }
        .Signaled(signal) { return 25u32; }
        .Failed(error) { return 26u32; }
    }
    match started {
        .Started {}
        .AlreadyRunning { return 1u32; }
        .InvalidProgram { return 2u32; }
        .Failed(error) { return 3u32; }
    }
    match result {
        .Exited(code) {
            if eq_u32(code, 42u32) { return 0u32; } else { return 4u32; }
        }
        .Empty { return 5u32; }
        .Signaled(signal) { return 6u32; }
        .Failed(error) { return 7u32; }
    }
}
"#,
    );
    fs::write(directory.join("processes.ak"), process_source).unwrap();
    for source in ["threads.ak", "processes.ak"] {
        let built = compiler(&directory)
            .args(["build", "--release", source, "-o", "program"])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{source}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let status = Command::new(directory.join("program"))
            .current_dir(&directory)
            .status()
            .unwrap();
        assert!(status.success(), "{source}: {status}");
    }

    fs::write(
        directory.join("invalid.ak"),
        r#"
fn worker(input: u32) -> u32 effects(io) { return input; }
fn entry() -> ThreadEntry { return &worker; }
"#,
    )
    .unwrap();
    let checked = compiler(&directory)
        .args(["check", "--json", "invalid.ak"])
        .output()
        .unwrap();
    assert_eq!(checked.status.code(), Some(1), "{checked:?}");
    assert!(
        String::from_utf8_lossy(&checked.stdout).contains("T001"),
        "{checked:?}"
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn checks_owned_and_scoped_native_thread_transfers() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-thread-transfer-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let source = r#"
use std::num::eq_u32;
use std::bytes::append_byte;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::system_allocator;
use std::thread::AtomicU32Result;
use std::thread::atomic_u32_fetch_add;
use std::thread::atomic_u32_load;
use std::thread::new_atomic_u32;
use std::thread::parallel_atomic_u32;
use std::thread::release_atomic_u32;
use std::thread::BufferThreadExit;
use std::thread::MutexU32Read;
use std::thread::ReceiveU32;
use std::thread::SendU32;
use std::thread::channel_u32_try_receive;
use std::thread::channel_u32_try_send;
use std::thread::mutex_u32_load;
use std::thread::mutex_u32_with;
use std::thread::new_channel_u32;
use std::thread::new_mutex_u32;
use std::thread::parallel_channel_u32;
use std::thread::parallel_mutex_u32;
use std::thread::release_channel_u32;
use std::thread::release_mutex_u32;
use std::thread::DetachThread;
use std::thread::ParallelThread;
use std::thread::SpawnThread;
use std::thread::empty_buffer_thread;
use std::thread::spawn_buffer;
use std::thread::spawn_buffer_with_stack;
use std::thread::join_buffer;
use std::thread::detach_buffer;
use std::thread::parallel_u32;

fn transform(input: own ByteBuffer) -> own ByteBuffer effects(allocate, foreign, release) {
    var buffer = move(input);
    let allocator = system_allocator();
    let appended = append_byte(borrow_mut(buffer), borrow(allocator), 42u32);
    release_allocator(move(allocator));
    return move(buffer);
}

fn observe['a, T: Sync, N: Copy](value: &'a T, number: N) -> N {
    return number;
}

fn increment['x](input: &'x mut u32) -> unit {
    *input = add_wrapping_u32(*input, 1u32);
    return unit;
}

fn count['x](counter: &'x AtomicU32) -> unit effects(foreign, nondeterministic, sync) {
    var i = 0u32;
    loop {
        if eq_u32(i, 10000u32) { break; }
        let previous = atomic_u32_fetch_add(counter, 1u32);
        i = add_wrapping_u32(i, 1u32);
    }
    return unit;
}

fn update_mutex['x](mutex: &'x MutexU32) -> unit effects(block, foreign, nondeterministic, sync) {
    var i = 0u32;
    loop {
        if eq_u32(i, 1000u32) { break; }
        let status = mutex_u32_with(mutex, &increment);
        i = add_wrapping_u32(i, 1u32);
    }
    return unit;
}

fn send_message['x](channel: &'x ChannelU32) -> unit effects(foreign, nondeterministic, sync) {
    let sent = channel_u32_try_send(channel, 4294967295u32);
    return unit;
}

fn reply['x](channel: &'x ChannelU32) -> unit effects(foreign, nondeterministic, sync) {
    var attempts = 0u32;
    loop {
        match channel_u32_try_receive(channel) {
            .Unavailable { return unit; }
            .Empty {}
            .Received(message) {
                let sent = channel_u32_try_send(channel, add_wrapping_u32(message, 6u32));
                return unit;
            }
        }
        // Bound polling so a regression cannot hang the test process.
        attempts = add_wrapping_u32(attempts, 1u32);
        if eq_u32(attempts, 100000000u32) { return unit; }
    }
}

fn main() -> u32 effects(allocate, block, foreign, nondeterministic, release, spawn, sync) {
    let allocator = system_allocator();
    var input = empty_byte_buffer();
    var output = empty_byte_buffer();
    var thread = empty_buffer_thread();
    var fail_preserved = false;
    var start_cleared = false;
    var busy_preserved = false;
    var joined = false;
    var detached = false;
    let appended = append_byte(borrow_mut(input), borrow(allocator), 7u32);
    let output_appended = append_byte(borrow_mut(output), borrow(allocator), 8u32);

    match spawn_buffer_with_stack(borrow_mut(thread), borrow(allocator), &transform, borrow_mut(input), 1usize) {
        .Failed(error) { fail_preserved = eq_u32(error, 22u32) and eq_u32(byte_len(borrow(input)), 1u32); }
        .Started {}
        .AlreadyRunning {}
    }
    match spawn_buffer(borrow_mut(thread), borrow(allocator), &transform, borrow_mut(input)) {
        .Started { start_cleared = eq_u32(byte_len(borrow(input)), 0u32); }
        .AlreadyRunning {}
        .Failed(error) {}
    }
    match spawn_buffer(borrow_mut(thread), borrow(allocator), &transform, borrow_mut(output)) {
        .AlreadyRunning { busy_preserved = eq_u32(byte_len(borrow(output)), 1u32); }
        .Started {}
        .Failed(error) {}
    }
    match join_buffer(move(thread), borrow_mut(output)) {
        .Returned { joined = eq_u32(byte_len(borrow(output)), 2u32); }
        .Empty {}
        .Failed(error) {}
    }
    var background = empty_buffer_thread();
    match spawn_buffer(borrow_mut(background), borrow(allocator), &transform, borrow_mut(output)) {
        .Started {
            match detach_buffer(borrow_mut(background)) {
                .Detached { detached = true; }
                .Empty {}
                .Failed(error) {}
            }
        }
        .AlreadyRunning {}
        .Failed(error) {}
    }
    let background_exit = join_buffer(move(background), borrow_mut(output));
    release_byte_buffer(move(input));
    release_byte_buffer(move(output));
    let counter = new_atomic_u32(borrow(allocator), 10u32);
    let mutex = new_mutex_u32(borrow(allocator), 20u32);
    let observed = observe(borrow(mutex), 20u32);

    let channel = new_channel_u32(borrow(allocator));
    release_allocator(move(allocator));
    var ran = false;
    var final_count = 0u32;
    match parallel_atomic_u32(&count, borrow(counter)) {
        .Completed { ran = true; }
        .Failed(error) {}
    }
    match atomic_u32_load(borrow(counter)) {
        .Value(value) { final_count = value; }
        .Empty {}
    }
    release_atomic_u32(move(counter));
    var mutex_finished = false;
    var protected_value = 0u32;
    match parallel_mutex_u32(&update_mutex, borrow(mutex)) {
        .Completed { mutex_finished = true; }
        .Failed(error) {}
    }
    match mutex_u32_load(borrow(mutex)) {
        .Value(value) { protected_value = value; }
        .Failed(error) {}
    }
    release_mutex_u32(move(mutex));
    let initial_send = channel_u32_try_send(borrow(channel), 0u32);
    let full_send = channel_u32_try_send(borrow(channel), 1u32);
    var saw_full = false;
    match full_send {
        .Full { saw_full = true; }
        .Sent {}
        .Unavailable {}
    }
    let initial_receive = channel_u32_try_receive(borrow(channel));
    var saw_zero = false;
    match initial_receive {
        .Received(value) { saw_zero = eq_u32(value, 0u32); }
        .Empty {}
        .Unavailable {}
    }
    var channel_finished = false;
    var saw_reply = false;
    match parallel_channel_u32(&send_message, &reply, borrow(channel)) {
        .Completed { channel_finished = true; }
        .Failed(error) {}
    }
    match channel_u32_try_receive(borrow(channel)) {
        .Received(value) { saw_reply = eq_u32(value, 5u32); }
        .Empty {}
        .Unavailable {}
    }
    release_channel_u32(move(channel));
    if ran and eq_u32(final_count, 20010u32) {} else { return 3u32; }
    if mutex_finished and eq_u32(protected_value, 2020u32) and eq_u32(observed, 20u32) {} else { return 4u32; }
    if saw_full and saw_zero and channel_finished and saw_reply {} else { return 5u32; }

    var left = 10u32;
    var right = 20u32;
    match parallel_u32(&increment, borrow_mut(left), borrow_mut(right)) {
        .Completed {
            if fail_preserved and start_cleared and busy_preserved and joined and detached
                and eq_u32(left, 11u32) and eq_u32(right, 21u32) { return 0u32; }
            return 1u32;
        }
        .Failed(error) { return 2u32; }
    }
}
"#;
    fs::write(directory.join("main.ak"), source).unwrap();
    let built = compiler(&directory)
        .args(["build", "--release", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let status = Command::new(directory.join("program")).status().unwrap();
    assert!(status.success(), "{status}");

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    if let Ok(mode) = std::env::var("AK_TEST_SANITIZERS") {
        let emitted = compiler(&directory)
            .args(["build", "--emit-llvm", "main.ak", "-o", "main.ll"])
            .output()
            .unwrap();
        assert!(emitted.status.success(), "{emitted:?}");
        sanitizers::run(
            &directory,
            &mode,
            &[
                std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/stdlib/thread.c")),
                std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/stdlib/runtime.c")),
            ],
        );
    }

    for (valid, invalid, code) in [
        ("borrow_mut(left), borrow_mut(right)", "borrow_mut(left), borrow_mut(left)", "B002"),
        ("&transform, borrow_mut(input))", "&increment, borrow_mut(input))", "T001"),
        ("parallel_atomic_u32(&count", "parallel_atomic_u32(&increment", "T001"),
        ("fn transform(input: own ByteBuffer) -> own ByteBuffer effects(allocate, foreign, release)", "fn transform(input: own ByteBuffer) -> own ByteBuffer effects(allocate, foreign, io, release)", "T001"),
    ] {
        fs::write(directory.join("invalid.ak"), source.replace(valid, invalid)).unwrap();
        let checked = compiler(&directory).args(["check", "--json", "invalid.ak"]).output().unwrap();
        assert_eq!(checked.status.code(), Some(1), "{checked:?}");
        let diagnostics: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
        assert!(diagnostics["diagnostics"].as_array().unwrap().iter().any(|diagnostic| diagnostic["rule_id"] == code), "{checked:?}");
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn generated_scoped_thread_retries_after_native_create_failure() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-thread-create-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        include_str!("stdlib_thread/scoped_create_failure.ak"),
    )
    .unwrap();
    let emitted = compiler(&directory)
        .args(["build", "--emit-llvm", "main.ak", "-o", "main.ll"])
        .output()
        .unwrap();
    assert!(emitted.status.success(), "{emitted:?}");

    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mode = std::env::var("AK_TEST_SANITIZERS").ok();
    sanitizers::run_with_link_flags(
        &directory,
        mode.as_deref(),
        &[
            &project.join("stdlib/thread.c"),
            &project.join("stdlib/runtime.c"),
            &project.join("tests/stdlib_thread/scoped_create_failure.c"),
        ],
        &["-Wl,--wrap=pthread_create"],
    );
    fs::remove_dir_all(directory).unwrap();
}
