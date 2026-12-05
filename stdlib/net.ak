pub enum NetResult {
    Complete, InvalidAddress, InvalidState, ResolutionFailed, AllocationFailed, IoError
}

pub enum NetTransfer {
    Transferred(u32), Truncated(u32), EndOfStream, InvalidAddress, InvalidState, AllocationFailed, OutOfBounds, MessageTooLarge, IoError
}

fn net_result(status: u32) -> NetResult {
    if primitive_eq_u32(status, 0) {
        return NetResult::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return NetResult::InvalidAddress;
    }
    if primitive_eq_u32(status, 2) {
        return NetResult::InvalidState;
    }
    if primitive_eq_u32(status, 3) {
        return NetResult::ResolutionFailed;
    }
    if primitive_eq_u32(status, 4) {
        return NetResult::AllocationFailed;
    }
    return NetResult::IoError;
}

fn net_transfer(status: u32, count: u32) -> NetTransfer {
    if primitive_eq_u32(status, 0) {
        return NetTransfer::Transferred(count);
    }
    if primitive_eq_u32(status, 1) {
        return NetTransfer::InvalidAddress;
    }
    if primitive_eq_u32(status, 2) {
        return NetTransfer::InvalidState;
    }
    if primitive_eq_u32(status, 4) {
        return NetTransfer::AllocationFailed;
    }
    if primitive_eq_u32(status, 6) {
        return NetTransfer::OutOfBounds;
    }
    if primitive_eq_u32(status, 7) {
        return NetTransfer::EndOfStream;
    }
    if primitive_eq_u32(status, 8) {
        return NetTransfer::Truncated(count);
    }
    if primitive_eq_u32(status, 9) {
        return NetTransfer::MessageTooLarge;
    }
    return NetTransfer::IoError;
}

extern "c" fn ak_std_net_empty_address() -> own SocketAddress effects(foreign);
extern "c" fn ak_std_net_release_address(address: own SocketAddress) -> unit effects(foreign, release);
extern "c" fn ak_std_net_parse_address['a](address: &'a mut SocketAddress, host: Str, port: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_address_port['a](address: &'a SocketAddress) -> u32 effects(foreign);
extern "c" fn ak_std_net_same_address['a, 'b](left: &'a SocketAddress, right: &'b SocketAddress) -> u32 effects(foreign);
pub fn empty_address() -> own SocketAddress effects(foreign) {
    return unsafe { ak_std_net_empty_address() };
}

pub fn release_address(address: own SocketAddress) -> unit effects(foreign, release) {
    unsafe { ak_std_net_release_address(move(address)) };
    return unit;
}

pub fn parse_address['a](address: &'a mut SocketAddress, host: Str, port: u32) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_parse_address(move(address), host, port) });
}

pub fn address_port['a](address: &'a SocketAddress) -> u32 effects(foreign) {
    return unsafe { ak_std_net_address_port(address) };
}

pub fn same_address['a, 'b](left: &'a SocketAddress, right: &'b SocketAddress) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_net_same_address(left, right) }, 1);
}

extern "c" fn ak_std_net_empty_tcp_stream() -> own TcpStream effects(foreign);
extern "c" fn ak_std_net_empty_tcp_listener() -> own TcpListener effects(foreign);
extern "c" fn ak_std_net_tcp_connect['s, 'a](stream: &'s mut TcpStream, address: &'a SocketAddress) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_connect_host['s](stream: &'s mut TcpStream, host: Str, port: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_listen['s, 'a](listener: &'s mut TcpListener, address: &'a SocketAddress) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_accept['l, 's](listener: &'l TcpListener, stream: &'s mut TcpStream) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_listener_local_address['l, 'a](listener: &'l TcpListener, address: &'a mut SocketAddress) -> u32 effects(allocate, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_read['s, 'b, 'a, 'n](stream: &'s mut TcpStream, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32, count: &'n mut u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_tcp_write['s, 'b, 'n](stream: &'s mut TcpStream, buffer: &'b ByteBuffer, offset: u32, length: u32, count: &'n mut u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_close_tcp_stream(stream: own TcpStream) -> u32 effects(block, foreign, io, nondeterministic, release);
extern "c" fn ak_std_net_close_tcp_listener(listener: own TcpListener) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn empty_tcp_stream() -> own TcpStream effects(foreign) {
    return unsafe { ak_std_net_empty_tcp_stream() };
}

pub fn empty_tcp_listener() -> own TcpListener effects(foreign) {
    return unsafe { ak_std_net_empty_tcp_listener() };
}

pub fn tcp_connect['s, 'a](stream: &'s mut TcpStream, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_tcp_connect(move(stream), address) });
}

pub fn tcp_connect_host['s](stream: &'s mut TcpStream, host: Str, port: u32) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_tcp_connect_host(move(stream), host, port) });
}

pub fn tcp_listen['s, 'a](listener: &'s mut TcpListener, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_tcp_listen(move(listener), address) });
}

pub fn tcp_accept['l, 's](listener: &'l TcpListener, stream: &'s mut TcpStream) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_tcp_accept(listener, move(stream)) });
}

pub fn tcp_listener_local_address['l, 'a](listener: &'l TcpListener, address: &'a mut SocketAddress) -> NetResult effects(allocate, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_tcp_listener_local_address(listener, move(address)) });
}

pub fn tcp_read['s, 'b, 'a](stream: &'s mut TcpStream, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> NetTransfer effects(allocate, block, foreign, io, nondeterministic) {
    var count = 0;
    let status = unsafe { ak_std_net_tcp_read(move(stream), move(buffer), allocator, limit, borrow_mut(count)) };
    return net_transfer(status, count);
}

pub fn tcp_write['s, 'b](stream: &'s mut TcpStream, buffer: &'b ByteBuffer, offset: u32, length: u32) -> NetTransfer effects(block, foreign, io, nondeterministic) {
    var count = 0;
    let status = unsafe { ak_std_net_tcp_write(move(stream), buffer, offset, length, borrow_mut(count)) };
    return net_transfer(status, count);
}

pub fn close_tcp_stream(stream: own TcpStream) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(unsafe { ak_std_net_close_tcp_stream(move(stream)) });
}

pub fn close_tcp_listener(listener: own TcpListener) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(unsafe { ak_std_net_close_tcp_listener(move(listener)) });
}

extern "c" fn ak_std_net_empty_udp_socket() -> own UdpSocket effects(foreign);
extern "c" fn ak_std_net_udp_bind['s, 'a](socket: &'s mut UdpSocket, address: &'a SocketAddress) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_udp_local_address['s, 'a](socket: &'s UdpSocket, address: &'a mut SocketAddress) -> u32 effects(allocate, foreign, io, nondeterministic);
extern "c" fn ak_std_net_udp_send_to['s, 'a, 'b, 'n](socket: &'s mut UdpSocket, address: &'a SocketAddress, buffer: &'b ByteBuffer, offset: u32, length: u32, count: &'n mut u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_udp_recv_from['s, 'p, 'b, 'a, 'n](socket: &'s mut UdpSocket, sender: &'p mut SocketAddress, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32, count: &'n mut u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_net_close_udp_socket(socket: own UdpSocket) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn empty_udp_socket() -> own UdpSocket effects(foreign) {
    return unsafe { ak_std_net_empty_udp_socket() };
}

pub fn udp_bind['s, 'a](socket: &'s mut UdpSocket, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_udp_bind(move(socket), address) });
}

pub fn udp_local_address['s, 'a](socket: &'s UdpSocket, address: &'a mut SocketAddress) -> NetResult effects(allocate, foreign, io, nondeterministic) {
    return net_result(unsafe { ak_std_net_udp_local_address(socket, move(address)) });
}

pub fn udp_send_to['s, 'a, 'b](socket: &'s mut UdpSocket, address: &'a SocketAddress, buffer: &'b ByteBuffer, offset: u32, length: u32) -> NetTransfer effects(block, foreign, io, nondeterministic) {
    var count = 0;
    let status = unsafe { ak_std_net_udp_send_to(move(socket), address, buffer, offset, length, borrow_mut(count)) };
    return net_transfer(status, count);
}

pub fn udp_recv_from['s, 'p, 'b, 'a](socket: &'s mut UdpSocket, sender: &'p mut SocketAddress, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> NetTransfer effects(allocate, block, foreign, io, nondeterministic) {
    var count = 0;
    let status = unsafe { ak_std_net_udp_recv_from(move(socket), move(sender), move(buffer), allocator, limit, borrow_mut(count)) };
    return net_transfer(status, count);
}

pub fn close_udp_socket(socket: own UdpSocket) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(unsafe { ak_std_net_close_udp_socket(move(socket)) });
}
