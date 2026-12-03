"""Validate the official catalog and generate its Rune-Web view data."""
import argparse
import json
from pathlib import Path
import re
from urllib.parse import urlsplit

SITE = Path(__file__).resolve().parent
ARTIFACTS = SITE / "artifacts"
PACKAGES = ARTIFACTS / "packages"
GENERATED = SITE / "artifacts.generated.rune"
GENERATED_IMPORT = f'import "{GENERATED.name}"'
PACKAGE_ID = re.compile(r"[a-z0-9_-]{1,64}")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_https(url):
    parsed = urlsplit(url)
    require(parsed.scheme == "https" and parsed.hostname and not parsed.username
            and not parsed.password and not any(ch.isspace() for ch in url),
            f"Expected an absolute HTTPS URL: {url}")


def encode_json(value):
    return json.dumps(value, ensure_ascii=False, indent=2) + "\n"


def read_catalog():
    files = sorted(PACKAGES.glob("*.json"))
    require(files, f"No catalog entries in {PACKAGES}")
    packages = []
    for path in files:
        package = json.loads(path.read_text(encoding="utf-8"))
        require(PACKAGE_ID.fullmatch(path.stem) and path.stem == package["id"],
                f"Catalog entry {path.name} must match its lowercase package ID")
        packages.append(package)
    return {
        "$schema": "https://vectrune.com/artifacts/index-v1.schema.json",
        "schema_version": 1,
        "name": "Vectrune Official Artifacts",
        "packages": packages,
    }


def render_catalog(index):
    index_json = encode_json(index)
    require(len(index_json.encode("utf-8")) <= 1024 * 1024, "Artifact catalog exceeds 1 MiB")
    cards = []
    for package in index["packages"]:
        name = package["id"]
        for field in ("name", "summary"):
            require(isinstance(package[field], str) and package[field].strip(),
                    f"Missing {field} for {name}")
        require(package["kind"] in ("rune", "native"), f"Invalid package kind: {name}")
        check_https(package["git"])
        check_https(package["homepage"])
        documentation = package["documentation"]
        check_https(documentation["url"])
        check_https(documentation["source"])
        require(urlsplit(documentation["source"]).path.endswith(".rune"),
                f"Usage guide source must be a .rune file for {name}")
        versions = {}
        for release in package["releases"]:
            version = release["version"]
            require(version not in versions, f"Duplicate version {version} for {name}")
            require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[+-][0-9A-Za-z.+-]+)?", version),
                    f"Invalid version {version} for {name}")
            require(re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})", release["commit"]),
                    f"Invalid Git commit for {name} {version}")
            check_https(release["url"])
            versions[version] = release
        default = package["default_version"]
        require(default in versions, f"Missing default release for {name}")
        translations = package.get("translations", {})
        cards.append({
            "id": name, "name": package["name"], "kind": package["kind"],
            "release": versions[default], "homepage": package["homepage"],
            "documentation": documentation,
            "summary": {locale: translations.get(locale, package["summary"]) for locale in ("en", "es", "fr")},
            "install": f"vectrune deps add {name}",
        })
    data = json.dumps(cards, ensure_ascii=False, separators=(",", ":"))
    view = (
        "# Generated from teaching_website/artifacts/packages. Do not edit.\n"
        "@Logic/teaching\nstate:\n"
        f"    artifact_packages = {data}\n"
    )
    return index_json, view


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Write the local native preview module")
    args = parser.parse_args()
    try:
        _, view = render_catalog(read_catalog())
        if args.write:
            GENERATED.write_text(view, encoding="utf-8")
    except (KeyError, OSError, ValueError) as error:
        parser.exit(1, f"Artifact catalog error: {error}\n")
