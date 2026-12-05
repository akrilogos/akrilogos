#ifndef AK_STD_NET_H
#define AK_STD_NET_H

#include <stdint.h>
#include <sys/socket.h>

typedef struct ByteBuffer ByteBuffer;
typedef struct Allocator Allocator;

typedef struct {
    size_t length;
    uint8_t bytes[];
} StaticStr;

typedef struct {
    struct sockaddr_storage storage;
    socklen_t length;
} SocketAddress;

enum NetStatus {
    NET_OK, NET_INVALID_ADDRESS, NET_INVALID_STATE, NET_RESOLUTION_FAILED,
    NET_ALLOCATION_FAILED, NET_IO_ERROR, NET_OUT_OF_BOUNDS, NET_EOF,
    NET_TRUNCATED, NET_MESSAGE_TOO_LARGE
};

enum NetStatus ak_net_tcp_open_host(const StaticStr *host, uint32_t port, int server, int *fd);
int ak_net_tcp_accept(int fd);
ssize_t ak_net_tcp_read(int fd, uint8_t *data, size_t count);
ssize_t ak_net_tcp_write(int fd, const uint8_t *data, size_t count);
enum NetStatus ak_net_local_address(int fd, SocketAddress *output);
uint32_t ak_net_address_port(const SocketAddress *address);

#endif
