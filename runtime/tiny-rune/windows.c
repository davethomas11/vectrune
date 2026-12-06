#include "http.h"
#include "host_port.h"

#include <winsock2.h>
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

long transport_read(tiny_stream stream, char *buffer, size_t length) {
    int count;
    do {
        count = recv(stream, buffer, (int)length, 0);
    } while (count == SOCKET_ERROR && WSAGetLastError() == WSAEINTR);
    return count;
}

void transport_write(tiny_stream stream, const char *buffer, size_t length) {
    while (length) {
        int count = send(stream, buffer, (int)length, 0);
        if (count == SOCKET_ERROR && WSAGetLastError() == WSAEINTR)
            continue;
        if (count <= 0)
            return;
        buffer += count;
        length -= (size_t)count;
    }
}

static void close_stream(SOCKET stream) {
    // Send FIN before discarding queued input after an HTTP rejection.
    shutdown(stream, SD_SEND);
    unsigned long nonblocking = 1;
    if (ioctlsocket(stream, FIONBIO, &nonblocking) == 0) {
        char discarded[512];
        for (unsigned chunk = 0; chunk < 16; chunk++) {
            if (recv(stream, discarded, sizeof(discarded), 0) <= 0)
                break;
        }
    }
    closesocket(stream);
}

static unsigned configured_port(void) {
    char value[32];
    DWORD length = GetEnvironmentVariableA("VECTRUNE_PORT", value, sizeof(value));
    if (!length && GetLastError() == ERROR_ENVVAR_NOT_FOUND)
        return 3000;
    return length && length < sizeof(value) ? parse_port(value) : 0;
}

static void report_error(struct span message) {
    DWORD count;
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), message.bytes, (DWORD)message.length, &count, NULL);
}

static void run_server(unsigned port) {
    WSADATA winsock;
    if (WSAStartup(MAKEWORD(2, 2), &winsock)) {
        report_error(SPAN("Tiny Rune Winsock startup failed\n"));
        return;
    }

    const struct sockaddr_in address = {
        .sin_family = AF_INET,
        .sin_port = htons((unsigned short)port),
        .sin_addr = { .s_addr = htonl(INADDR_LOOPBACK) },
    };
    SOCKET listener = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    const int exclusive = 1;
    if (listener == INVALID_SOCKET ||
        setsockopt(listener, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, (const char *)&exclusive, sizeof(exclusive)) ||
        bind(listener, (const struct sockaddr *)&address, sizeof(address)) || listen(listener, 16)) {
        report_error(SPAN("Tiny Rune could not listen on 127.0.0.1\n"));
    } else {
        const DWORD timeout = 2000;
        for (;;) {
            SOCKET stream = accept(listener, NULL, NULL);
            if (stream == INVALID_SOCKET) {
                int error = WSAGetLastError();
                if (error == WSAEINTR || error == WSAECONNRESET)
                    continue;
                report_error(SPAN("Tiny Rune accept failed\n"));
                break;
            }
            if (!setsockopt(stream, SOL_SOCKET, SO_RCVTIMEO, (const char *)&timeout, sizeof(timeout)) &&
                !setsockopt(stream, SOL_SOCKET, SO_SNDTIMEO, (const char *)&timeout, sizeof(timeout)))
                serve_request(stream);
            close_stream(stream);
        }
    }
    if (listener != INVALID_SOCKET)
        closesocket(listener);
    WSACleanup();
}

void tiny_start(void) {
    unsigned port = configured_port();
    if (port)
        run_server(port);
    else
        report_error(SPAN("VECTRUNE_PORT must be an integer from 1 to 65535\n"));
    ExitProcess(1);
}
