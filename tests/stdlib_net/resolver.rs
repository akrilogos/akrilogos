use akrilogos::{CompileMode, Project};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, UdpSocket},
    process::Command,
    time::{Duration, Instant},
};

// Use private config files and an ephemeral port for this test process
// only. The string constants keep their original size and trailing NUL.
fn file_literal(path: &str) -> String {
    path.bytes()
        .map(|b| format!("\\{b:02X}"))
        .collect::<String>()
}

fn dns_response(question: &[u8], flags: u16, answers: u16, data: &[u8]) -> Vec<u8> {
    let mut reply = question.to_vec();
    reply[2..4].copy_from_slice(&flags.to_be_bytes());
    reply[6..8].copy_from_slice(&answers.to_be_bytes());
    reply.extend_from_slice(data);
    reply
}

#[test]
fn resolves_hosts_aliases_and_truncated_dns_replies() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("ak-net-dns-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let v6 = TcpListener::bind(("::1", port)).ok();
    let udp = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let dns = udp.local_addr().unwrap();
    let tcp = TcpListener::bind(dns).unwrap();
    let timeout = Duration::from_secs(5);
    udp.set_read_timeout(Some(timeout)).unwrap();
    tcp.set_nonblocking(true).unwrap();

    let source = include_str!("resolver.ak")
        .replace("TEST_PORT", &port.to_string())
        .replace(
            "IPV6_HOST",
            if v6.is_some() {
                "v6.test."
            } else {
                "127.0.0.1"
            },
        );
    let main = dir.join("main.ak");
    fs::write(&main, source).unwrap();
    // A partial alias at 4096 must not match "missing.test", and a
    // complete alias beyond the first read must still resolve at EOF.
    let mut hosts = b"127.0.0.1 static.test".to_vec();
    hosts.resize(hosts.len() + 300, b'x');
    hosts.extend_from_slice(b"\n127.0.0.1 ");
    hosts.resize(4096 - "missing.test".len(), b' ');
    hosts.extend_from_slice(b"missing.test.invalid # missing.test\n127.0.0.1 ");
    hosts.resize(8192 - 3, b' ');
    hosts.extend_from_slice(b"STATIC.TEST");
    fs::write(dir.join("test.hosts"), hosts).unwrap();
    fs::write(
        dir.join("test.resolv.conf"),
        b"nameserver 127.0.0.1\nsearch test\noptions timeout:2 attempts:1\n",
    )
    .unwrap();
    let project = Project::load(&main).unwrap();
    let mut ir = project.compile(CompileMode::Executable).unwrap();
    for (path, replacement) in [
        ("/etc/hosts", "test.hosts"),
        ("/etc/resolv.conf", "test.resolv.conf"),
    ] {
        assert_eq!(path.len(), replacement.len());
        assert!(ir.contains(&file_literal(path)));
        ir = ir.replace(&file_literal(path), &file_literal(replacement));
    }
    let numeric_resolver = ", i32 53, i64 ";
    assert_eq!(ir.matches(numeric_resolver).count(), 1);
    ir = ir.replace(numeric_resolver, &format!(", i32 {}, i64 ", dns.port()));
    fs::write(dir.join("main.ll"), ir).unwrap();
    let built = Command::new("clang")
        .current_dir(&dir)
        .args(["-O2", "main.ll", "-o", "program"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let mut child = Command::new(dir.join("program"))
        .current_dir(&dir)
        .spawn()
        .unwrap();

    let exchange = |name: &[u8], kind: u16, flags: u16, count: u16, records: &[u8]| {
        let mut buf = [0; 512];
        let (len, peer) = udp.recv_from(&mut buf).unwrap();
        let q = &buf[..len];
        assert_eq!(&q[12..len - 4], name);
        assert_eq!(&q[len - 4..len - 2], &kind.to_be_bytes());
        udp.send_to(&dns_response(q, flags, count, records), peer)
            .unwrap();
    };
    let a = b"\xc0\x0c\0\x01\0\x01\0\0\0\x3c\0\x04\x7f\0\0\x01";
    // A compressed CNAME target followed by the A record for that target.
    exchange(
        b"\x05alias\x04test\0",
        1,
        0x8180,
        2,
        b"\xc0\x0c\0\x05\0\x01\0\0\0\x3c\0\x07\x04real\xc0\x12\
          \xc0\x28\0\x01\0\x01\0\0\0\x3c\0\x04\x7f\0\0\x01",
    );
    for kind in [1, 28] {
        exchange(b"\x07missing\x04test\0", kind, 0x8183, 0, &[]);
    }
    exchange(b"\x06stream\x04test\0", 1, 0x8380, 0, &[]);
    let deadline = Instant::now() + timeout;
    let mut connection = loop {
        match tcp.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("{e}"),
        }
    };
    connection.set_nonblocking(false).unwrap();
    connection.set_read_timeout(Some(timeout)).unwrap();
    let mut len = [0; 2];
    connection.read_exact(&mut len).unwrap();
    let mut q = vec![0; u16::from_be_bytes(len) as usize];
    connection.read_exact(&mut q).unwrap();
    assert_eq!(&q[12..q.len() - 4], b"\x06stream\x04test\0");
    let reply = dns_response(&q, 0x8180, 1, a);
    connection
        .write_all(&(reply.len() as u16).to_be_bytes())
        .unwrap();
    connection.write_all(&reply).unwrap();
    if v6.is_some() {
        exchange(b"\x02v6\x04test\0", 1, 0x8180, 0, &[]);
        exchange(
            b"\x02v6\x04test\0",
            28,
            0x8180,
            1,
            b"\xc0\x0c\0\x1c\0\x01\0\0\0\x3c\0\x10\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01",
        );
    }
    assert_eq!(child.wait().unwrap().code(), Some(0));
    fs::remove_dir_all(dir).unwrap();
}
