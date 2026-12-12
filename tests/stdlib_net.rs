#![cfg(any(target_os = "linux", target_os = "macos", windows))]
#[cfg(target_os = "linux")]
#[path = "stdlib_net/resolver.rs"]
mod resolver;

use std::{
    fs,
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn exchanges_tcp_streams_and_udp_datagrams() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-net-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let ipv6_available = TcpListener::bind(("::1", 0)).is_ok();
    let executable = directory.join(if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    });
    for host in ["127.0.0.1", "::1"] {
        if host == "::1" && !ipv6_available {
            continue;
        }
        fs::write(
            directory.join("main.ak"),
            include_str!("stdlib_net/main.ak").replace("LOOPBACK_HOST", host),
        )
        .unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&directory)
            .args(["build", "main.ak", "-o"])
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );

        let mut program = Command::new(&executable).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = program.try_wait().unwrap() {
                assert_eq!(status.code(), Some(0), "{host}");
                break;
            }
            if Instant::now() >= deadline {
                let _ = program.kill();
                program.wait().unwrap();
                panic!("network exchange timed out on {host}");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn tcp_accept_can_retry_after_handle_allocation_fails() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
    };
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-net-accept-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let program = directory.join("program");
    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .args(["build", "tests/stdlib_net/accept.ak", "-o"])
        .arg(&program)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");

    let mut child = Command::new(&program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut input = child.stdin.take().unwrap();
    assert_eq!(lines.next().unwrap().unwrap(), "queued");

    // The native socket handle is a mapping. Lower only the child's soft
    // address-space limit for the first accept, then restore it for retry.
    let pid = child.id().to_string();
    let limit = |arg: &str| {
        let output = Command::new("prlimit")
            .env("LC_ALL", "C")
            .args([
                "--pid",
                &pid,
                "--raw",
                "--noheadings",
                "--output",
                "SOFT",
                arg,
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let original = limit("--as");
    limit("--as=0:");
    input.write_all(&[1]).unwrap();
    assert_eq!(lines.next().unwrap().unwrap(), "retry");
    limit(&format!("--as={}:", original.trim()));
    input.write_all(&[2]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("retry lost the pending connection");
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(child.wait().unwrap().success());
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn numeric_addresses_preserve_previous_values_on_failure() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let directory = std::env::temp_dir().join(format!("ak-net-address-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let program = directory.join("program");
    for release in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ak"));
        cmd.args(["build", "tests/stdlib_net/address.ak", "-o"])
            .arg(&program);
        if release {
            cmd.arg("--release");
        }
        let build = cmd.output().unwrap();
        assert!(build.status.success(), "{build:?}");
        assert_eq!(Command::new(&program).status().unwrap().code(), Some(0));
    }
    fs::remove_dir_all(directory).unwrap();
}
