#![cfg(all(
    any(target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]

use std::{fs, path::Path, process::Command};

#[test]
fn pqc_matches_nist_vectors_and_round_trips() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-pqc-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        include_str!("stdlib_crypto/pqc.ak"),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "--release", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    let result = built
        .status
        .success()
        .then(|| Command::new(directory.join("program")).status().unwrap());
    let config = directory.join("base-provider.cnf");
    fs::write(
        &config,
        "openssl_conf = init\n[init]\nproviders = providers\n[providers]\nbase = base\n[base]\nactivate = 1\n",
    )
    .unwrap();
    let base_only = built.status.success().then(|| {
        Command::new(directory.join("program"))
            .env("OPENSSL_CONF", &config)
            .status()
            .unwrap()
    });
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let alloc_check = directory.join("check-alloc");
    let alloc_built = Command::new("clang")
        .args(["-std=c11", "-I"])
        .arg(root.join("stdlib"))
        .arg(root.join("tests/stdlib_crypto/pqc_alloc.c"))
        .args(["-lcrypto", "-o"])
        .arg(&alloc_check)
        .output()
        .unwrap();
    let allocation = alloc_built
        .status
        .success()
        .then(|| Command::new(&alloc_check).output().unwrap());
    fs::remove_dir_all(directory).unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(
        alloc_built.status.success(),
        "{}",
        String::from_utf8_lossy(&alloc_built.stderr)
    );
    let result = result.unwrap();
    let allocation = allocation.unwrap();
    assert_eq!(
        base_only.unwrap().code(),
        Some(77),
        "key generation must report Unsupported for both algorithms with only the base provider"
    );
    if result.code() == Some(77)
        && allocation.status.code() == Some(77)
        && std::env::var_os("AK_TEST_REQUIRE_PQC").is_none()
    {
        // The fixture verified Unsupported and preserved buffers on a system without PQC.
        return;
    }
    assert!(result.success(), "PQC fixture returned {result}");
    assert!(
        allocation.status.success(),
        "{}",
        String::from_utf8_lossy(&allocation.stderr)
    );
}

#[test]
fn aead_signatures_and_key_agreement_match_known_answers() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }

    let directory = std::env::temp_dir().join(format!(
        "akrilogos-crypto-algorithms-{}",
        std::process::id()
    ));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        include_str!("stdlib_crypto/main.ak"),
    )
    .unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "--release", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    let result = built
        .status
        .success()
        .then(|| Command::new(directory.join("program")).status().unwrap());
    fs::remove_dir_all(directory).unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert_eq!(result.unwrap().code(), Some(0));
}

#[test]
fn crypto_appends_known_answers_and_checks_ranges() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-crypto-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        r#"
use std::bytes::AppendBytes;
use std::bytes::ByteRangeComparison;
use std::bytes::append_str;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::crypto::CryptoResult;
use std::crypto::append_random;
use std::crypto::hmac_sha256;
use std::crypto::sha256;
use std::crypto::sha512;
use std::crypto::timing_safe_equal;
use std::io::WriteBytes;
use std::io::release_stdout;
use std::io::write_output_bytes;
use std::num::eq_u32;

fn status(result: CryptoResult) -> u32 {
    match result {
        .Complete { return 0u32; }
        .OutOfBounds { return 1u32; }
        .LimitExceeded { return 2u32; }
        .AllocationFailed { return 3u32; }
        .BackendError { return 4u32; }
    }
}

fn run['a, 'o](allocator: &'a Allocator, output: &'o Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var input = empty_byte_buffer();
    var buffer = empty_byte_buffer();
    var result = 0u32;
    region 'r {
        match append_str['r, 'a](borrow_mut['r](input), allocator, "[abc]key") {
            .Complete {}
            .OutOfBounds { result = 1u32; }
            .LimitExceeded { result = 2u32; }
            .AllocationFailed { result = 3u32; }
        }
    }
    region 'r {
        let source = borrow['r](input);
        if eq_u32(status(sha256['r, 'a, 'r](borrow_mut['r](buffer), allocator, source, 1u32, 3u32)), 0u32) {} else { result = 4u32; }
    }
    region 'r {
        if eq_u32(status(sha512['r, 'a, 'r](borrow_mut['r](buffer), allocator, borrow['r](input), 8u32, 0u32)), 0u32) {} else { result = 5u32; }
    }
    region 'r {
        let source = borrow['r](input);
        if eq_u32(status(hmac_sha256['r, 'a, 'r, 'r](borrow_mut['r](buffer), allocator, source, 1u32, 3u32, source, 5u32, 3u32)), 0u32) {} else { result = 6u32; }
    }
    region 'r {
        let source = borrow['r](input);
        if eq_u32(status(sha256['r, 'a, 'r](borrow_mut['r](buffer), allocator, source, 9u32, 0u32)), 1u32) {} else { result = 7u32; }
    }
    region 'r {
        let source = borrow['r](input);
        if eq_u32(status(hmac_sha256['r, 'a, 'r, 'r](borrow_mut['r](buffer), allocator, source, 1u32, 3u32, source, 7u32, 2u32)), 1u32) {} else { result = 8u32; }
    }
    region 'r {
        if eq_u32(status(append_random['r, 'a](borrow_mut['r](buffer), allocator, 4294967295u32)), 2u32) {} else { result = 9u32; }
    }
    region 'r {
        if eq_u32(status(append_random['r, 'a](borrow_mut['r](buffer), allocator, 32u32)), 0u32) {} else { result = 10u32; }
    }
    region 'r {
        let bytes = borrow['r](buffer);
        let source = borrow['r](input);
        match timing_safe_equal['r, 'r](bytes, 0u32, bytes, 0u32, 32u32) {
            .Equal {}
            .NotEqual { result = 11u32; }
            .OutOfBounds { result = 12u32; }
        }
        match timing_safe_equal['r, 'r](bytes, 0u32, source, 1u32, 3u32) {
            .Equal { result = 13u32; }
            .NotEqual {}
            .OutOfBounds { result = 14u32; }
        }
        match timing_safe_equal['r, 'r](source, 9u32, bytes, 0u32, 0u32) {
            .Equal { result = 15u32; }
            .NotEqual { result = 16u32; }
            .OutOfBounds {}
        }
        match write_output_bytes['o, 'r](output, bytes, 0u32, byte_len['r](bytes)) {
            .Complete {}
            .ShortWrite(count) { result = 17u32; }
            .OutOfBounds { result = 18u32; }
        }
    }
    release_byte_buffer(move(buffer));
    release_byte_buffer(move(input));
    return result;
}

fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var result = 0u32;
    region 'r {
        result = run['r, 'r](borrow['r](allocator), borrow['r](output));
    }
    release_allocator(move(allocator));
    release_stdout(move(output));
    return result;
}
"#,
    )
    .unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "--release", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let result = Command::new(directory.join("program")).output().unwrap();
    fs::remove_dir_all(directory).unwrap();
    assert!(result.status.success(), "{:?}", result.status);
    assert_eq!(result.stdout.len(), 160);
    let digest_bytes: String = result.stdout[..128]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest_bytes,
        concat!(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce",
            "47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
            "9c196e32dc0175f86f4b1cb89289d6619de6bee699e4c378e68309ed97a1a6ab"
        )
    );
}
