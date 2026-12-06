#!/usr/bin/env python3
"""Check Tiny Rune HTTP and optionally compare with a running Vectrune app."""
import argparse
from contextlib import nullcontext
from http.client import HTTPResponse
import socket


def check(connection, request, status, body=b"", method="GET", length=None, allow=("GET", "HEAD")):
    connection.sendall(request)
    reply = HTTPResponse(connection, method=method)
    try:
        reply.begin()
        assert reply.status == status, (request, reply.status, status)
        expected_length = len(body) if length is None else length
        assert reply.getheader("Content-Length") == (None if status == 204 else str(expected_length)), reply.headers
        if status in (200, 204) or body:
            assert reply.getheader("Content-Type") == "text/plain; charset=utf-8", reply.headers
        if status == 405:
            allowed = reply.getheader("Allow", "").split(",")
            assert {method.strip() for method in allowed} == set(allow), reply.headers
        assert reply.read() == body, (request, body)
    finally:
        reply.close()


def check_cases(cases, address, serial=None):
    for method, path, status, body, length in cases:
        request = f"{method} {path} HTTP/1.1\r\nHost: localhost\r\n\r\n".encode()
        with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
            check(connection, request, status, body, method, length)


def check_post_cases(post, cases, address, serial):
    for payload, status, body in cases:
        wire = post + f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload
        with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
            check(connection, wire, status, body, method="POST")


def check_echo(address, serial=None, tiny=False):
    post = b"POST /echo HTTP/1.1\r\nHost: localhost\r\n"
    parse_error = b"parse-json error: "
    missing_error = parse_error + b"EOF while parsing a value at line 1 column 0"
    deep = b"[" * 100 + b"0" + b"]" * 100
    many_maps = b"[" + b",".join([b'{"":0}'] * 580) + b"]"
    maximum = b'"' + b"x" * 4094 + b'"'
    cases = [
        (b'{ "z": 1, "a": [true, null], "z": 2 }', 200, b'{"a":[true,null],"z":2}'),
        (b'[false,"\\u00e9",1.2500,-2]', 200, '[false,"é",1.25,-2]'.encode()),
        (b'"abc"', 200, b'"abc"'),
        (b'null', 200, b'null'),
        (deep, 200, deep),
        (many_maps, 200, many_maps),
        (maximum, 200, maximum),
        (b"", 500, missing_error),
        (b" ", 500, parse_error + b"EOF while parsing a value at line 1 column 1"),
        (b"{", 500, parse_error + b"EOF while parsing an object at line 1 column 1"),
        (b"{} x", 500, parse_error + b"trailing characters at line 1 column 4"),
        (b"\xff", 400, b"Request body didn't contain valid UTF-8: invalid utf-8 sequence of 1 bytes from index 0"),
    ]
    check_post_cases(post, cases, address, serial)
    with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
        check(connection, post + b"\r\n", 500, missing_error)
    with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
        check(connection, post + b"Transfer-Encoding: chunked\r\n\r\n2\r\nnu\r\n2\r\nll\r\n0\r\n\r\n", 200, b"null")
    with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
        connection.sendall(post + b"Content-Length: 4\r\nExpect: 100-continue\r\n\r\n")
        interim = b"HTTP/1.1 100 Continue\r\n\r\n"
        with connection.makefile("rb") as incoming:
            assert incoming.read(len(interim)) == interim
        check(connection, b"null", 200, b"null")
    with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
        check(connection, b"GET /echo HTTP/1.1\r\nHost: localhost\r\n\r\n", 405, allow=("POST",))
    if tiny:
        for framing, status in [
            (b"Content-Length: 4097\r\n\r\n", 413),
            (b"Transfer-Encoding: chunked\r\n\r\n1001\r\n", 413),
            (b"Content-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n", 400),
            (b"Transfer-Encoding: chunked\r\n\r\nh\r\n", 400),
        ]:
            with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
                check(connection, post + framing, status)


def check_orders(address, serial=None, limits=False):
    post = b"POST /orders HTTP/1.1\r\nHost: localhost\r\n"
    prefix = b'{"accepted":true,' if limits else b'{'
    cases = [
        (b'{"id":9.0,"item":"cup","quantity":2,"rush":false}', 201, prefix + b'"id":9,"item":"cup"}'),
        (b'{"rush":true,"quantity":10,"item":"m\\u00fcg","id":7,"extra":[]}',
         201, prefix + '"id":7,"item":"müg"}'.encode()),
        (b'{"id":8,"item":"cup","rush":true}', 400, b"verify: missing field `quantity`"),
        (b'{}', 400, b"verify: missing field `id`"),
        (b'{"id":"9","item":null}', 400, b"verify: field `id` type mismatch"),
        (b'{"id":9,"item":null,"quantity":2,"rush":true}', 400, b"verify: field `item` type mismatch"),
        (b'{"id":9,"item":"cup","quantity":2,"rush":"yes"}', 400, b"verify: field `rush` type mismatch"),
        (b'[]', 400, b"verify: expected an object for schema `Order`"),
        (b'{', 400, b"verify: invalid JSON"),
        (b'', 400, b"verify: invalid JSON"),
        (b'\xff', 400, b"Request body didn't contain valid UTF-8: invalid utf-8 sequence of 1 bytes from index 0"),
    ]
    if limits:
        failure = b'{"error":"Quantity limit exceeded","limit":10,"requested":'
        cases.extend([
            (b'{"id":9,"item":"cup","quantity":11,"rush":false}', 422, failure + b'11}'),
            (b'{"id":9,"item":"cup","quantity":10.25,"rush":true}', 422, failure + b'10.25}'),
        ])
    check_post_cases(post, cases, address, serial)
    with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
        check(connection, b"GET /orders HTTP/1.1\r\nHost: localhost\r\n\r\n", 405, allow=("POST",))


def check_item(address, cases, allow, serial=None):
    for method, payload, status, response, *head_length in cases:
        headers = f"{method} /item HTTP/1.1\r\nHost: localhost\r\n"
        if payload is not None:
            headers += f"Content-Length: {len(payload)}\r\n"
        wire = headers.encode() + b"\r\n" + (payload or b"")
        with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
            check(connection, wire, status, response, method, next(iter(head_length), None), allow)


def check_crud(address, serial=None):
    check_item(address, [
        ("POST", b'{"id":2,"name":"coffee"}', 201, b'{"id":2,"name":"coffee"}'),
        ("PUT", b'{"id":2,"name":"coffee","extra":1}', 200, b'{"id":2,"name":"coffee"}'),
        ("PUT", b'{"id":2}', 400, b"verify: missing field `name`"),
        ("PATCH", b'{ "name": "tea" }', 200, b'{"name":"tea"}'),
        ("PATCH", b'{', 500, b"parse-json error: EOF while parsing an object at line 1 column 1"),
        ("DELETE", None, 204, b""),
        ("HEAD", None, 200, b"", 19),
        ("GET", None, 200, b'{"service":"items"}'),
        ("OPTIONS", None, 405, b""),
    ], ("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"), serial)


def check_storage(address, phase):
    missing = b"json.store: document not found"
    saved = b'{"active":null,"name":"tea","quantity":2}'
    if phase == "write":
        cases = [
            ("GET", None, 404, missing),
            ("PATCH", b'{"name":"tea"}', 404, missing),
            ("POST", b'[1]', 400, b"json.store: expected a JSON object"),
            ("POST", b'{"name":"coffee","extra":true}', 201, b'{"extra":true,"name":"coffee"}'),
            ("POST", b'{"name":"tea"}', 409, b"json.store: document already exists"),
            ("GET", None, 200, b'{"extra":true,"name":"coffee"}'),
            ("PUT", b'{"name":"tea","quantity":1}', 200, b'{"name":"tea","quantity":1}'),
            ("PATCH", b'{"oversize":"' + b'x' * 4079 + b'"}', 413, b""),
            ("GET", None, 200, b'{"name":"tea","quantity":1}'),
            ("PATCH", b'{"quantity":2,"active":null}', 200, saved),
            ("OPTIONS", None, 405, b""),
        ]
    elif phase == "delete":
        cases = [
            ("HEAD", None, 200, b"", len(saved)),
            ("GET", None, 200, saved),
            ("DELETE", None, 204, b""),
            ("GET", None, 404, missing),
        ]
    else:
        cases = [("GET", None, 404, missing), ("DELETE", None, 404, missing)]
    check_item(address, cases, ("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("port", type=int)
    parser.add_argument("--serial", action="store_true", help="reuse the serial link")
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument("--health-only", action="store_true")
    profile.add_argument("--echo", action="store_true", help="test the echo.rune sample")
    profile.add_argument("--orders", action="store_true", help="test the orders.rune sample")
    profile.add_argument("--limits", action="store_true", help="test if/else in limits.rune")
    profile.add_argument("--crud", action="store_true", help="test stateless CRUD method dispatch")
    profile.add_argument("--storage", choices=("write", "delete", "empty"), help="run a persistence test phase")
    parser.add_argument("--reference-port", type=int, help="loopback Vectrune port serving the same Rune file")
    args = parser.parse_args()
    address = ("127.0.0.1", args.port)
    reference = ("127.0.0.1", args.reference_port) if args.reference_port is not None else None
    if args.storage:
        if args.serial:
            parser.error("storage requires a hosted Linux, macOS, or Windows target")
        if reference:
            check_storage(reference, args.storage)
        check_storage(address, args.storage)
        print(f"Storage {args.storage} checks passed")
        return
    if args.crud:
        if reference:
            check_crud(reference)
        with socket.create_connection(address, timeout=4) if args.serial else nullcontext() as serial:
            check_crud(address, serial)
        print("CRUD parity and smoke checks passed")
        return
    cases = [
        ("GET", "/health", 200, b'{"ok":true}', None),
        ("HEAD", "/health?ignored=1", 200, b"", 11),
        ("GET", "/missing", 404, b"", None),
        ("POST", "/health", 405, b"", None),
        ("POST", "/missing", 404, b"", None),
    ]
    has_greeting = not (args.health_only or args.echo or args.orders or args.limits)
    if not has_greeting:
        cases.append(("GET", "/hello/Ada", 404, b"", None))
    else:
        cases.extend([
            ("GET", "/hello/Ada%20Lovelace", 200, b"Hello, Ada Lovelace!", None),
            ("HEAD", "/hello/Ada", 200, b"", 11),
            ("GET", "/hello/x/y", 404, b"", None),
        ])
    tiny_only = [("GET", "/health#fragment", 400, b"", None)]
    if has_greeting:
        tiny_only.append(("GET", "/hello/%ZZ", 400, b"", None))
    if reference:
        check_cases(cases, reference)
        if args.echo:
            check_echo(reference)
        if args.orders or args.limits:
            check_orders(reference, limits=args.limits)
    with socket.create_connection(address, timeout=4) if args.serial else nullcontext() as serial:
        check_cases(cases + tiny_only, address, serial)
        if args.echo:
            check_echo(address, serial, tiny=True)
        if args.orders or args.limits:
            check_orders(address, serial, limits=args.limits)
        # On serial, test an oversized request last because its remaining bytes
        # are delivered over the same stream as the next request.
        request = b"GET /health HTTP/1.1\r\nX: " + b"x" * 4096 + b"\r\n\r\n"
        with nullcontext(serial) if serial else socket.create_connection(address, timeout=4) as connection:
            check(connection, request, 431)
    print("HTTP parity and smoke tests passed" if args.reference_port is not None else "HTTP smoke test passed")


if __name__ == "__main__":
    main()
