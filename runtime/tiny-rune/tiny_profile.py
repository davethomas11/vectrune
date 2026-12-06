"""Shared Tiny Rune compatibility checks for the builder and Vectrune CLI."""
from dataclasses import dataclass
from http import HTTPStatus
import json
import re
import sys

PATH = r"(?:/[A-Za-z0-9._~-]+)*"
IDENTIFIER = r"[A-Za-z_][A-Za-z_0-9]*"
BODY_METHODS = ("POST", "PUT", "PATCH")
METHODS = ("GET", *BODY_METHODS, "DELETE")
PARAM = re.compile(rf"\{{({IDENTIFIER})\}}")
HTTP_HEADER = "HTTP/1.1 {} {}\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\nContent-Length: "


@dataclass(frozen=True)
class ResponseShape:
    header: str
    parts: tuple


@dataclass(frozen=True)
class VerifiedResponse:
    schema: str
    fields: tuple
    response: ResponseShape
    branch: tuple | None = None


@dataclass(frozen=True)
class StoredResponse:
    path: str
    operation: str
    header: str


STORE_OPERATIONS = {"GET": "get", "POST": "create", "PUT": "put", "PATCH": "patch", "DELETE": "delete"}


def store_path(properties):
    path = properties.get("native_path")
    if (set(properties) != {"type", "native_path"} or properties.get("type") != "json-file"
            or not isinstance(path, str) or len(path) > 1024 or not path.endswith(".json")
            or any(not re.fullmatch(r"[A-Za-z0-9._-]{1,200}", part) or part in (".", "..")
                   for part in path.split("/"))):
        raise ValueError("json-file datasource requires a safe relative native_path ending in .json")
    return path


def response_header(code):
    status = HTTPStatus(int(code))
    if not 200 <= status.value <= 599 or status in (204, 205, 304):
        raise ValueError("responses must use a status that permits a body")
    return HTTP_HEADER.format(status.value, status.phrase)


def compile_shape(step, local=None, fields=()):
    if not isinstance(step, dict) or set(step) != {"status", "shape"}:
        raise ValueError("expected a respond step with an object response")
    shape = {}
    for member in step["shape"]:
        key = member["key"]
        if key in shape:
            raise ValueError(f"duplicate response key {key}")
        if "field" in member and (member["root"] != local or member["field"] not in fields):
            raise ValueError("response fields must be literals or verified field accesses")
        shape[key] = member
    chunks = []
    text = "{"
    for index, (key, member) in enumerate(sorted(shape.items())):
        if index:
            text += ","
        text += json.dumps(key, ensure_ascii=False) + ":"
        if "literal" in member:
            text += member["literal"]
        else:
            chunks.append((text, member["field"]))
            text = ""
    chunks.append((text + "}", ""))
    return ResponseShape(response_header(step["status"]), tuple(chunks))


def describe_steps(steps):
    names = []
    for step in steps:
        if isinstance(step, dict):
            names.append("respond" if "status" in step else next(iter(step), "empty step"))
        else:
            words = step.split()
            if len(words) > 2 and words[1] == "=":
                words = words[2:]
            names.append(words[0] if words else "empty step")
    return ", ".join(names) or "no steps"


def compile_body_route(steps, schemas):
    if not steps or not isinstance(steps[0], str):
        raise ValueError(f"request body route requires parse-json or verify before responding (found {describe_steps(steps)})")
    action = steps[0]
    assignment = re.fullmatch(rf"({IDENTIFIER})\s*=\s*parse-json", action)
    if assignment and len(steps) == 2 and isinstance(steps[1], str):
        if steps[1].split() == ["respond", "200", assignment[1]]:
            return None
    verification = re.fullmatch(rf"verify\s+body\s+as\s+({IDENTIFIER})\s+into\s+({IDENTIFIER})", action)
    if not verification:
        raise ValueError(f"request body route requires parse-json or verify before responding (found {describe_steps(steps)})")
    schema, local = verification.groups()
    if schema not in schemas:
        raise ValueError(f"unknown schema {schema}")
    fields = schemas[schema]
    if len(steps) == 2:
        return VerifiedResponse(schema, tuple(sorted(fields.items())), compile_shape(steps[1], local, fields))
    if len(steps) == 3 and isinstance(steps[1], dict) and isinstance(steps[2], dict):
        yes, no = steps[1:]
        if set(yes) == {"if", "steps"} and set(no) == {"else"} and len(yes["steps"]) == len(no["else"]) == 1:
            condition = yes["if"]
            if condition["root"] != local or fields.get(condition["field"]) != "number":
                raise ValueError("if requires a comparison on a verified number field")
            when_true = compile_shape(yes["steps"][0], local, fields)
            when_false = compile_shape(no["else"][0], local, fields)
            return VerifiedResponse(schema, tuple(sorted(fields.items())), when_false, (condition, when_true))
    raise ValueError(f"verified body route requires a response or one if/else with a response in each branch (found {describe_steps(steps)})")


def compile_static(steps, parameter):
    if len(steps) != 1 or describe_steps(steps) != "respond":
        raise ValueError(f"expected one respond step (found {describe_steps(steps)})")
    if isinstance(steps[0], dict):
        shape = compile_shape(steps[0])
        return shape.header, shape.parts[0][0], None
    response = re.fullmatch(r'respond\s+([2-5][0-9]{2})\s+"([^"\\\x00-\x1f]*)"', steps[0])
    if not response:
        raise ValueError("expected a quoted string or object response")
    if response[1] == "204" and not response[2]:
        header = HTTP_HEADER.format(204, HTTPStatus.NO_CONTENT.phrase)
        return header.removesuffix("Content-Length: ") + "\r\n", None, None
    placeholder = "{path.params." + parameter[1] + "}" if parameter else None
    before, found, after = response[2].partition(placeholder) if placeholder else (response[2], "", "")
    if any(brace in part for part in (before, after) for brace in "{}"):
        raise ValueError("only one interpolation of the route parameter is supported")
    return response_header(response[1]), before, after if found else None


def compile_store(method, steps, sources):
    if len(steps) != 2 or not all(isinstance(step, str) for step in steps):
        return None
    words = steps[0].split()
    if "json.store" not in words:
        return None
    target = None
    if len(words) >= 3 and words[1:3] == ["=", "json.store"]:
        target, words = words[0], words[2:]
    if len(words) < 3 or words[0] != "json.store" or words[1] not in sources:
        raise ValueError("json.store requires a declared json-file datasource")
    operation = STORE_OPERATIONS[method]
    tail = [operation, "body"] if method in BODY_METHODS else [operation]
    if words[2:] != tail:
        raise ValueError(f"{method} requires json.store with {operation}")
    if operation == "delete":
        if target is not None or steps[1].split() != ["respond", "204", '""']:
            raise ValueError('json.store delete requires respond 204 ""')
        header = compile_static([steps[1]], None)[0]
    else:
        status = "201" if operation == "create" else "200"
        if not target or not re.fullmatch(IDENTIFIER, target) or steps[1].split() != ["respond", status, target]:
            raise ValueError(f"assign json.store to a local and respond {status} with that local")
        header = response_header(status)
    return StoredResponse(sources[words[1]], operation, header)


def compile_route(section, routes, captures, schemas, sources, target):
    parts, properties, series = (section[key] for key in ("path", "properties", "series"))
    if len(parts) < 3:
        raise ValueError("expected a method and path")
    method = parts[1]
    if method not in METHODS:
        raise ValueError(f"unsupported HTTP method {method}")
    if section["records"]:
        raise ValueError("route records are outside the Tiny Rune profile")
    if properties:
        raise ValueError(f"unsupported route settings: {', '.join(sorted(properties))}")
    if set(series) != {"run"}:
        raise ValueError("expected a single run block")
    path = "/" + "/".join(parts[2:])
    prefix, _, last = path.rpartition("/")
    parameter = PARAM.fullmatch(last)
    if path != "/" and not re.fullmatch(PATH, path):
        if not parameter or not re.fullmatch(PATH, prefix):
            raise ValueError("only literal paths and one final {parameter} are supported")
    key = prefix + "/" if parameter else path
    if parameter and captures.setdefault(key, parameter[1]) != parameter[1]:
        raise ValueError("methods on the same path must use the same parameter name")
    methods = routes.setdefault((bool(parameter), key), {})
    if method in methods:
        raise ValueError("duplicate route")
    steps = series["run"]
    stored = compile_store(method, steps, sources)
    if stored:
        if parameter:
            raise ValueError("json.store requires a literal route path")
        if target == "kernel":
            raise ValueError("json-file persistence requires Linux, macOS, or Windows")
        methods[method] = stored
    else:
        methods[method] = compile_body_route(steps, schemas) if method in BODY_METHODS else compile_static(steps, parameter)


def compile_routes(sections, target):
    schemas = {}
    sources = {}
    routes = {}
    captures = {}
    app_count = 0
    route_sections = []
    diagnostics = []
    for section in sections:
        path, properties, series = (section[key] for key in ("path", "properties", "series"))
        if path[0] == "Route":
            route_sections.append(section)
            continue
        if path == ["App"]:
            app_count += 1
        label = "@" + "/".join(path)
        try:
            if section["records"]:
                raise ValueError("records are outside the Tiny Rune profile")
            if path == ["App"]:
                if properties.get("type") != "REST":
                    kind = properties.get("type")
                    raise ValueError(f"unsupported app type {kind!r}; Tiny Rune requires type = REST")
                settings = (properties.keys() - {"type"}) | series.keys()
                if settings:
                    raise ValueError(f"unsupported app settings: {', '.join(sorted(settings))}")
            elif len(path) == 2 and path[0] == "Schema":
                name = path[1]
                if not re.fullmatch(IDENTIFIER, name) or name in schemas or not properties or series:
                    raise ValueError(f"invalid or duplicate schema {name}")
                for field, kind in sorted(properties.items()):
                    if not re.fullmatch(IDENTIFIER, field) or kind not in ("string", "number", "bool"):
                        raise ValueError(f"unsupported field {field!r} of type {kind!r}; use string, number, or bool")
                schemas[name] = properties
            elif len(path) == 2 and path[0] in ("DataSource", "Datasource"):
                name = path[1]
                if not re.fullmatch(IDENTIFIER, name) or name in sources or series:
                    raise ValueError(f"invalid or duplicate datasource {name}")
                if properties.get("type") != "json-file":
                    raise ValueError(f"unsupported datasource type {properties.get('type')!r}; use json-file")
                sources[name] = store_path(properties)
            else:
                raise ValueError("unsupported Tiny Rune section")
        except ValueError as error:
            diagnostics.append(f"{label}: {error}")
    if app_count != 1:
        diagnostics.append("expected exactly one @App with type = REST")

    for section in route_sections:
        parts = section["path"]
        label = f"{parts[1]} /{'/'.join(parts[2:])}" if len(parts) >= 3 else "@" + "/".join(parts)
        if section.get("errors"):
            diagnostics.extend(f"{label}: {error}" for error in section["errors"])
            continue
        try:
            compile_route(section, routes, captures, schemas, sources, target)
        except ValueError as error:
            diagnostics.append(f"{label}: {error}")
    if not route_sections:
        diagnostics.append("expected at least one route")
    if diagnostics:
        raise ValueError("\n".join(diagnostics))
    return routes


def check_target(target, arch):
    if target == "windows" and arch != "amd64":
        raise ValueError("Windows requires --arch amd64")
    if target == "kernel" and arch != "arm64":
        raise ValueError("the QEMU virt kernel requires --arch arm64")


def supported_message(source, target, arch):
    return f"{source}: supported by Tiny Rune for {target}/{arch}"


def diagnostics(source, error):
    return "\n".join(f"{source}: {line}" for line in str(error).splitlines()) + "\n"


def check_from_stdin():
    source, target, arch = sys.argv[1:]
    try:
        check_target(target, arch)
        plan = json.load(sys.stdin)
        if "error" in plan:
            raise ValueError(plan["error"])
        compile_routes(plan["sections"], target)
    except ValueError as error:
        sys.exit(diagnostics(source, error).rstrip("\n"))
    print(supported_message(source, target, arch))
