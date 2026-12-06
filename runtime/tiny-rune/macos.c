#include "http.h"
#include "host_port.h"

#include <errno.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

long transport_read(int stream, char *buffer, size_t length) {
    long result;
    do {
        result = read(stream, buffer, length);
    } while (result < 0 && errno == EINTR);
    return result;
}

void transport_write(int stream, const char *buffer, size_t length) {
    while (length) {
        long count = write(stream, buffer, length);
        if (count < 0 && errno == EINTR)
            continue;
        if (count <= 0)
            return;
        buffer += count;
        length -= (size_t)count;
    }
}

static void close_stream(int stream) {
    // Darwin can reset a connection with unread data and cut off a rejection
    // response. Send FIN and discard queued input without waiting for the peer.
    shutdown(stream, SHUT_WR);
    char discarded[512];
    for (unsigned chunk = 0; chunk < 16; chunk++) {
        if (recv(stream, discarded, sizeof(discarded), MSG_DONTWAIT) <= 0)
            break;
    }
    close(stream);
}

int main(void) {
    const char *configured = getenv("VECTRUNE_PORT");
    unsigned port = configured ? parse_port(configured) : 3000;
    if (!port) {
        fputs("VECTRUNE_PORT must be an integer from 1 to 65535\n", stderr);
        return 1;
    }
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR)
        return 1;

    const struct sockaddr_in address = {
        .sin_len = sizeof(address),
        .sin_family = AF_INET,
        .sin_port = htons((unsigned short)port),
        .sin_addr = { .s_addr = htonl(INADDR_LOOPBACK) },
    };
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    const int reuse = 1;
    if (listener < 0 || setsockopt(listener, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof(reuse)) < 0 ||
        bind(listener, (const struct sockaddr *)&address, sizeof(address)) < 0 ||
        listen(listener, 16) < 0) {
        perror("Tiny Rune listener");
        return 1;
    }

    const struct timeval timeout = {.tv_sec = 2};
    for (;;) {
        int stream = accept(listener, NULL, NULL);
        if (stream < 0 && errno == EINTR)
            continue;
        if (stream < 0) {
            perror("Tiny Rune accept");
            return 1;
        }
        if (setsockopt(stream, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)) == 0 &&
            setsockopt(stream, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout)) == 0)
            serve_request(stream);
        close_stream(stream);
    }
}
