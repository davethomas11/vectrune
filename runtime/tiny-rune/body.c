#include "http.h"

struct reader {
    tiny_stream stream;
    struct span buffered;
};

static int read_exact(struct reader *reader, char *output, size_t length) {
    while (length && reader->buffered.length) {
        *output++ = *reader->buffered.bytes++;
        reader->buffered.length--;
        length--;
    }
    while (length) {
        long count = transport_read(reader->stream, output, length);
        if (count <= 0)
            return 0;
        output += count;
        length -= (size_t)count;
    }
    return 1;
}

static int ascii_equal(struct span value, struct span lower) {
    if (value.length != lower.length)
        return 0;
    for (size_t index = 0; index < value.length; index++) {
        unsigned char byte = value.bytes[index];
        if (byte >= 'A' && byte <= 'Z')
            byte += 'a' - 'A';
        if (byte != lower.bytes[index])
            return 0;
    }
    return 1;
}

static struct span trim(struct span value) {
    while (value.length && (value.bytes[0] == ' ' || value.bytes[0] == '\t')) {
        value.bytes++;
        value.length--;
    }
    while (value.length && (value.bytes[value.length - 1] == ' ' ||
                             value.bytes[value.length - 1] == '\t'))
        value.length--;
    return value;
}

// Return a limit-plus-one sentinel for a valid size that exceeds the budget.
static int append_digit(int count, int digit, int base) {
    int next = count * base + digit;
    return next > TINY_BODY_LIMIT ? TINY_BODY_LIMIT + 1 : next;
}

static int read_chunked(struct reader *reader, char *output, size_t *length) {
    size_t metadata_left = 4096;
    size_t total = 0;
    int trailers = 0;
    for (;;) {
        int count = 0;
        int digits = 0;
        int extension = 0;
        int nonempty = 0;
        char byte;
        do {
            if (!metadata_left || !read_exact(reader, &byte, 1))
                return 400;
            metadata_left--;
            if (byte == '\r')
                break;
            if ((unsigned char)byte < 32 && byte != '\t')
                return 400;
            nonempty = 1;
            if (trailers || extension)
                continue;
            if (byte == ';' && digits) {
                extension = 1;
                continue;
            }
            int digit = byte >= '0' && byte <= '9' ? byte - '0' : (byte | 32) - 'a' + 10;
            if (!((byte >= '0' && byte <= '9') || ((byte | 32) >= 'a' && (byte | 32) <= 'f')))
                return 400;
            count = append_digit(count, digit, 16);
            digits++;
        } while (1);
        if (!metadata_left || !read_exact(reader, &byte, 1) || byte != '\n')
            return 400;
        metadata_left--;
        if (trailers) {
            if (!nonempty)
                return 0;
            continue;
        }
        if (!digits)
            return 400;
        if (!count) {
            *length = total;
            trailers = 1;
            continue;
        }
        if ((size_t)count > TINY_BODY_LIMIT - total)
            return 413;
        char ending[2];
        if (!read_exact(reader, output + total, count) ||
            !read_exact(reader, ending, 2) || ending[0] != '\r' || ending[1] != '\n')
            return 400;
        total += (size_t)count;
    }
}

int tiny_read_body(
    tiny_stream stream, struct span headers, struct span buffered, char *output, size_t *length
) {
    int count = -1;
    int chunked = 0;
    int send_continue = 0;
    while (headers.length > 2) {
        size_t end = 0;
        while (end + 1 < headers.length && headers.bytes[end] != '\r')
            end++;
        if (end + 1 >= headers.length || headers.bytes[end + 1] != '\n')
            return 400;
        size_t colon = 0;
        while (colon < end && headers.bytes[colon] != ':')
            colon++;
        if (!colon || colon == end)
            return 400;
        struct span name = {headers.bytes, colon};
        struct span value = trim((struct span){headers.bytes + colon + 1, end - colon - 1});
        if (ascii_equal(name, SPAN("content-length"))) {
            if (!value.length || count >= 0)
                return 400;
            count = 0;
            for (size_t index = 0; index < value.length; index++) {
                int digit = value.bytes[index] - '0';
                if (digit < 0 || digit > 9)
                    return 400;
                count = append_digit(count, digit, 10);
            }
        } else if (ascii_equal(name, SPAN("transfer-encoding"))) {
            if (chunked || !ascii_equal(value, SPAN("chunked")))
                return 400;
            chunked = 1;
        } else if (ascii_equal(name, SPAN("expect")) && ascii_equal(value, SPAN("100-continue"))) {
            send_continue = 1;
        }
        headers.bytes += end + 2;
        headers.length -= end + 2;
    }
    if (chunked && count >= 0)
        return 400;
    if (count > TINY_BODY_LIMIT)
        return 413;
    if (send_continue && (chunked || count > 0)) {
        struct span interim = SPAN("HTTP/1.1 100 Continue\r\n\r\n");
        transport_write(stream, interim.bytes, interim.length);
    }

    struct reader reader = {stream, buffered};
    if (chunked)
        return read_chunked(&reader, output, length);
    *length = count < 0 ? 0 : (size_t)count;
    return read_exact(&reader, output, *length) ? 0 : 400;
}
