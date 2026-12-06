#ifndef TINY_REST_HOST_PORT_H
#define TINY_REST_HOST_PORT_H

static unsigned parse_port(const char *value) {
    unsigned port = 0;
    while (*value && port <= 65535) {
        if (*value < '0' || *value > '9')
            return 0;
        port = port * 10 + (unsigned)(*value++ - '0');
    }
    return port <= 65535 ? port : 0;
}

#endif
