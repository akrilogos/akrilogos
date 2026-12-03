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
