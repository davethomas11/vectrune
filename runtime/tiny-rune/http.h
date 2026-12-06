#ifndef TINY_REST_HTTP_H
#define TINY_REST_HTTP_H

typedef __SIZE_TYPE__ size_t;

#ifdef _WIN32
typedef __UINTPTR_TYPE__ tiny_stream;
#else
typedef int tiny_stream;
#endif

struct span {
    const char *bytes;
    size_t length;
};

#define SPAN(literal) (struct span){literal, sizeof(literal) - 1}

// The transport returns EOF or an error as zero or a negative value.
long transport_read(tiny_stream stream, char *buffer, size_t length);
void transport_write(tiny_stream stream, const char *buffer, size_t length);
void serve_request(tiny_stream stream);

#ifdef TINY_JSON
enum { TINY_BODY_LIMIT = 4096 };
int tiny_read_body(tiny_stream stream, struct span headers, struct span buffered, char *output, size_t *length);
void tiny_json_echo(void *context, const char *body, size_t length);
void tiny_json_response(void *context, unsigned status, const char *bytes, size_t length);
#endif

#ifdef TINY_JSON_VERIFY
struct schema_field {
    struct span name;
    struct span kind;
};

struct response_part {
    struct span text;
    struct span field;
};

struct response_shape {
    struct span header;
    const struct response_part *parts;
    size_t part_count;
};

#ifdef TINY_JSON_CONDITION
struct conditional_response {
    struct span field;
    double threshold;
    unsigned operator;
    const struct response_shape *when_true;
};
#endif

struct json_validation {
    struct span schema;
    const struct schema_field *fields;
    size_t field_count;
    const struct response_shape *response;
#ifdef TINY_JSON_CONDITION
    const struct conditional_response *conditional;
#endif
};

void tiny_json_verify(void *context, const char *body, size_t length, const struct json_validation *validation);
#endif

#if defined(TINY_JSON_VERIFY) || defined(TINY_STORE)
void tiny_json_shaped_response(
    void *context, const char *header, size_t header_length, const char *bytes, size_t length
);
#endif

#ifdef TINY_STORE
struct store_route {
    const char *directory;
    const char *path;
    const char *lock;
    const char *temporary;
    const char *header;
    size_t header_length;
    unsigned operation;
};

long tiny_linux_syscall(long number, long a, long b, long c, long d);
void tiny_json_store(void *context, const char *bytes, size_t length, const struct store_route *route);
#endif

#endif
