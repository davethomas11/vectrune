#include "http.h"

#ifdef __APPLE__
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <sys/file.h>
#include <unistd.h>

enum {
    CWD = AT_FDCWD, MISSING = ENOENT, EXCLUSIVE_LOCK = LOCK_EX,
    DIRECTORY = O_DIRECTORY, NOFOLLOW = O_NOFOLLOW, WRITE_ONLY = O_WRONLY,
    CREATE = O_CREAT, EXCLUSIVE = O_EXCL, NONBLOCK = O_NONBLOCK,
};

#define FILE_CALL(operation) ({ \
    long result; \
    do { result = (operation); } while (result < 0 && errno == EINTR); \
    result < 0 ? -errno : result; \
})
#define file_open(dir, path, flags, mode) FILE_CALL(openat(dir, path, flags, mode))
#define file_lock(file) FILE_CALL(flock(file, EXCLUSIVE_LOCK))
#define file_remove(dir, path) FILE_CALL(unlinkat(dir, path, 0))
#define file_write(file, bytes, length) FILE_CALL(write(file, bytes, length))
#define file_sync(file) FILE_CALL(fsync(file))
#define file_rename(dir, from, to) FILE_CALL(renameat(dir, from, dir, to))
#define close_file(file) close(file)

#else
#if defined(__aarch64__)
enum {
    OPENAT = 56, CLOSE = 57, WRITE = 64, FSYNC = 82, FLOCK = 32, UNLINKAT = 35, RENAMEAT2 = 276,
    DIRECTORY = 0x4000, NOFOLLOW = 0x8000,
};
#elif defined(__x86_64__)
enum {
    OPENAT = 257, CLOSE = 3, WRITE = 1, FSYNC = 74, FLOCK = 73, UNLINKAT = 263, RENAMEAT2 = 316,
    DIRECTORY = 0x10000, NOFOLLOW = 0x20000,
};
#endif

enum {
    CWD = -100, MISSING = 2, INTERRUPTED = 4, EXCLUSIVE_LOCK = 2,
    WRITE_ONLY = 1, CREATE = 0100, EXCLUSIVE = 0200,
    NONBLOCK = 04000,
};

static long call(long number, long a, long b, long c, long d) {
    long result;
    do {
        result = tiny_linux_syscall(number, a, b, c, d);
    } while (result == -INTERRUPTED);
    return result;
}

#define file_open(dir, path, flags, mode) call(OPENAT, dir, (long)path, flags, mode)
#define file_lock(file) call(FLOCK, file, EXCLUSIVE_LOCK, 0, 0)
#define file_remove(dir, path) call(UNLINKAT, dir, (long)path, 0, 0)
#define file_write(file, bytes, length) call(WRITE, file, (long)bytes, length, 0)
#define file_sync(file) call(FSYNC, file, 0, 0, 0)
#define file_rename(dir, from, to) call(RENAMEAT2, dir, (long)from, dir, (long)to)

// close must not be retried on Linux, where the descriptor may be released
// before the kernel reports a late write error.
static long close_file(int file) {
    return tiny_linux_syscall(CLOSE, file, 0, 0, 0);
}

#endif

int tiny_store_lock(const char *directory, const char *path, int *lock) {
    long dir = file_open(CWD, directory, DIRECTORY, 0);
    if (dir < 0)
        return -1;
    long file = file_open(dir, path, WRITE_ONLY | CREATE | NOFOLLOW | NONBLOCK, 0600);
    if (file >= 0) {
        if (file_lock(file) == 0) {
            *lock = (int)file;
            return (int)dir;
        }
        close_file((int)file);
    }
    close_file((int)dir);
    return -1;
}

void tiny_store_close(int directory, int lock) {
    close_file(lock);
    close_file(directory);
}

long tiny_store_read(int directory, const char *path, char *output, size_t capacity) {
    long file = file_open(directory, path, NOFOLLOW | NONBLOCK, 0);
    if (file < 0)
        return file == -MISSING ? -2 : -1;
    size_t length = 0;
    while (length < capacity) {
        long count = transport_read((int)file, output + length, capacity - length);
        if (count < 0) {
            close_file((int)file);
            return -1;
        }
        if (!count)
            break;
        length += (size_t)count;
    }
    close_file((int)file);
    return (long)length;
}

int tiny_store_replace(int directory, const char *path, const char *temporary,
                       const char *bytes, size_t length) {
    long stale = file_remove(directory, temporary);
    if (stale < 0 && stale != -MISSING)
        return -1;
    long file = file_open(directory, temporary, WRITE_ONLY | CREATE | EXCLUSIVE, 0600);
    if (file < 0)
        return -1;
    while (length) {
        long count = file_write(file, bytes, length);
        if (count <= 0)
            break;
        length -= (size_t)count;
        bytes += count;
    }
    long synced = length ? -1 : file_sync(file);
    long closed = close_file((int)file);
    if (synced < 0 || closed < 0 ||
        file_rename(directory, temporary, path) < 0) {
        file_remove(directory, temporary);
        return -1;
    }
    return file_sync(directory) < 0 ? -1 : 0;
}

int tiny_store_delete(int directory, const char *path) {
    long result = file_remove(directory, path);
    if (result == -MISSING)
        return 0;
    if (result < 0 || file_sync(directory) < 0)
        return -1;
    return 1;
}
