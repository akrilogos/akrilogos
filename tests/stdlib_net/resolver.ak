use std::net::NetResult;
use std::net::close_tcp_stream;
use std::net::empty_tcp_stream;
use std::net::tcp_connect_host;

fn connect(host: Str) -> NetResult effects(allocate, block, foreign, io, nondeterministic, release) {
    var stream = empty_tcp_stream();
    let result = tcp_connect_host(borrow_mut(stream), host, TEST_PORT);
    let close = close_tcp_stream(move(stream));
    return result;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    if !(connect("static.test") is .Complete) { return 1; }
    if !(connect("alias") is .Complete) { return 2; }
    if !(connect("missing.test.") is .ResolutionFailed) { return 3; }
    if !(connect("invalid\0host") is .InvalidAddress) { return 4; }
    if !(connect("stream.test.") is .Complete) { return 5; }
    if !(connect("IPV6_HOST") is .Complete) { return 6; }
    return 0;
}
