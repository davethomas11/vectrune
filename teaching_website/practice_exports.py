"""Prepare trusted CLI game exports to accept a small set of typed Rune literals."""

from hashlib import sha256
import json
import re


def setting(section, name, kind, bounds=None, *, target=None):
    """Use a state field unless the declaration configures a renderer field."""
    data = {
        "section": section,
        "name": name,
        "kind": kind,
        "payload": "renderer" if target else "state",
        "path": target or [name],
    }
    if bounds:
        data["min"], data["max"] = bounds
    return data


SETTINGS = {
    "firefly-tap": [
        setting("@Logic/meadow", "round_ticks", "integer", (10, 1200)),
        setting("@Logic/meadow", "glow", "color"),
    ],
    "moon-basket": [
        setting("@Logic/basket", "fall_speed", "number", (0.25, 10)),
        setting("@Logic/basket", "catch_range", "integer", (4, 50)),
    ],
    "kite-courier": [
        setting("@Logic/sky", "glide", "number", (0.25, 12)),
        setting("@Animation/kite", "fps", "integer", (1, 30), target=["animations", "kite", "fps"]),
    ],
    "beacon-garden": [
        setting("@Logic/garden", "goal_x", "number", (2.5, 6.5)),
        setting("@Perspective/lens", "fov", "number", (35, 110), target=["fov"]),
    ],
    "comet-sweep": [
        setting("@Logic/sweep", "comet_speed", "number", (0.25, 6)),
        setting("@Logic/sweep", "gate_range", "integer", (0, 10)),
    ],
}

BROWSER_ENGINES = {
    "firefly-tap": "rune-web",
    "moon-basket": "pixel",
    "kite-courier": "sprite2d",
    "beacon-garden": "pixel-3d",
    "comet-sweep": "ascii-animator",
}

STATE = re.compile(r"(?m)^  stateJson: (?=\{)")
RENDERER = re.compile(r"(?m)^__Rune(?:Pixel|Pixel3D|Sprite2D)Runtime\.configure\((?=\{)")
ASCII = re.compile(r"(?m)^__RuneAsciiBrowser\.mount\((?=\{)")
DECLARATION = re.compile(r"^\s*(\w+)\s*=\s*(.+)$")
DECODER = json.JSONDecoder()


def export_settings(source):
    text = source.read_bytes()
    fields = [dict(field) for field in SETTINGS.get(source.stem, ())]
    lookup = {(field["section"], field["name"]): field for field in fields}
    section = None
    for raw in text.decode("utf-8").splitlines():
        line = raw.strip()
        if line.startswith("@"):
            section = line
        assignment = DECLARATION.fullmatch(line)
        if assignment is None:
            continue
        name, literal = assignment.groups()
        field = lookup.get((section, name))
        if field is not None:
            if "default" in field:
                raise ValueError(f"{source.name}: duplicate editable value {name}")
            field["default"] = json.loads(literal)
    for field in fields:
        if "default" not in field:
            raise ValueError(f"{source.name}: editable value {field['name']} was not found")
    return {"version": sha256(text).hexdigest(), "fields": fields}


def script_json(value):
    return json.dumps(value, ensure_ascii=True, separators=(",", ":")).replace("<", "\\u003c")


def wrap_payloads(html, settings):
    fields = settings["fields"]
    found = set()

    def record(kind, payload):
        for field in fields:
            if field["payload"] != kind:
                continue
            value = payload
            for key in field["path"]:
                if not isinstance(value, dict) or key not in value:
                    break
                value = value[key]
            else:
                if value != field["default"]:
                    raise ValueError(f"Compiled value does not match the Rune source for {field['name']}")
                found.add(field["name"])

    def embed(text, marker, kind):
        # Work backward so replacements leave earlier match offsets intact.
        for match in reversed(list(marker.finditer(text))):
            start = match.end()
            payload, end = DECODER.raw_decode(text, start)
            record(kind, payload)
            encoded = text[start:end]
            text = text[:start] + f'__RunePractice.apply("{kind}",{encoded})' + text[end:]
        return text

    html = embed(embed(html, STATE, "state"), RENDERER, "renderer")
    if match := ASCII.search(html):
        start = match.end()
        config, end = DECODER.raw_decode(html, start)
        program = config.pop("program")
        state_match = STATE.search(program)
        if state_match is None:
            raise ValueError("ASCII practice export is missing its compiled initial state")
        state, cut = DECODER.raw_decode(program, state_match.end())
        record("state", state)
        prepared = (
            f"__RunePractice.ascii({script_json(config)},{script_json(program[:state_match.end()])},"
            f"{script_json(state)},{script_json(program[cut:])})"
        )
        html = html[:start] + prepared + html[end:]
    missing = {field["name"] for field in fields} - found
    if missing:
        raise ValueError(f"No compiled game data for {', '.join(sorted(missing))}")
    bootstrap = (
        '<script id="practice-settings" type="application/json">'
        + script_json(settings)
        + '</script><script src="../practice-values.js?v=1"></script>'
    )
    return html.replace("</head>", bootstrap + "</head>", 1)
