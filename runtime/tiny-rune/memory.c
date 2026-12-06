#include "http.h"

// The x86-64 Linux Rust target emits these calls even for no_std code.
// Provide the required memory routines so the image links without libc.
static void copy_forward(unsigned char *out, const unsigned char *in, size_t length) {
    for (size_t index = 0; index < length; index++)
        out[index] = in[index];
}

void *memcpy(void *destination, const void *source, size_t length) {
    copy_forward(destination, source, length);
    return destination;
}

void *memmove(void *destination, const void *source, size_t length) {
    if ((size_t)destination <= (size_t)source) {
        copy_forward(destination, source, length);
        return destination;
    }
    unsigned char *out = destination;
    const unsigned char *in = source;
    while (length) {
        length--;
        out[length] = in[length];
    }
    return destination;
}

void *memset(void *destination, int byte, size_t length) {
    unsigned char *out = destination;
    for (size_t index = 0; index < length; index++)
        out[index] = (unsigned char)byte;
    return destination;
}

int memcmp(const void *left, const void *right, size_t length) {
    const unsigned char *a = left;
    const unsigned char *b = right;
    for (size_t index = 0; index < length; index++) {
        if (a[index] != b[index])
            return a[index] - b[index];
    }
    return 0;
}

int bcmp(const void *left, const void *right, size_t length) {
    return memcmp(left, right, length);
}
