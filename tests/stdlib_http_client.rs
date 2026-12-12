use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

fn generate_certificate(directory: &Path) {
    let certificate = Command::new("openssl")
        .current_dir(directory)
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
}

fn build_client(directory: &Path, template: &str, protocol: &str, port: &str, release: bool) {
    let source = template
        .replace("PROTOCOL", protocol)
        .replace("TEST_PORT", port);
    fs::write(directory.join("main.ak"), source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ak"));
    command
        .current_dir(directory)
        .args(["build", "main.ak", "-o", "program"]);
    if release {
        command.arg("--release");
    }
    let built = command.output().unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

#[test]
#[ignore = "requires Python with h2 and aioquic, OpenSSL, and libcurl with HTTP/2 and HTTP/3"]
fn multiplexes_http2_and_http3_on_a_single_connection() {
    let directory =
        std::env::temp_dir().join(format!("akrilogos-http-client-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    generate_certificate(&directory);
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
            for release in [false, true] {
                build_client(
                    &directory,
                    include_str!("stdlib_http_client/main.ak"),
                    protocol,
                    port,
                    release,
                );
                let run = Command::new(directory.join("program"))
                    .current_dir(&directory)
                    .env("no_proxy", "127.0.0.1")
                    .output()
                    .unwrap();
                assert!(
                    run.status.success(),
                    "{protocol} (release={release}) returned {:?}",
                    run.status.code()
                );
            }
        }
    });
    let _ = server.kill();
    server.wait().unwrap();
    fs::remove_dir_all(directory).unwrap();
    if let Err(error) = verification {
        std::panic::resume_unwind(error);
    }
}

#[test]
#[ignore = "requires Go 1.26+, OpenSSL, and a libcurl HTTP/2 and HTTP/3 build with hybrid TLS support"]
fn negotiates_hybrid_tls_and_connects_to_classical_only_peers() {
    let directory = std::env::temp_dir().join(format!("akrilogos-http-pqc-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let verification = std::panic::catch_unwind(|| {
        generate_certificate(&directory);
        let built = Command::new("go")
            .current_dir(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/stdlib_http_client/pqc"
            ))
            .args(["build", "-mod=readonly", "-o"])
            .arg(directory.join("server"))
            .arg(".")
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let mut server = Command::new(directory.join("server"))
            .current_dir(&directory)
            .args(["cert.pem", "key.pem"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let server_stdout = server.stdout.take().unwrap();
        let exchanges = std::panic::catch_unwind(|| {
            let mut stdout = BufReader::new(server_stdout);
            for group in ["X25519MLKEM768", "X25519"] {
                let mut ports = String::new();
                stdout.read_line(&mut ports).unwrap();
                let ports: Vec<_> = ports.split_whitespace().collect();
                assert_eq!(ports.len(), 2, "the TLS fixture did not report both ports");
                for (protocol, port) in ["Http2", "Http3"].into_iter().zip(ports) {
                    build_client(
                        &directory,
                        include_str!("stdlib_http_client/pqc/main.ak"),
                        protocol,
                        port,
                        false,
                    );
                    let run = Command::new(directory.join("program"))
                        .current_dir(&directory)
                        .env("no_proxy", "127.0.0.1")
                        .output()
                        .unwrap();
                    assert!(
                        run.status.success(),
                        "{protocol} with {group}: {:?}",
                        run.status
                    );
                    assert_eq!(
                        String::from_utf8_lossy(&run.stdout),
                        group,
                        "{protocol} negotiated a different TLS group"
                    );
                }
            }
        });
        let _ = server.kill();
        server.wait().unwrap();
        if let Err(error) = exchanges {
            std::panic::resume_unwind(error);
        }
    });
    fs::remove_dir_all(directory).unwrap();
    if let Err(error) = verification {
        std::panic::resume_unwind(error);
    }
}
