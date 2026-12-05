#include "net.c"

#include <assert.h>
#include <fcntl.h>

static int fail_next_malloc;

void *__real_malloc(size_t size);

void *__wrap_malloc(size_t size) {
    if (fail_next_malloc) {
        fail_next_malloc = 0;
        return NULL;
    }
    return __real_malloc(size);
}

int main(void) {
    struct sockaddr_in loopback = {
        .sin_family = AF_INET,
        .sin_addr = {.s_addr = htonl(INADDR_LOOPBACK)},
    };
    SocketAddress endpoint = {.length = sizeof(loopback)};
    memcpy(&endpoint.storage, &loopback, sizeof(loopback));
    SocketAddress *address = &endpoint;
    NetSocket *listener = ak_std_net_empty_tcp_listener();
    NetSocket *client = ak_std_net_empty_tcp_stream();
    NetSocket *accepted = ak_std_net_empty_tcp_stream();

    assert(ak_std_net_tcp_listen(&listener, &address) == NET_OK);
    assert(ak_std_net_tcp_listener_local_address(&listener, &address) == NET_OK);
    assert(ak_std_net_tcp_connect(&client, &address) == NET_OK);
    assert(fcntl(listener->fd, F_SETFL, O_NONBLOCK) == 0);

    fail_next_malloc = 1;
    assert(ak_std_net_tcp_accept(&listener, &accepted) == NET_ALLOCATION_FAILED);
    assert(accepted == NULL);
    assert(ak_std_net_tcp_accept(&listener, &accepted) == NET_OK);
    assert(ak_std_net_close_tcp_stream(accepted) == NET_OK);
    assert(ak_std_net_close_tcp_stream(client) == NET_OK);
    assert(ak_std_net_close_tcp_listener(listener) == NET_OK);
}
