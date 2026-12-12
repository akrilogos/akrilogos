#![cfg(any(target_os = "linux", target_os = "macos", windows))]
#[path = "stdlib_http/codec.rs"]
mod codec;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const PROGRAM_NAME: &str = if cfg!(windows) {
    "program.exe"
} else {
    "program"
};

#[test]
fn parses_and_exchanges_http_messages() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }
    let directory = std::env::temp_dir().join(format!("akrilogos-http-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    fs::write(
        directory.join("main.ak"),
        PROGRAM.replace(
            "UPSTREAM_PORT",
            &upstream.local_addr().unwrap().port().to_string(),
        ),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "main.ak", "-o", PROGRAM_NAME])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    #[cfg(target_os = "linux")]
    codec::assert_standalone(&directory.join(PROGRAM_NAME));
    let mut program = Command::new(directory.join(PROGRAM_NAME))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let port = line
        .trim()
        .parse::<u16>()
        .unwrap_or_else(|_| panic!("program did not report a port: {:?}", program.wait()));

    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let timeout = Duration::from_secs(5);
    client.set_read_timeout(Some(timeout)).unwrap();
    // A line longer than the TCP read buffer must survive multiple reads.
    let padding = "p".repeat(5000);
    write!(
        client,
        "HEAD /resource HTTP/1.1\r\nX-Pad: {padding}\r\nHost: localhost\r\n\r\n"
    )
    .unwrap();
    let mut reply = Vec::new();
    client.read_to_end(&mut reply).unwrap();
    assert_eq!(
        reply,
        b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\n"
    );

    upstream.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + timeout;
    let mut connection = loop {
        match upstream.accept() {
            Ok((connection, _)) => break connection,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert_eq!(program.try_wait().unwrap(), None);
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{error}"),
        }
    };
    connection.set_nonblocking(false).unwrap();
    connection.set_read_timeout(Some(timeout)).unwrap();
    let request =
        b"GET / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let mut received = vec![0; request.len()];
    connection.read_exact(&mut received).unwrap();
    assert_eq!(received, request);
    connection
        .write_all(b"HTTP/1.1 103 Early Hints\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX-Test: one\r\nx-test: two\r\n")
        .unwrap();
    write!(
        connection,
        "\r\n3;name=\"{padding}\"\r\na\0b\r\n0\r\nX-End: {padding}\r\n\r\n"
    )
    .unwrap();

    assert_eq!(program.wait().unwrap().code(), Some(0));
    fs::remove_dir_all(directory).unwrap();
}

const PROGRAM: &str = r#"
use std::bytes::AppendBytes;
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::http::HttpResult;
use std::http::accept;
use std::http::append_header;
use std::http::close_connection;
use std::http::close_listener;
use std::http::empty_connection;
use std::http::empty_head;
use std::http::empty_listener;
use std::http::fetch;
use std::http::format_request;
use std::http::format_response;
use std::http::listen;
use std::http::local_port;
use std::http::parse_response;
use std::http::receive_request;
use std::http::release_head;
use std::http::respond;
use std::http::status;
use std::io::write_u32;
use std::io::println;
use std::num::eq_u32;

fn result_code(result: HttpResult) -> u32 {
    match result {
        .Complete { return 0u32; }
        .InvalidMessage { return 1u32; }
        .Truncated { return 2u32; }
        .HeadTooLarge { return 3u32; }
        .BodyTooLarge { return 4u32; }
        .Unsupported { return 5u32; }
        .AllocationFailed { return 6u32; }
        .NotFound { return 7u32; }
        .InvalidState { return 8u32; }
        .IoError { return 9u32; }
        .ResolutionFailed { return 10u32; }
    }
}

fn check_memory['a](allocator: &'a Allocator) -> bool effects(allocate, foreign, release) {
    var wire: own ByteBuffer = empty_byte_buffer();
    var body: own ByteBuffer = empty_byte_buffer();
    var head: own HttpHead = empty_head();
    var parsed: u32 = 0u32;
    var code: u32 = 0u32;
    var length: u32 = 0u32;
    region 'r {
        let result: AppendBytes = append_str['r, 'a](borrow_mut['r](wire), allocator, "HTTP/1.0 201 Created\r\n\r\nx");
    }
    region 'r {
        parsed = result_code(parse_response['r, 'r, 'r, 'a](borrow['r](wire), false, borrow_mut['r](head), borrow_mut['r](body), allocator, 1u32));
    }
    region 'r {
        clear_bytes['r](borrow_mut['r](wire));
    }
    region 'r {
        let result: AppendBytes = append_str['r, 'a](borrow_mut['r](wire), allocator, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\ny\r\n2\r\nz");
    }
    region 'r {
        code = result_code(parse_response['r, 'r, 'r, 'a](borrow['r](wire), false, borrow_mut['r](head), borrow_mut['r](body), allocator, 10u32));
    }
    var saved: u32 = 0u32;
    region 'r {
        length = byte_len['r](borrow['r](body));
        saved = status['r](borrow['r](head));
    }
    release_head(move(head));
    release_byte_buffer(move(wire));
    release_byte_buffer(move(body));
    if eq_u32(parsed, 0u32) {} else { return false; }
    if eq_u32(code, 2u32) {} else { return false; }
    if eq_u32(saved, 201u32) {} else { return false; }
    return eq_u32(length, 1u32);
}

fn exchange['a](allocator: &'a Allocator, connection: own HttpConnection) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var channel: own HttpConnection = move(connection);
    var state: u32 = 0u32;
    var head: own HttpHead = empty_head();
    var wire: own ByteBuffer = empty_byte_buffer();
    var body: own ByteBuffer = empty_byte_buffer();
    var payload: own ByteBuffer = empty_byte_buffer();
    var outcome: u32 = 0u32;
    region 'r {
        outcome = result_code(receive_request['r, 'r, 'r, 'a](borrow_mut['r](channel), borrow_mut['r](head), borrow_mut['r](body), allocator, 0u32));
        let result: AppendBytes = append_str['r, 'a](borrow_mut['r](payload), allocator, "x");
    }
    // HEAD forbids the payload on the wire. Failed validation sends no
    // bytes and leaves the connection available for a corrected response.
    region 'r {
        let formatted = format_response['r, 'a, 'r](borrow_mut['r](wire), allocator, 200u32, "OK", "", borrow['r](payload), false);
        let rejected = respond['r, 'r](borrow_mut['r](channel), borrow['r](wire));
        if !(formatted is .Complete and rejected is .InvalidMessage) { outcome = 21u32; }
        clear_bytes['r](borrow_mut['r](wire));
    }
    region 'r {
        state = result_code(format_response['r, 'a, 'r](borrow_mut['r](wire), allocator, 200u32, "OK", "", borrow['r](payload), true));
    }
    if eq_u32(outcome, 0u32) {
        if eq_u32(state, 0u32) {
            region 'r {
                outcome = result_code(respond['r, 'r](borrow_mut['r](channel), borrow['r](wire)));
                let repeated = respond['r, 'r](borrow_mut['r](channel), borrow['r](wire));
                let read_again = receive_request['r, 'r, 'r, 'a](borrow_mut['r](channel), borrow_mut['r](head), borrow_mut['r](body), allocator, 0u32);
                if !(repeated is .InvalidState and read_again is .InvalidState) { outcome = 22u32; }
            }
        } else { outcome = 16u32; }
    } else {}
    close_connection(move(channel));
    region 'r {
        clear_bytes['r](borrow_mut['r](payload));
        clear_bytes['r](borrow_mut['r](wire));
    }
    if eq_u32(outcome, 0u32) {
        region 'r {
            outcome = result_code(format_request['r, 'a, 'r](borrow_mut['r](wire), allocator, "GET", "/", "localhost", "", borrow['r](payload)));
        }
    } else {}
    if eq_u32(outcome, 0u32) {
        region 'r {
            outcome = result_code(fetch['r, 'r, 'r, 'a]("127.0.0.1", UPSTREAM_PORTu32, borrow['r](wire), borrow_mut['r](head), borrow_mut['r](body), allocator, 3u32));
        }
    } else {}
    if eq_u32(outcome, 0u32) {
        region 'r {
            outcome = result_code(append_header['r, 'r, 'a](borrow['r](head), "X-TEST", 1u32, borrow_mut['r](payload), allocator));
            if eq_u32(status['r](borrow['r](head)), 200u32) {} else { outcome = 17u32; }
            if eq_u32(byte_at['r](borrow['r](body), 1u32), 0u32) {} else { outcome = 18u32; }
            if eq_u32(byte_at['r](borrow['r](body), 2u32), 98u32) {} else { outcome = 19u32; }
        }
        region 'r {
            if eq_u32(byte_at['r](borrow['r](payload), 0u32), 116u32) {} else { outcome = 20u32; }
        }
    } else {}
    release_head(move(head));
    release_byte_buffer(move(wire));
    release_byte_buffer(move(body));
    release_byte_buffer(move(payload));
    return outcome;
}

fn run['a](allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    if check_memory['a](allocator) {} else { return 11u32; }
    var listener: own HttpListener = empty_listener();
    var state: u32 = 0u32;
    var port: u32 = 0u32;
    region 'r {
        state = result_code(listen['r](borrow_mut['r](listener), "127.0.0.1", 0u32));
    }
    if eq_u32(state, 0u32) {} else {
        close_listener(move(listener));
        return 12u32;
    }
    region 'r {
        port = local_port['r](borrow['r](listener));
    }
    if write_u32(port) {} else {
        close_listener(move(listener));
        return 13u32;
    }
    if println("") {} else {
        close_listener(move(listener));
        return 14u32;
    }
    var connection: own HttpConnection = empty_connection();
    region 'r {
        state = result_code(accept['r, 'r](borrow['r](listener), borrow_mut['r](connection)));
    }
    close_listener(move(listener));
    if eq_u32(state, 0u32) {} else {
        close_connection(move(connection));
        return 15u32;
    }
    return exchange['a](allocator, move(connection));
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator: own Allocator = system_allocator();
    var code: u32 = 0u32;
    region 'r {
        code = run['r](borrow['r](allocator));
    }
    release_allocator(move(allocator));
    return code;
}
"#;
