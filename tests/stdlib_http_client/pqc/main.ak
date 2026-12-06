use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::http::HttpVersion;
use std::http::close_client;
use std::http::empty_client;
use std::http::empty_head;
use std::http::open_client;
use std::http::perform_requests;
use std::http::queue_request;
use std::http::release_head;
use std::http::take_response;
use std::io::release_stdout;
use std::io::write_output_bytes;

fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var client = empty_client();
    var head = empty_head();
    var body = empty_byte_buffer();
    let allocator = system_allocator();
    var id: u32 = 0u32;
    var result = 0u32;
    let opened = open_client(borrow_mut(client), HttpVersion::PROTOCOL, "cert.pem", 5000u32);
    if opened is .Complete {
        let queued = queue_request(borrow_mut(client), "https://127.0.0.1:TEST_PORT/", "GET", "", borrow(body), 32u32, borrow_mut(id));
        if queued is .Complete {
            let ran = perform_requests(borrow_mut(client));
            if ran is .Complete {
                let received = take_response(borrow_mut(client), id, borrow_mut(head), borrow_mut(body), borrow(allocator));
                if received is .Complete {
                    let length = byte_len(borrow(body));
                    let written = write_output_bytes(borrow(output), borrow(body), 0u32, length);
                    if !(written is .Complete) { result = 5u32; }
                } else { result = 4u32; }
            } else { result = 3u32; }
        } else { result = 2u32; }
    } else {
        result = 1u32;
    }
    close_client(move(client));
    release_head(move(head));
    release_byte_buffer(move(body));
    release_allocator(move(allocator));
    release_stdout(move(output));
    return result;
}
