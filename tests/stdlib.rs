use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const COMPILER: &str = env!("CARGO_BIN_EXE_akrilogos");

fn compiler(directory: &Path) -> Command {
    let mut command = Command::new(COMPILER);
    command.current_dir(directory);
    command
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
        ("use std::io::read_byte; fn main() -> u32 { return read_byte(); }", "E001"),
        ("use std::io::ak_std_read_byte;", "is private"),
        ("use std::missing::read_byte;", "unknown standard library module"),
        ("fn main() -> bool { return primitive_eq_u32(0u32, 0u32); }", "unknown function"),
        ("use std::mem::swap; fn main() -> unit { var x: u32 = 0u32; region 'r { swap['r, u32](borrow_mut['r](x), borrow_mut['r](x)); } return unit; }", "B002"),
        ("use std::bytes::empty_byte_buffer; fn main() -> unit effects(foreign) { let buffer: own ByteBuffer = empty_byte_buffer(); return unit; }", "O003"),
        ("use std::io::read_byte_from; fn main(input: own Stdin) -> unit { return unit; }", "O003"),
        ("use std::io::read_byte_from; extern \"c\" fn forge() -> own Stdin effects(foreign);", "C002"),
        ("use std::io::read_byte_from; use std::io::release_stdout; fn main(output: own Stdout) -> u32 effects(block, foreign, io, nondeterministic) { var byte: u32 = 0u32; region 'r { byte = read_byte_from['r](borrow['r](output)); } release_stdout(move(output)); return copy(byte); }", "T001"),
        ("use std::bytes::byte_len; extern \"c\" fn forge() -> own ByteBuffer effects(foreign);", "C002"),
    ] {
        fs::write(directory.join("main.ak"), source).unwrap();
        let checked = compiler(&directory).args(["check", "--json", "main.ak"]).output().unwrap();
        assert_eq!(checked.status.code(), Some(1), "{checked:?}");
        assert!(String::from_utf8_lossy(&checked.stdout).contains(diagnostic), "{checked:?}");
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
        if eq_u32(byte_len['inspect](copy(view)), 4u32) {
            if eq_u32(byte_at['inspect](copy(view), 0u32), 0u32) {
                if eq_u32(byte_at['inspect](copy(view), 3u32), 90u32) {
                    bytes_ok = eq_u32(byte_at['inspect](copy(view), 4u32), 256u32);
                } else {}
            } else {}
        } else {}
    }
    release_byte_buffer(move(buffer));
    if copy(appended) {} else { return false; }
    if copy(rejected) {} else { return false; }
    if copy(limited) {} else { return false; }
    if copy(finished) {} else { return false; }
    return copy(bytes_ok);
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    if eq_u8(saturating_add_u8(255u8, 1u8), 255u8) {} else { return 1u32; }
    if eq_u16(saturating_sub_u16(0u16, 1u16), 0u16) {} else { return 2u32; }
    if eq_u32(wrapping_mul_u32(2147483648u32, 2u32), 0u32) {} else { return 3u32; }
    if eq_u64(wrapping_add_u64(18446744073709551615u64, 1u64), 0u64) {} else { return 4u32; }
    if eq_usize(max_usize(wrapping_sub_usize(0usize, 1usize), 1usize), 18446744073709551615usize) {} else { return 5u32; }
    var left: u32 = read_byte();
    var right: u32 = 255u32;
    if read_is_error(copy(left)) { return 10u32; } else {}
    region 'r {
        swap['r, u32](borrow_mut['r](left), borrow_mut['r](right));
    }
    if eq_u32(copy(left), 255u32) {} else { return 6u32; }
    if is_ascii_hexdigit(copy(right)) {} else { return 7u32; }
    if write_byte(to_ascii_uppercase(copy(right))) {} else { return 8u32; }
    region 'r {
        if eq_u32(replace['r, u32](borrow_mut['r](right), 10u32), 97u32) {} else { return 9u32; }
    }
    if check_stdin() {} else { return 16u32; }
    if read_is_eof(read_byte()) {} else { return 11u32; }
    if write_byte(256u32) { return 12u32; } else {}
    if write_u64(18446744073709551615u64) {} else { return 13u32; }
    if write_byte(copy(right)) {} else { return 14u32; }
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
        if eq_u32(byte_len['empty](copy(view)), 0u32) {} else { ok = false; }
        if eq_u32(byte_at['empty](copy(view), 0u32), 256u32) {} else { ok = false; }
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
        if eq_u32(write_bytes_to['s, 'write](copy(output), copy(view), 4294967295u32, 2u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](copy(output), copy(view), 1u32, 2u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](copy(output), copy(view), 2u32, 0u32), 0u32) {} else { ok = false; }
        if eq_u32(write_bytes_to['s, 'write](copy(output), copy(view), 1u32, 1u32), 1u32) {} else { ok = false; }
    }
    release_byte_buffer(move(buffer));
    return copy(ok);
}

fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var status: u32 = 0u32;
    region 's {
        let stream: &'s Stdout = borrow['s](output);
        if write_buffer['s](copy(stream)) {
            if flush_output['s](copy(stream)) {} else { status = 11u32; }
        } else {
            status = 10u32;
        }
    }
    release_stdout(move(output));
    return copy(status);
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
    fs::write(
        directory.join("fixture.c"),
        r#"
#include <assert.h>
#include "io.c"

static unsigned allocation_attempts;

void *__real_realloc(void *, size_t);
void *__wrap_realloc(void *pointer, size_t size) {
    if (++allocation_attempts == 2) {
        return NULL;
    }
    return __real_realloc(pointer, size);
}

int main(void) {
    const Allocator *allocator = ak_std_system_allocator();
    ByteBuffer *buffer = ak_std_empty_byte_buffer();
    assert(ak_std_read_stdin_to_end(&buffer, &allocator, 5001) == 3);
    assert(ak_std_byte_len(&buffer) == 4096);
    assert(ak_std_byte_at(&buffer, 4095) == 'x');
    assert(ak_std_read_byte() == 'y');
    assert(ak_std_read_stdin_to_end(&buffer, &allocator, 5000) == 0);
    assert(ak_std_byte_len(&buffer) == 5000);
    assert(ak_std_byte_at(&buffer, 4096) == 'z');
    ak_std_release_byte_buffer(buffer);
    ak_std_release_allocator(allocator);
    return 0;
}
"#,
    )
    .unwrap();
    let stdlib = Path::new(env!("CARGO_MANIFEST_DIR")).join("stdlib");
    let mut input = vec![b'x'; 4096];
    input.push(b'y');
    input.resize(5001, b'z');
    fs::write(directory.join("input"), input).unwrap();
    for level in ["-O0", "-O2"] {
        let built = Command::new("clang")
            .current_dir(&directory)
            .args([level, "-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
            .arg(&stdlib)
            .args(["fixture.c", "-Wl,--wrap=realloc", "-o", "program"])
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
    let classes: [(&str, AsciiPredicate); 8] = [
        ("is_ascii", |byte| byte.is_ascii()),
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
    match read_byte_result['s](copy(input)) {
        ReadByte::Byte(byte) {
            if eq_u32(copy(byte), 255u32) {} else { return 11u32; }
        }
        ReadByte::Eof { return 12u32; }
        ReadByte::IoError { return 13u32; }
    }

    let allocator: own Allocator = system_allocator();
    var buffer: own ByteBuffer = empty_byte_buffer();
    var result: ReadToEnd = ReadToEnd::Complete;
    region 'read {
        result = read_to_end['s, 'read, 'read](copy(input), borrow_mut['read](buffer), borrow['read](allocator), 1u32);
    }
    release_allocator(move(allocator));
    var status: u32 = 0u32;
    match copy(result) {
        ReadToEnd::Complete {}
        ReadToEnd::IoError {
            release_byte_buffer(move(buffer));
            return 21u32;
        }
        ReadToEnd::LimitExceeded { status = 22u32; }
        ReadToEnd::AllocationFailed {
            release_byte_buffer(move(buffer));
            return 23u32;
        }
    }
    region 'inspect {
        let view: &'inspect ByteBuffer = borrow['inspect](buffer);
        match get_byte['inspect](copy(view), 0u32) {
            ByteAt::Byte(byte) {
                if eq_u32(copy(byte), 0u32) {} else { status = 31u32; }
            }
            ByteAt::OutOfBounds { status = 32u32; }
        }
        match get_byte['inspect](copy(view), 1u32) {
            ByteAt::Byte(byte) { status = 33u32; }
            ByteAt::OutOfBounds {}
        }
    }
    release_byte_buffer(move(buffer));
    return copy(status);
}

fn main(input: own Stdin) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var status: u32 = 0u32;
    region 'read {
        status = check_input['read](borrow['read](input));
    }
    release_stdin(move(input));
    return copy(status);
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
    fs::write(
        directory.join("allocator.c"),
        "#include <stdlib.h>\nvoid *__wrap_realloc(void *p, size_t n) { (void)p; (void)n; return NULL; }\n",
    )
    .unwrap();
    let built = Command::new("clang")
        .current_dir(&directory)
        .args(["-Wno-override-module", "program.ll", "allocator.c"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("stdlib/io.c"))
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
