#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{
    fs,
    net::TcpListener,
    path::Path,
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
            .args(["build", "main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );

        let mut program = Command::new(directory.join("program")).spawn().unwrap();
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

#[test]
fn tcp_accept_can_retry_after_handle_allocation_fails() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("akrilogos-net-accept-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program = directory.join("program");
    let built = Command::new("clang")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(root.join("stdlib"))
        .arg(root.join("tests/stdlib_net/accept.c"))
        .arg(root.join("stdlib/runtime.c"))
        .args(["-Wl,--wrap=malloc", "-o"])
        .arg(&program)
        .output()
        .unwrap();
    let result = built
        .status
        .success()
        .then(|| Command::new(&program).output().unwrap());
    fs::remove_dir_all(directory).unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let result = result.unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
