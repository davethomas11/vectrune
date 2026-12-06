#include "http.h"

struct request {
    tiny_stream stream;
    int get;
    int head;
    struct span path;
#ifdef TINY_EXTRA_METHODS
    struct span method;
#endif
#ifdef TINY_JSON
    struct span headers;
    struct span buffered;
#endif
#ifdef TINY_PATH_PARAMETERS
    struct span parameter;
#endif
};

static int equals(struct span a, struct span b) {
    if (a.length != b.length)
        return 0;
    for (size_t index = 0; index < a.length; index++)
        if (a.bytes[index] != b.bytes[index])
            return 0;
    return 1;
}

static void write_span(struct request *req, struct span text) {
    transport_write(req->stream, text.bytes, text.length);
}

static void reply_header(struct request *req, struct span header, size_t length) {
    char digits[20];
    size_t start = sizeof(digits);
    do {
        digits[--start] = '0' + length % 10;
        length /= 10;
    } while (length);
    write_span(req, header);
    write_span(req, (struct span){digits + start, sizeof(digits) - start});
    write_span(req, SPAN("\r\n\r\n"));
}

static __attribute__((unused)) void reply_static(
    struct request *req, struct span header, struct span body
) {
    reply_header(req, header, body.length);
    if (!req->head)
        write_span(req, body);
}

static void reply_error(struct request *req, unsigned code) {
    switch (code) {
    case 400:
        write_span(req, SPAN("HTTP/1.1 400 Bad Request\r\n"));
        break;
    case 404:
        write_span(req, SPAN("HTTP/1.1 404 Not Found\r\n"));
        break;
    case 405:
        write_span(req, SPAN("HTTP/1.1 405 Method Not Allowed\r\nAllow: GET, HEAD\r\n"));
        break;
#ifdef TINY_JSON
    case 413:
        write_span(req, SPAN("HTTP/1.1 413 Payload Too Large\r\n"));
        break;
#endif
    default:
        write_span(req, SPAN("HTTP/1.1 431 Request Header Fields Too Large\r\n"));
        break;
    }
    write_span(req, SPAN("Connection: close\r\nContent-Length: 0\r\n\r\n"));
}

#ifdef TINY_EXTRA_METHODS
static void reply_method(struct request *req, struct span allow) {
    write_span(req, SPAN("HTTP/1.1 405 Method Not Allowed\r\nAllow: "));
    write_span(req, allow);
    write_span(req, SPAN("\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"));
}

#endif

#ifdef TINY_JSON
#define TEXT_RESPONSE(status) "HTTP/1.1 " status "\r\nContent-Type: text/plain; charset=utf-8\r\n" \
                              "Connection: close\r\nContent-Length: "

void tiny_json_response(void *context, unsigned status, const char *bytes, size_t length) {
    struct span header = SPAN(TEXT_RESPONSE("200 OK"));
    if (status == 400)
        header = SPAN(TEXT_RESPONSE("400 Bad Request"));
#if defined(TINY_JSON_ECHO) || defined(TINY_STORE)
    else if (status == 500)
        header = SPAN(TEXT_RESPONSE("500 Internal Server Error"));
#endif
#ifdef TINY_STORE
    else if (status == 404)
        header = SPAN(TEXT_RESPONSE("404 Not Found"));
    else if (status == 409)
        header = SPAN(TEXT_RESPONSE("409 Conflict"));
    else if (status == 413)
        header = SPAN(TEXT_RESPONSE("413 Payload Too Large"));
#endif
    reply_static(context, header, (struct span){bytes, length});
}

#if defined(TINY_JSON_VERIFY) || defined(TINY_STORE)
void tiny_json_shaped_response(
    void *context, const char *header, size_t header_length, const char *bytes, size_t length
) {
#ifdef TINY_STORE
    if (!bytes)
        return write_span(context, (struct span){header, header_length});
#endif
    reply_static(context, (struct span){header, header_length}, (struct span){bytes, length});
}
#endif

static __attribute__((unused)) void reply_json(struct request *req, void (*respond)(void *, const char *, size_t)) {
    char body[TINY_BODY_LIMIT];
    size_t length;
    int error = tiny_read_body(req->stream, req->headers, req->buffered, body, &length);
    if (error)
        return reply_error(req, (unsigned)error);
    respond(req, body, length);
}
#endif

static __attribute__((unused)) int match_path(struct request *req, struct span route) {
    return equals(req->path, route);
}

#ifdef TINY_PATH_PARAMETERS
static int match_parameter(struct request *req, struct span prefix) {
    if (req->path.length <= prefix.length ||
        !equals((struct span){req->path.bytes, prefix.length}, prefix))
        return 0;
    struct span param = {req->path.bytes + prefix.length, req->path.length - prefix.length};
    for (size_t index = 0; index < param.length; index++)
        if (param.bytes[index] == '/')
            return 0;
    req->parameter = param;
    return 1;
}
#endif

#ifdef TINY_INTERPOLATION
static int hex_digit(unsigned char byte) {
    if (byte >= '0' && byte <= '9')
        return byte - '0';
    byte |= 32;
    if (byte >= 'a' && byte <= 'f')
        return byte - 'a' + 10;
    return -1;
}

static void reply_parameter(
    struct request *req, struct span header, struct span before, struct span after
) {
    // The request buffer is writable and no route matching is needed after this.
    char *bytes = (char *)req->parameter.bytes;
    size_t written = 0;
    for (size_t index = 0; index < req->parameter.length; index++) {
        unsigned char byte = bytes[index];
        if (byte == '%') {
            if (index + 2 >= req->parameter.length)
                return reply_error(req, 400);
            int high = hex_digit(bytes[index + 1]);
            int low = hex_digit(bytes[index + 2]);
            if (high < 0 || low < 0)
                return reply_error(req, 400);
            byte = (unsigned char)(high * 16 + low);
            index += 2;
        }
        if (byte < 32 || byte >= 127)
            return reply_error(req, 400);
        bytes[written++] = (char)byte;
    }
    reply_header(req, header, before.length + written + after.length);
    if (!req->head) {
        write_span(req, before);
        write_span(req, (struct span){bytes, written});
        write_span(req, after);
    }
}
#endif

#include "routes.inc"

static void handle_headers(struct request *req, const char *bytes, size_t length, size_t available) {
    size_t line = 0;
    while (line < length && bytes[line] != '\r')
        line++;
    size_t method = 0;
    while (method < line && bytes[method] != ' ') {
        if (bytes[method] <= 32 || (unsigned char)bytes[method] >= 127)
            return reply_error(req, 400);
        method++;
    }
    size_t target = method + 1;
    size_t end = target;
    while (end < line && bytes[end] != ' ')
        end++;
    if (!method || target >= line || bytes[target] != '/' || end == line ||
        line + 1 >= length || bytes[line + 1] != '\n')
        return reply_error(req, 400);
    struct span version = {bytes + end + 1, line - end - 1};
    if (!equals(version, SPAN("HTTP/1.1")) && !equals(version, SPAN("HTTP/1.0")))
        return reply_error(req, 400);

    size_t path_end = end;
    for (size_t index = target; index < end; index++) {
        unsigned char byte = bytes[index];
        if (byte <= 32 || byte >= 127 || byte == '#')
            return reply_error(req, 400);
        if (byte == '?' && path_end == end)
            path_end = index;
    }
    req->path = (struct span){bytes + target, path_end - target};
    req->head = equals((struct span){bytes, method}, SPAN("HEAD"));
    req->get = equals((struct span){bytes, method}, SPAN("GET"));
#ifdef TINY_EXTRA_METHODS
    req->method = (struct span){bytes, method};
#endif
#ifdef TINY_JSON
    req->headers = (struct span){bytes + line + 2, length - line - 2};
    req->buffered = (struct span){bytes + length, available - length};
#else
    (void)available;
#endif
    route_request(req);
}

void serve_request(tiny_stream stream) {
    struct request req;
    req.stream = stream;
    char buffer[4096];
    size_t used = 0;
    while (used < sizeof(buffer)) {
        long count = transport_read(stream, buffer + used, sizeof(buffer) - used);
        if (count <= 0)
            return;
        size_t end = used + (size_t)count;
        for (; used < end; used++) {
            if (used >= 3 && equals((struct span){buffer + used - 3, 4}, SPAN("\r\n\r\n")))
                return handle_headers(&req, buffer, used + 1, end);
        }
    }
    reply_error(&req, 431);
}
