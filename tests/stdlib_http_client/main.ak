use std::bytes::append_byte;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::http::HttpVersion;
use std::http::append_header;
use std::http::append_reason;
use std::http::close_client;
use std::http::empty_client;
use std::http::empty_head;
use std::http::open_client;
use std::http::perform_requests;
use std::http::queue_request;
use std::http::release_head;
use std::http::status;
use std::http::take_response;
use std::http::version;
use std::num::eq_u32;

fn first_failure(prior: u32, failure: u32) -> u32 {
    return if eq_u32(prior, 0u32) { failure } else { prior };
}

fn exchange['a](allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var client: own HttpClient = empty_client();
    var head: own HttpHead = empty_head();
    var payload: own ByteBuffer = empty_byte_buffer();
    var empty: own ByteBuffer = empty_byte_buffer();
    var body: own ByteBuffer = empty_byte_buffer();
    var header: own ByteBuffer = empty_byte_buffer();
    var first: u32 = 0u32;
    var second: u32 = 0u32;
    var oversized: u32 = 0u32;
    var large_head: u32 = 0u32;
    var large_body: u32 = 0u32;
    var reuse: u32 = 0u32;
    var unchanged: u32 = 42u32;
    var failure: u32 = 0u32;
    region 'r {
        let opened = open_client['r](borrow_mut['r](client), HttpVersion::PROTOCOL, "cert.pem", 5000u32);
        if !(opened is .Complete) { failure = first_failure(failure, 1u32); }
        let url = "https://127.0.0.1:TEST_PORT/first";
        let host = queue_request['r, 'r, 'r](borrow_mut['r](client), url, "GET", "hOsT: other\r\n", borrow['r](payload), 5u32, borrow_mut['r](unchanged));
        let te = queue_request['r, 'r, 'r](borrow_mut['r](client), url, "GET", "TE: gzip\r\n", borrow['r](payload), 5u32, borrow_mut['r](unchanged));
        let tunnel = queue_request['r, 'r, 'r](borrow_mut['r](client), url, "CONNECT", "", borrow['r](payload), 5u32, borrow_mut['r](unchanged));
        if !(host is .InvalidMessage and te is .InvalidMessage and tunnel is .Unsupported) { failure = first_failure(failure, 26u32); }
        if !eq_u32(unchanged, 42u32) { failure = first_failure(failure, 27u32); }
        let queued = queue_request['r, 'r, 'r](borrow_mut['r](client), url, "GET", "TE: trailers\r\n", borrow['r](payload), 5u32, borrow_mut['r](first));
        if !(queued is .Complete) { failure = first_failure(failure, 2u32); }
        if !eq_u32(first, 1u32) { failure = first_failure(failure, 28u32); }
    }
    region 'r {
        let a = append_byte['r, 'a](borrow_mut['r](payload), allocator, 97u32);
        let zero = append_byte['r, 'a](borrow_mut['r](payload), allocator, 0u32);
        let b = append_byte['r, 'a](borrow_mut['r](payload), allocator, 98u32);
        let invalid = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/second", "HEAD", "", borrow['r](payload), 0u32, borrow_mut['r](unchanged));
        if !(invalid is .InvalidMessage and eq_u32(unchanged, 42u32)) { failure = first_failure(failure, 29u32); }
        let queued = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/second", "POST", "X-Empty:\r\n", borrow['r](payload), 3u32, borrow_mut['r](second));
        if !(queued is .Complete) { failure = first_failure(failure, 3u32); }
    }
    // The queue owns a copy even before the first transfer starts.
    release_byte_buffer(move(payload));
    region 'r {
        let pending = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), first, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(pending is .InvalidState) { failure = first_failure(failure, 4u32); }
        let ran = perform_requests['r](borrow_mut['r](client));
        if !(ran is .Complete) { failure = first_failure(failure, 5u32); }
    }
    region 'r {
        let received = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), second, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(received is .Complete) { failure = first_failure(failure, 6u32); }
        if !eq_u32(status['r](borrow['r](head)), 202u32) { failure = first_failure(failure, 7u32); }
        if !(version['r](borrow['r](head)) is .PROTOCOL) { failure = first_failure(failure, 8u32); }
        let reason = append_reason['r, 'r, 'a](borrow['r](head), borrow_mut['r](header), allocator);
        let absent = append_header['r, 'r, 'a](borrow['r](head), "x-early", 0u32, borrow_mut['r](header), allocator);
        let trailer = append_header['r, 'r, 'a](borrow['r](head), "x-trailer", 0u32, borrow_mut['r](header), allocator);
        let duplicate = append_header['r, 'r, 'a](borrow['r](head), "X-Test", 1u32, borrow_mut['r](header), allocator);
        if !(reason is .NotFound and absent is .NotFound and trailer is .NotFound and duplicate is .Complete) {
            failure = first_failure(failure, 9u32);
        }
        if !eq_u32(byte_at['r](borrow['r](header), 1u32), 119u32) { failure = first_failure(failure, 10u32); }
        if !eq_u32(byte_at['r](borrow['r](body), 1u32), 0u32) { failure = first_failure(failure, 11u32); }
    }
    region 'r {
        let received = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), first, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(received is .Complete) { failure = first_failure(failure, 12u32); }
        if !eq_u32(status['r](borrow['r](head)), 201u32) { failure = first_failure(failure, 13u32); }
        let consumed = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), first, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(consumed is .NotFound) { failure = first_failure(failure, 14u32); }
    }
    region 'r {
        let queued = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/overflow", "GET", "", borrow['r](empty), 0u32, borrow_mut['r](oversized));
        if !(queued is .Complete) { failure = first_failure(failure, 15u32); }
        let big = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/large-head", "GET", "", borrow['r](empty), 0u32, borrow_mut['r](large_head));
        if !(big is .Complete) { failure = first_failure(failure, 16u32); }
        let ran = perform_requests['r](borrow_mut['r](client));
        if !(ran is .Complete) { failure = first_failure(failure, 17u32); }
        let overflow = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), oversized, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(overflow is .BodyTooLarge) { failure = first_failure(failure, 18u32); }
        let big_result = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), large_head, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(big_result is .HeadTooLarge) { failure = first_failure(failure, 19u32); }
        if !eq_u32(status['r](borrow['r](head)), 201u32) { failure = first_failure(failure, 20u32); }
        if !eq_u32(byte_len['r](borrow['r](body)), 8u32) { failure = first_failure(failure, 21u32); }
    }
    region 'r {
        let queued = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/reuse", "HEAD", "", borrow['r](empty), 0u32, borrow_mut['r](reuse));
        if !(queued is .Complete) { failure = first_failure(failure, 22u32); }
        let large = queue_request['r, 'r, 'r](borrow_mut['r](client), "https://127.0.0.1:TEST_PORT/large-body", "GET", "", borrow['r](empty), 24576u32, borrow_mut['r](large_body));
        if !(large is .Complete) { failure = first_failure(failure, 30u32); }
        let ran = perform_requests['r](borrow_mut['r](client));
        if !(ran is .Complete) { failure = first_failure(failure, 23u32); }
        let received = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), reuse, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(received is .Complete) { failure = first_failure(failure, 24u32); }
        if !eq_u32(status['r](borrow['r](head)), 204u32) { failure = first_failure(failure, 25u32); }
        let copied = take_response['r, 'r, 'r, 'a](borrow_mut['r](client), large_body, borrow_mut['r](head), borrow_mut['r](body), allocator);
        if !(copied is .Complete and eq_u32(byte_len(borrow(body)), 24584)) { failure = first_failure(failure, 31u32); }
        if !eq_u32(byte_at(borrow(body), 8), 97) or !eq_u32(byte_at(borrow(body), 12295), 97)
            or !eq_u32(byte_at(borrow(body), 12296), 98) or !eq_u32(byte_at(borrow(body), 24583), 98) {
            failure = first_failure(failure, 32u32);
        }
    }
    close_client(move(client));
    release_head(move(head));
    release_byte_buffer(move(empty));
    release_byte_buffer(move(body));
    release_byte_buffer(move(header));
    return failure;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var allocator: own Allocator = system_allocator();
    var outcome: u32 = 0u32;
    region 'a {
        outcome = exchange['a](borrow['a](allocator));
    }
    release_allocator(move(allocator));
    return outcome;
}
