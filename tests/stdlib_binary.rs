#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{fs, process::Command};

#[test]
fn transforms_and_hashes_checked_byte_ranges() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-binary-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        include_str!("stdlib_binary/main.ak"),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let result = Command::new(directory.join("program")).status().unwrap();
    assert_eq!(result.code(), Some(0));
    fs::remove_dir_all(directory).unwrap();
}
