#ifndef AK_STD_NET_H
#define AK_STD_NET_H

#include <stddef.h>
#include <stdint.h>
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
typedef SOCKET AkSocket;
typedef int AkSockLen;
#else
#include <sys/socket.h>
typedef int AkSocket;
typedef socklen_t AkSockLen;
#endif

typedef struct ByteBuffer ByteBuffer;
typedef struct Allocator Allocator;

typedef struct {
    size_t length;
    uint8_t bytes[];
} StaticStr;

typedef struct {
    struct sockaddr_storage storage;
    AkSockLen length;
} SocketAddress;

enum NetStatus {
    NET_OK, NET_INVALID_ADDRESS, NET_INVALID_STATE, NET_RESOLUTION_FAILED,
    NET_ALLOCATION_FAILED, NET_IO_ERROR, NET_OUT_OF_BOUNDS, NET_EOF,
    NET_TRUNCATED, NET_MESSAGE_TOO_LARGE
};

enum NetStatus ak_net_tcp_open_host(const StaticStr *host, uint32_t port, int server, AkSocket *fd);
AkSocket ak_net_tcp_accept(AkSocket fd);
intptr_t ak_net_tcp_read(AkSocket fd, uint8_t *data, size_t count);
intptr_t ak_net_tcp_write(AkSocket fd, const uint8_t *data, size_t count);
enum NetStatus ak_net_local_address(AkSocket fd, SocketAddress *output);
uint32_t ak_net_address_port(const SocketAddress *address);

#endif
