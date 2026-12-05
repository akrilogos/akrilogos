#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include "net.h"

#include <errno.h>
#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

uint32_t ak_std_byte_len(ByteBuffer *const *slot);
const uint8_t *ak_std_byte_data(ByteBuffer *const *slot);
uint8_t *ak_std_reserve_byte_tail(ByteBuffer **slot, const Allocator *const *allocator,
                                  uint32_t count);
void ak_std_commit_byte_tail(ByteBuffer **slot, uint32_t count);

typedef struct {
    int fd;
} NetSocket;

enum SocketOperation { TCP_CONNECT, TCP_LISTEN, UDP_BIND };

static int host_string(const StaticStr *host, char output[256]) {
    if (host->length == 0 || host->length >= 256 || memchr(host->bytes, 0, host->length)) {
        return 0;
    }
    memcpy(output, host->bytes, host->length);
    output[host->length] = 0;
    return 1;
}

static const struct sockaddr *sockaddr_of(const SocketAddress *address) {
    return (const struct sockaddr *)&address->storage;
}

static int open_socket(const struct sockaddr *address, socklen_t length,
                       enum SocketOperation operation) {
    int type = operation == UDP_BIND ? SOCK_DGRAM : SOCK_STREAM;
    int fd = socket(address->sa_family, type | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        return -1;
    }

    int opened;
    if (operation == TCP_CONNECT) {
        // A blocking connect interrupted by a signal may continue in the kernel.
        // Closing this descriptor also cancels that attempt.
        opened = connect(fd, address, length) == 0;
    } else {
        if (operation == TCP_LISTEN) {
            int reuse = 1;
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof(reuse));
        }
        opened = bind(fd, address, length) == 0 &&
                 (operation == UDP_BIND || listen(fd, SOMAXCONN) == 0);
    }
    if (!opened) {
        close(fd);
        return -1;
    }
    return fd;
}

static enum NetStatus resolve(const StaticStr *host, uint32_t port, int flags,
                              struct addrinfo **addresses) {
    char hostname[256];
    if (port > UINT16_MAX || !host_string(host, hostname)) {
        return NET_INVALID_ADDRESS;
    }
    char service[6];
    snprintf(service, sizeof(service), "%u", port);
    struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM,
                             .ai_protocol = IPPROTO_TCP, .ai_flags = AI_NUMERICSERV | flags};
    int status = getaddrinfo(hostname, service, &hints, addresses);
    if (status == 0) {
        return NET_OK;
    }
    if (status == EAI_MEMORY) {
        return NET_ALLOCATION_FAILED;
    }
    return flags == AI_NUMERICHOST ? NET_INVALID_ADDRESS : NET_RESOLUTION_FAILED;
}

enum NetStatus ak_net_tcp_open_host(const StaticStr *host, uint32_t port, int server,
                                    int *output) {
    if (!server && port == 0) {
        return NET_INVALID_ADDRESS;
    }
    struct addrinfo *addresses;
    enum NetStatus status = resolve(host, port, 0, &addresses);
    if (status != NET_OK) {
        return status;
    }

    status = NET_IO_ERROR;
    for (const struct addrinfo *address = addresses; address != NULL; address = address->ai_next) {
        int fd = open_socket(address->ai_addr, address->ai_addrlen, server ? TCP_LISTEN : TCP_CONNECT);
        if (fd >= 0) {
            *output = fd;
            status = NET_OK;
            break;
        }
    }
    freeaddrinfo(addresses);
    return status;
}

int ak_net_tcp_accept(int fd) {
    int accepted;
    do {
        accepted = accept4(fd, NULL, NULL, SOCK_CLOEXEC);
    } while (accepted < 0 && errno == EINTR);
    return accepted;
}

ssize_t ak_net_tcp_read(int fd, uint8_t *data, size_t count) {
    ssize_t received;
    do {
        received = recv(fd, data, count, 0);
    } while (received < 0 && errno == EINTR);
    return received;
}

ssize_t ak_net_tcp_write(int fd, const uint8_t *data, size_t count) {
    ssize_t written;
    do {
        written = send(fd, data, count, MSG_NOSIGNAL);
    } while (written < 0 && errno == EINTR);
    return written;
}

enum NetStatus ak_net_local_address(int fd, SocketAddress *output) {
    SocketAddress address = {.length = sizeof(address.storage)};
    if (getsockname(fd, (struct sockaddr *)&address.storage, &address.length) != 0) {
        return NET_IO_ERROR;
    }
    *output = address;
    return NET_OK;
}

uint32_t ak_net_address_port(const SocketAddress *address) {
    if (address == NULL) {
        return 0;
    }
    const struct sockaddr *native = sockaddr_of(address);
    if (native->sa_family == AF_INET) {
        return ntohs(((const struct sockaddr_in *)native)->sin_port);
    }
    return ntohs(((const struct sockaddr_in6 *)native)->sin6_port);
}

static enum NetStatus save_address(SocketAddress **slot, const SocketAddress *address) {
    if (*slot == NULL) {
        *slot = malloc(sizeof(**slot));
        if (*slot == NULL) {
            return NET_ALLOCATION_FAILED;
        }
    }
    **slot = *address;
    return NET_OK;
}

SocketAddress *ak_std_net_empty_address(void) {
    return NULL;
}

void ak_std_net_release_address(SocketAddress *address) {
    free(address);
}

uint32_t ak_std_net_parse_address(SocketAddress **output, const StaticStr *host, uint32_t port) {
    struct addrinfo *addresses;
    enum NetStatus status = resolve(host, port, AI_NUMERICHOST, &addresses);
    if (status != NET_OK) {
        return status;
    }
    SocketAddress address = {.length = addresses->ai_addrlen};
    memcpy(&address.storage, addresses->ai_addr, address.length);
    freeaddrinfo(addresses);
    return save_address(output, &address);
}

uint32_t ak_std_net_address_port(SocketAddress *const *address) {
    return ak_net_address_port(*address);
}

uint32_t ak_std_net_same_address(SocketAddress *const *left, SocketAddress *const *right) {
    if (*left == NULL || *right == NULL) {
        return *left == *right;
    }
    const struct sockaddr *a = sockaddr_of(*left);
    const struct sockaddr *b = sockaddr_of(*right);
    if (a->sa_family != b->sa_family) {
        return 0;
    }
    if (a->sa_family == AF_INET) {
        const struct sockaddr_in *v4a = (const struct sockaddr_in *)a;
        const struct sockaddr_in *v4b = (const struct sockaddr_in *)b;
        return v4a->sin_port == v4b->sin_port && v4a->sin_addr.s_addr == v4b->sin_addr.s_addr;
    }
    const struct sockaddr_in6 *v6a = (const struct sockaddr_in6 *)a;
    const struct sockaddr_in6 *v6b = (const struct sockaddr_in6 *)b;
    return v6a->sin6_port == v6b->sin6_port && v6a->sin6_scope_id == v6b->sin6_scope_id &&
           memcmp(&v6a->sin6_addr, &v6b->sin6_addr, sizeof(v6a->sin6_addr)) == 0;
}

NetSocket *ak_std_net_empty_tcp_stream(void) {
    return NULL;
}

NetSocket *ak_std_net_empty_tcp_listener(void) {
    return NULL;
}

NetSocket *ak_std_net_empty_udp_socket(void) {
    return NULL;
}

static uint32_t close_socket(NetSocket *socket) {
    if (socket == NULL) {
        return NET_OK;
    }
    int result = close(socket->fd);
    free(socket);
    return result == 0 ? NET_OK : NET_IO_ERROR;
}

uint32_t ak_std_net_close_tcp_stream(NetSocket *stream) {
    return close_socket(stream);
}

uint32_t ak_std_net_close_tcp_listener(NetSocket *listener) {
    return close_socket(listener);
}

uint32_t ak_std_net_close_udp_socket(NetSocket *socket) {
    return close_socket(socket);
}

static enum NetStatus save_socket(NetSocket **slot, int fd) {
    if (fd < 0) {
        return NET_IO_ERROR;
    }
    NetSocket *socket = malloc(sizeof(*socket));
    if (socket == NULL) {
        close(fd);
        return NET_ALLOCATION_FAILED;
    }
    socket->fd = fd;
    *slot = socket;
    return NET_OK;
}

static enum NetStatus open_address(NetSocket **slot, SocketAddress *const *address,
                                   enum SocketOperation operation) {
    if (*slot != NULL) {
        return NET_INVALID_STATE;
    }
    if (*address == NULL || (operation == TCP_CONNECT && ak_net_address_port(*address) == 0)) {
        return NET_INVALID_ADDRESS;
    }
    return save_socket(slot, open_socket(sockaddr_of(*address), (*address)->length, operation));
}

uint32_t ak_std_net_tcp_connect(NetSocket **stream, SocketAddress *const *address) {
    return open_address(stream, address, TCP_CONNECT);
}

uint32_t ak_std_net_tcp_connect_host(NetSocket **stream, const StaticStr *host, uint32_t port) {
    if (*stream != NULL) {
        return NET_INVALID_STATE;
    }
    int fd;
    enum NetStatus status = ak_net_tcp_open_host(host, port, 0, &fd);
    return status == NET_OK ? save_socket(stream, fd) : status;
}

uint32_t ak_std_net_tcp_listen(NetSocket **listener, SocketAddress *const *address) {
    return open_address(listener, address, TCP_LISTEN);
}

uint32_t ak_std_net_tcp_accept(NetSocket *const *listener, NetSocket **stream) {
    if (*listener == NULL || *stream != NULL) {
        return NET_INVALID_STATE;
    }
    // Reserve the handle before removing a connection from the listen queue.
    NetSocket *accepted = malloc(sizeof(*accepted));
    if (accepted == NULL) {
        return NET_ALLOCATION_FAILED;
    }
    int fd = ak_net_tcp_accept((*listener)->fd);
    if (fd < 0) {
        free(accepted);
        return NET_IO_ERROR;
    }
    accepted->fd = fd;
    *stream = accepted;
    return NET_OK;
}

uint32_t ak_std_net_udp_bind(NetSocket **socket, SocketAddress *const *address) {
    return open_address(socket, address, UDP_BIND);
}

static uint32_t local_address(NetSocket *const *socket, SocketAddress **output) {
    if (*socket == NULL) {
        return NET_INVALID_STATE;
    }
    SocketAddress address;
    enum NetStatus status = ak_net_local_address((*socket)->fd, &address);
    return status == NET_OK ? save_address(output, &address) : status;
}

uint32_t ak_std_net_tcp_listener_local_address(NetSocket *const *listener, SocketAddress **output) {
    return local_address(listener, output);
}

uint32_t ak_std_net_udp_local_address(NetSocket *const *socket, SocketAddress **output) {
    return local_address(socket, output);
}

uint32_t ak_std_net_tcp_read(NetSocket *const *stream, ByteBuffer **buffer,
                             const Allocator *const *allocator, uint32_t limit, uint32_t *count) {
    if (*stream == NULL) {
        return NET_INVALID_STATE;
    }
    if (limit == 0) {
        return NET_OK;
    }
    if (limit > UINT32_MAX - ak_std_byte_len(buffer)) {
        return NET_OUT_OF_BOUNDS;
    }
    // A short read can satisfy this call even when the caller supplies a large limit.
    const uint32_t max_chunk = 64 * 1024;
    uint32_t chunk = limit < max_chunk ? limit : max_chunk;
    uint8_t *tail = ak_std_reserve_byte_tail(buffer, allocator, chunk);
    if (tail == NULL) {
        return NET_ALLOCATION_FAILED;
    }
    ssize_t received = ak_net_tcp_read((*stream)->fd, tail, chunk);
    if (received <= 0) {
        return received == 0 ? NET_EOF : NET_IO_ERROR;
    }
    ak_std_commit_byte_tail(buffer, (uint32_t)received);
    *count = (uint32_t)received;
    return NET_OK;
}

static int valid_range(ByteBuffer *const *buffer, uint32_t offset, uint32_t count) {
    uint32_t length = ak_std_byte_len(buffer);
    return offset <= length && count <= length - offset;
}

uint32_t ak_std_net_tcp_write(NetSocket *const *stream, ByteBuffer *const *buffer,
                              uint32_t offset, uint32_t length, uint32_t *count) {
    if (*stream == NULL) {
        return NET_INVALID_STATE;
    }
    if (!valid_range(buffer, offset, length)) {
        return NET_OUT_OF_BOUNDS;
    }
    if (length == 0) {
        return NET_OK;
    }
    ssize_t written = ak_net_tcp_write((*stream)->fd, ak_std_byte_data(buffer) + offset, length);
    if (written <= 0) {
        return NET_IO_ERROR;
    }
    *count = (uint32_t)written;
    return NET_OK;
}

uint32_t ak_std_net_udp_send_to(NetSocket *const *socket, SocketAddress *const *address,
                                ByteBuffer *const *buffer, uint32_t offset, uint32_t length,
                                uint32_t *count) {
    if (*socket == NULL) {
        return NET_INVALID_STATE;
    }
    if (*address == NULL || ak_net_address_port(*address) == 0) {
        return NET_INVALID_ADDRESS;
    }
    if (!valid_range(buffer, offset, length)) {
        return NET_OUT_OF_BOUNDS;
    }
    const uint8_t *data = length == 0 ? NULL : ak_std_byte_data(buffer) + offset;
    ssize_t sent;
    do {
        sent = sendto((*socket)->fd, data, length, MSG_NOSIGNAL,
                      sockaddr_of(*address), (*address)->length);
    } while (sent < 0 && errno == EINTR);
    if (sent < 0) {
        return errno == EMSGSIZE ? NET_MESSAGE_TOO_LARGE : NET_IO_ERROR;
    }
    *count = (uint32_t)sent;
    return NET_OK;
}

uint32_t ak_std_net_udp_recv_from(NetSocket *const *socket, SocketAddress **sender,
                                  ByteBuffer **buffer, const Allocator *const *allocator,
                                  uint32_t limit, uint32_t *count) {
    if (*socket == NULL) {
        return NET_INVALID_STATE;
    }
    // Ordinary UDP datagrams contain at most a 16-bit length of data.
    if (limit > UINT16_MAX) {
        limit = UINT16_MAX;
    }
    if (limit > UINT32_MAX - ak_std_byte_len(buffer)) {
        return NET_OUT_OF_BOUNDS;
    }
    uint8_t *tail = NULL;
    if (limit != 0) {
        tail = ak_std_reserve_byte_tail(buffer, allocator, limit);
        if (tail == NULL) {
            return NET_ALLOCATION_FAILED;
        }
    }
    SocketAddress *address = *sender;
    if (address == NULL) {
        address = malloc(sizeof(*address));
        if (address == NULL) {
            return NET_ALLOCATION_FAILED;
        }
    }
    SocketAddress peer = {0};
    struct iovec payload = {.iov_base = tail, .iov_len = limit};
    struct msghdr message = {.msg_name = &peer.storage, .msg_iov = &payload, .msg_iovlen = 1};
    ssize_t received;
    do {
        message.msg_namelen = sizeof(peer.storage);
        received = recvmsg((*socket)->fd, &message, 0);
    } while (received < 0 && errno == EINTR);
    if (received < 0) {
        if (*sender == NULL) {
            free(address);
        }
        return NET_IO_ERROR;
    }
    peer.length = message.msg_namelen;
    *address = peer;
    *sender = address;
    ak_std_commit_byte_tail(buffer, (uint32_t)received);
    *count = (uint32_t)received;
    return message.msg_flags & MSG_TRUNC ? NET_TRUNCATED : NET_OK;
}
