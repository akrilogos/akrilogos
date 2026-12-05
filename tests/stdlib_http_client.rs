use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};

#[test]
#[ignore = "requires Python with h2 and aioquic, OpenSSL, and libcurl with HTTP/2 and HTTP/3"]
fn multiplexes_http2_and_http3_on_a_single_connection() {
    let directory =
        std::env::temp_dir().join(format!("akrilogos-http-client-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let certificate = Command::new("openssl")
        .current_dir(&directory)
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
            "-keyout",
            "key.pem",
            "-out",
            "cert.pem",
        ])
        .output()
        .unwrap();
    assert!(
        certificate.status.success(),
        "{}",
        String::from_utf8_lossy(&certificate.stderr)
    );

    let python = std::env::var_os("AK_HTTP_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let mut server = Command::new(python)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/stdlib_http_client/server.py"
        ))
        .current_dir(&directory)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ports = String::new();
    BufReader::new(server.stdout.take().unwrap())
        .read_line(&mut ports)
        .unwrap();

    let verification = std::panic::catch_unwind(|| {
        let ports = ports.split_whitespace().collect::<Vec<_>>();
        assert_eq!(ports.len(), 2, "the HTTP fixture did not report both ports");
        for (protocol, port) in ["Http2", "Http3"].into_iter().zip(ports) {
            let source = include_str!("stdlib_http_client/main.ak")
                .replace("PROTOCOL", protocol)
                .replace("TEST_PORT", port);
            fs::write(directory.join("main.ak"), source).unwrap();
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
            let run = Command::new(directory.join("program"))
                .current_dir(&directory)
                .output()
                .unwrap();
            assert!(
                run.status.success(),
                "{protocol} returned {:?}",
                run.status.code()
            );
        }
    });
    let _ = server.kill();
    server.wait().unwrap();
    fs::remove_dir_all(directory).unwrap();
    if let Err(error) = verification {
        std::panic::resume_unwind(error);
    }
}
