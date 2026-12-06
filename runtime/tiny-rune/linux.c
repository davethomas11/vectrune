#include "http.h"

#if defined(__aarch64__)
enum {
    SYS_READ = 63, SYS_CLOSE = 57, SYS_EXIT = 93, SYS_SIGACTION = 134,
    SYS_SOCKET = 198, SYS_BIND = 200, SYS_LISTEN = 201, SYS_ACCEPT = 202,
    SYS_SENDTO = 206, SYS_SETSOCKOPT = 208,
};
#elif defined(__x86_64__)
enum {
    SYS_READ = 0, SYS_CLOSE = 3, SYS_EXIT = 60, SYS_SIGACTION = 13,
    SYS_SOCKET = 41, SYS_BIND = 49, SYS_LISTEN = 50, SYS_ACCEPT = 43,
    SYS_SENDTO = 44, SYS_SETSOCKOPT = 54,
};
#endif

enum {
    EINTR = 4, SIGINT = 2, SIGTERM = 15,
    AF_INET = 2, SOCK_STREAM = 1, SOL_SOCKET = 1, SO_REUSEADDR = 2,
    SO_RCVTIMEO = 20, SO_SNDTIMEO = 21, MSG_NOSIGNAL = 0x4000,
};

static long syscall6(long number, long a, long b, long c, long d, long e, long f) {
#if defined(__aarch64__)
    register long call __asm__("x8") = number;
    register long result __asm__("x0") = a;
    register long arg_b __asm__("x1") = b;
    register long arg_c __asm__("x2") = c;
    register long arg_d __asm__("x3") = d;
    register long arg_e __asm__("x4") = e;
    register long arg_f __asm__("x5") = f;
    __asm__ volatile("svc #0" : "+r"(result)
        : "r"(call), "r"(arg_b), "r"(arg_c), "r"(arg_d), "r"(arg_e), "r"(arg_f) : "memory");
#else
    register long arg_d __asm__("r10") = d;
    register long arg_e __asm__("r8") = e;
    register long arg_f __asm__("r9") = f;
    long result;
    __asm__ volatile("syscall" : "=a"(result)
        : "a"(number), "D"(a), "S"(b), "d"(c), "r"(arg_d), "r"(arg_e), "r"(arg_f)
        : "rcx", "r11", "memory");
#endif
    return result;
}

#ifdef TINY_STORE
long tiny_linux_syscall(long number, long a, long b, long c, long d) {
    return syscall6(number, a, b, c, d, 0, 0);
}
#endif

static long syscall3(long number, long a, long b, long c) {
    return syscall6(number, a, b, c, 0, 0, 0);
}

static __attribute__((noreturn)) void exit_process(int status) {
    syscall3(SYS_EXIT, status, 0, 0);
    __builtin_unreachable();
}

static void stop(int signal) {
    (void)signal;
    exit_process(0);
}

#if defined(__x86_64__)
extern void restore_signal(void);
#endif

long transport_read(int stream, char *buffer, size_t length) {
    long result;
    do {
        result = syscall3(SYS_READ, stream, (long)buffer, length);
    } while (result == -EINTR);
    return result;
}

void transport_write(int stream, const char *buffer, size_t length) {
    while (length) {
        long sent = syscall6(SYS_SENDTO, stream, (long)buffer, length, MSG_NOSIGNAL, 0, 0);
        if (sent == -EINTR)
            continue;
        if (sent <= 0)
            return;
        buffer += sent;
        length -= (size_t)sent;
    }
}

static long set_option(int socket, int option, const void *value, size_t size) {
    return syscall6(SYS_SETSOCKOPT, socket, SOL_SOCKET, option, (long)value, size, 0);
}

void linux_main(void) {
    static const struct {
        void (*handler)(int);
        unsigned long flags;
        void (*restorer)(void);
        unsigned long mask;
    } action = {
        .handler = stop,
#if defined(__x86_64__)
        .flags = 0x04000000, // SA_RESTORER
        .restorer = restore_signal,
#endif
    };
    if (syscall6(SYS_SIGACTION, SIGTERM, (long)&action, 0, sizeof(action.mask), 0, 0) < 0 ||
        syscall6(SYS_SIGACTION, SIGINT, (long)&action, 0, sizeof(action.mask), 0, 0) < 0)
        exit_process(1);

    static const struct {
        unsigned short family;
        unsigned char port[2];
        unsigned char address[4];
        unsigned char padding[8];
    } bind_address = {AF_INET, {3000 >> 8, 3000 & 255}, {0}, {0}};
    static const int reuse = 1;
    static const long timeout[] = {2, 0};
    long listener = syscall3(SYS_SOCKET, AF_INET, SOCK_STREAM, 0);
    if (listener < 0 || set_option(listener, SO_REUSEADDR, &reuse, sizeof(reuse)) < 0 ||
        syscall3(SYS_BIND, listener, (long)&bind_address, sizeof(bind_address)) < 0 ||
        syscall3(SYS_LISTEN, listener, 16, 0) < 0)
        exit_process(1);

    for (;;) {
        long stream = syscall3(SYS_ACCEPT, listener, 0, 0);
        if (stream == -EINTR)
            continue;
        if (stream < 0)
            exit_process(1);
        if (set_option(stream, SO_RCVTIMEO, timeout, sizeof(timeout)) == 0 &&
            set_option(stream, SO_SNDTIMEO, timeout, sizeof(timeout)) == 0)
            serve_request((int)stream);
        syscall3(SYS_CLOSE, stream, 0, 0);
    }
}
