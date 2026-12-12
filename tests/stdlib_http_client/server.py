"""Local TLS/QUIC fixture for the multiplexed HTTP client integration test."""

import asyncio
import ssl

from aioquic.asyncio import QuicConnectionProtocol, serve
from aioquic.h3.connection import H3_ALPN, H3Connection
from aioquic.h3.events import DataReceived as H3Data, HeadersReceived as H3Headers
from aioquic.quic.configuration import QuicConfiguration
from h2.config import H2Configuration
from h2.connection import H2Connection
from h2.events import DataReceived, RequestReceived, StreamEnded


class Requests:
    def __init__(self, send_headers, send_data):
        self.send_headers = send_headers
        self.send_data = send_data
        self.pending = {}
        self.requests = {}
        self.multiplexed = False

    def start(self, stream, fields):
        self.requests[stream] = (dict(fields), bytearray())

    def data(self, stream, data):
        self.requests[stream][1].extend(data)

    def end(self, stream):
        headers, data = self.requests.pop(stream)
        path = headers[b":path"]
        if path in (b"/first", b"/second"):
            self.pending[path] = (stream, headers, data)
            # Neither request receives a response until both have arrived on this connection.
            if len(self.pending) == 2:
                first, _, _ = self.pending.pop(b"/first")
                second, fields, payload = self.pending.pop(b"/second")
                self.multiplexed = True
                valid = (
                    fields[b":method"] == b"POST"
                    and fields.get(b"x-empty") == b""
                    and payload == b"a\0b"
                )
                self.reply(second, b"202" if valid else b"400", payload)
                self.reply(first, b"201", b"first")
        elif path == b"/overflow":
            self.reply(stream, b"200", b"too large")
        elif path == b"/large-head":
            self.send_headers(stream, [(b":status", b"200"), (b"x-big", b"x" * 16400)], True)
        elif path == b"/large-body":
            self.send_headers(stream, [(b":status", b"200")])
            self.send_data(stream, b"a" * 12288, False)
            self.send_data(stream, b"b" * 12288, True)
        else:
            status = b"204" if self.multiplexed and headers[b":method"] == b"HEAD" else b"400"
            self.send_headers(stream, [(b":status", status)], True)

    def reply(self, stream, status, body):
        self.send_headers(stream, [(b":status", b"103"), (b"x-early", b"ignore")])
        self.send_headers(stream, [(b":status", status), (b"x-test", b"one"), (b"x-test", b"two")])
        self.send_data(stream, bytes(body), False)
        self.send_headers(stream, [(b"x-trailer", b"ignore")], True)


async def handle_h2(reader, writer):
    connection = H2Connection(H2Configuration(client_side=False))
    connection.initiate_connection()
    writer.write(connection.data_to_send())
    await writer.drain()
    requests = Requests(connection.send_headers, connection.send_data)
    try:
        while data := await reader.read(65536):
            for event in connection.receive_data(data):
                if isinstance(event, RequestReceived):
                    requests.start(event.stream_id, event.headers)
                elif isinstance(event, DataReceived):
                    requests.data(event.stream_id, event.data)
                    connection.acknowledge_received_data(event.flow_controlled_length, event.stream_id)
                elif isinstance(event, StreamEnded):
                    requests.end(event.stream_id)
            writer.write(connection.data_to_send())
            await writer.drain()
    finally:
        writer.close()


class H3Protocol(QuicConnectionProtocol):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.http = H3Connection(self._quic)
        self.requests = Requests(self.http.send_headers, self.http.send_data)

    def quic_event_received(self, event):
        for frame in self.http.handle_event(event):
            if isinstance(frame, H3Headers):
                self.requests.start(frame.stream_id, frame.headers)
            elif isinstance(frame, H3Data):
                self.requests.data(frame.stream_id, frame.data)
            else:
                continue
            if frame.stream_ended:
                self.requests.end(frame.stream_id)


async def main():
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain("cert.pem", "key.pem")
    tls.set_alpn_protocols(["h2"])
    h2 = await asyncio.start_server(handle_h2, "127.0.0.1", 0, ssl=tls)
    quic = QuicConfiguration(is_client=False, alpn_protocols=H3_ALPN)
    quic.load_cert_chain("cert.pem", "key.pem")
    h3 = await serve("127.0.0.1", 0, configuration=quic, create_protocol=H3Protocol)
    h3_port = h3._transport.get_extra_info("sockname")[1]
    print(h2.sockets[0].getsockname()[1], h3_port, flush=True)
    async with h2:
        try:
            await h2.serve_forever()
        finally:
            h3.close()


asyncio.run(main())
