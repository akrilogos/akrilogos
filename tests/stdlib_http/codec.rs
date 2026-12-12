use super::PROGRAM_NAME;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Fixture(PathBuf);

impl Fixture {
    fn build(name: &str, release: bool) -> Self {
        let root = std::env::temp_dir().join(format!("ak-http-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root);
        let mut command = Command::new(env!("CARGO_BIN_EXE_ak"));
        command
            .arg("build")
            .arg(format!("tests/stdlib_http/{name}.ak"))
            .arg("-o")
            .arg(fixture.0.join(PROGRAM_NAME));
        if release {
            command.arg("--release");
        }
        let build = command.output().unwrap();
        assert!(build.status.success(), "{build:?}");
        #[cfg(target_os = "linux")]
        assert_standalone(&fixture.0.join(PROGRAM_NAME));
        fixture
    }

    fn run(&self, input: &[u8], code: i32) -> Vec<u8> {
        let mut child = Command::new(self.0.join(PROGRAM_NAME))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(
            result.status.code(),
            Some(code),
            "prefix {:?}, {} bytes",
            &input[..input.len().min(80)],
            input.len()
        );
        result.stdout
    }

    fn parse(&self, mode: u8, limit: u8, wire: &[u8], code: i32) -> Vec<u8> {
        let out = self.run(&[&[mode, limit][..], wire].concat(), code);
        if code != 0 {
            assert_eq!(out, b"!", "failed parse changed the output prefix");
        }
        out
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "linux")]
pub(super) fn assert_standalone(file: &std::path::Path) {
    // Both native Linux targets use ELF64 LE. PT_INTERP and PT_DYNAMIC
    // indicate a dependency on the system loader or shared libraries.
    let bytes = fs::read(file).unwrap();
    assert_eq!(&bytes[..4], b"\x7fELF");
    let offset = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
    let stride = u16::from_le_bytes(bytes[54..56].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(bytes[56..58].try_into().unwrap()) as usize;
    for i in 0..count {
        let start = offset + i * stride;
        let kind = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
        assert!(!matches!(kind, 2 | 3), "dynamic dependency in {file:?}");
    }
}

#[test]
fn preserves_wire_fields_and_framing_errors() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    for release in [false, true] {
        let codec = Fixture::build("codec", release);
        let request = b"PATCH /a?b=c HTTP/1.1\r\nHost: local\r\nx-test: one\r\nX-test: \ttwo \t\r\nContent-Length: 3\r\n\r\n";
        assert_eq!(
            codec.parse(0, 3, &[request.as_slice(), b"a\0b"].concat(), 0),
            [
                b"\x0b0\0PATCH\0/a?b=c\0\0two\0".as_slice(),
                request,
                b"!a\0b"
            ]
            .concat()
        );
        let info = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\n\r\n";
        let final_head = b"HTTP/1.1 200 All good\r\nTransfer-Encoding: cHuNkeD\r\n\r\n";
        let chunks = b"2;ext=\"a\\\"b\"; next = value\r\nx\0\r\n1\r\ny\r\n0\r\nX-End: ok\r\n\r\n";
        let response = [info.as_slice(), final_head, chunks].concat();
        assert_eq!(
            codec.parse(1, 3, &response, 0),
            [
                b"\x0b200\0\0\0All good\0\0".as_slice(),
                final_head,
                b"!x\0y"
            ]
            .concat()
        );
        codec.parse(1, 2, &response, 4);
        let close = b"HTTP/1.0 404 \r\n\r\n";
        assert_eq!(
            codec.parse(1, 2, &[close.as_slice(), b"ab"].concat(), 0),
            [b"\x0a404\0\0\0\0\0".as_slice(), close, b"!ab"].concat()
        );
        for (mode, wire, result) in [
            (0, b"GET / HTTP/1.0\r\n\r\n".as_slice(), 0),
            (0, b"GET / HTTP/1.1\r\n\r\n", 1),
            (0, b"GET / HTTP/1.1\r\nHost: x\r\nhost: y\r\n\r\n", 1),
            (0, b"GET / HTTP/1.1\r\nHost: x\r\n\r\ny", 1),
            (0, b"GET / HTTP/1.0\r\nExpect: 100-continue\r\n\r\n", 5),
            (0, b"CONNECT x HTTP/1.1\r\nHost: x\r\n\r\n", 5),
            (1, b"HTTP/1.1 200 OK\n\n", 1),
            (1, b"HTTP/1.1 101 Switching\r\n\r\n", 5),
            (
                1,
                b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n",
                1,
            ),
            (1, b"HTTP/1.1 304 Unchanged\r\nContent-Length: 4\r\n\r\n", 0),
            (1, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nx", 2),
            (1, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nxyz", 1),
            (
                1,
                b"HTTP/1.0 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
                5,
            ),
            (
                1,
                b"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551615\r\n\r\n",
                4,
            ),
            (
                1,
                b"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551616\r\n\r\n",
                1,
            ),
            (
                1,
                b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na",
                1,
            ),
            (
                1,
                b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
                1,
            ),
            (2, b"HTTP/1.1 200 OK\r\nContent-Length: 65536\r\n\r\n", 0),
            (2, b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx", 1),
        ] {
            codec.parse(mode, 10, wire, result);
        }
        for (body, result) in [
            (b"1\r\na\r\n0\r\n".as_slice(), 2),
            (b"1\r\naX\n", 1),
            (b"1;name=\"bad\r\nx\r\n0\r\n\r\n", 1),
            (b"1\r\nx\r\n0\r\nContent-Length: 1\r\n\r\n", 1),
            (b"ffffffffffffffff\r\n", 4),
            (b"10000000000000000\r\n", 1),
        ] {
            codec.parse(1, 10, &[final_head.as_slice(), body].concat(), result);
        }
        let mut head = b"HTTP/1.1 200 OK\r\nX: ".to_vec();
        head.resize(16380, b'x');
        head.extend_from_slice(b"\r\n\r\n");
        codec.parse(1, 0, &head, 0);
        head.insert(100, b'y');
        codec.parse(1, 0, &head, 3);
        head.insert(100, b'y');
        codec.parse(1, 0, &head[..16384], 3);
        let mut trailers = b"X: ".to_vec();
        trailers.resize(16382, b'z');
        trailers.extend_from_slice(b"\r\n");
        codec.parse(
            1,
            0,
            &[final_head.as_slice(), b"0\r\n", &trailers].concat(),
            3,
        );
    }
}

#[test]
fn formats_requests_and_responses_atomically() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    for release in [false, true] {
        let format = Fixture::build("format", release);
        assert_eq!(
            format.run(&[], 0),
            b"prefixPOST /path?q=1 HTTP/1.1\r\nHost: local\r\nContent-Length: 3\r\nConnection: close\r\nX-Empty:\r\n\r\na\0b\
            HTTP/1.1 201 Created\r\nContent-Length: 3\r\nConnection: close\r\n\r\na\0b\
            HTTP/1.1 200 \r\nContent-Length: 3\r\nConnection: close\r\n\r\n\
            HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n"
        );
    }
}
