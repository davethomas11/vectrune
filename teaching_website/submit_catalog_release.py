"""Propose a reviewed catalog update for a published GitHub release."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
from urllib.parse import quote

from artifacts_metadata import PACKAGE_ID, PACKAGES, encode_json, read_catalog, render_catalog

CATALOG = "davethomas11/vectrune"
REPO = re.compile(r"[A-Za-z0-9-]+/[A-Za-z0-9_.-]+")
VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?")
NATIVE_SUFFIXES = (".tar.gz", ".tar.xz", ".zip", ".so", ".dylib", ".dll")


def command(*args, cwd=None, input=None):
    return subprocess.check_output(args, cwd=cwd, input=input, text=True).strip()


def api(path, *args):
    return json.loads(command("gh", "api", path, *args))


def version_from_tag(tag):
    version = tag.removeprefix("v")
    match = VERSION.fullmatch(version)
    if not match or any(part.isdecimal() and len(part) > 1 and part.startswith("0")
                        for part in (match[4] or "").split(".")):
        raise ValueError(f"Expected a semantic version tag, got {tag!r}")
    return version


def published_release(repo, tag):
    release = api(f"repos/{repo}/releases/tags/{quote(tag, safe='')}")
    if release["draft"] or release["tag_name"] != tag:
        raise ValueError("Expected a published release with the requested tag")
    obj = api(f"repos/{repo}/git/ref/tags/{quote(tag, safe='')}")["object"]
    for _ in range(8):
        if obj["type"] == "commit" and re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", obj["sha"]):
            return release, obj["sha"]
        if obj["type"] != "tag":
            break
        obj = api(f"repos/{repo}/git/tags/{obj['sha']}")["object"]
    raise ValueError(f"Tag {tag} does not resolve to a Git commit")


def verify_native_assets(repo, tag, assets):
    binaries = {asset["name"]: asset["digest"] for asset in assets
                if asset["name"].endswith(NATIVE_SUFFIXES)}
    if not binaries or not any(asset["name"] == "SHA256SUMS" for asset in assets):
        raise ValueError("Native releases need binary assets and SHA256SUMS")
    with tempfile.TemporaryDirectory() as directory:
        command("gh", "release", "download", tag, "--repo", repo, "--pattern", "SHA256SUMS",
                "--dir", directory)
        checksums = {}
        for line in (Path(directory) / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
            match = re.fullmatch(r"([0-9a-fA-F]{64}) [ *]([^/\\]+)", line)
            if not match or match[2] in checksums:
                raise ValueError("Invalid or duplicate entry in SHA256SUMS")
            checksums[match[2]] = f"sha256:{match[1].lower()}"
    for name, digest in binaries.items():
        if not digest or checksums.get(name) != digest:
            raise ValueError(f"Checksum does not match GitHub release asset {name}")


def propose(package, record, promote=False, prerelease=False):
    """Append an immutable version and optionally promote a stable release."""
    version = record["version"]
    existing = next((item for item in package["releases"] if item["version"] == version), None)
    if existing is not None and any(existing.get(key) != value for key, value in record.items()):
        raise ValueError(f"Catalog version {version} already points to a different release")
    if promote:
        candidate = VERSION.fullmatch(version)
        default = VERSION.fullmatch(package["default_version"])
        if prerelease or candidate[4]:
            raise ValueError("A prerelease cannot become the default through this workflow")
        if tuple(map(int, candidate.groups()[:3])) < tuple(map(int, default.groups()[:3])):
            raise ValueError("Cannot replace the default with an older release")
    changed = existing is None or (promote and package["default_version"] != version)
    if existing is None:
        package["releases"].append(record)
    if promote:
        package["default_version"] = version
    return changed


def submit(args):
    if not REPO.fullmatch(args.repository) or not PACKAGE_ID.fullmatch(args.package):
        raise ValueError("Expected a GitHub owner/repo and a lowercase catalog package ID")
    version = version_from_tag(args.tag)
    root = Path(__file__).resolve().parents[1]
    index = read_catalog()
    package = next((item for item in index["packages"] if item["id"] == args.package), None)
    if package is None:
        raise ValueError("The first catalog listing needs a manual pull request")
    git_url = package["git"].removesuffix(".git").rstrip("/")
    if git_url.lower() != f"https://github.com/{args.repository}".lower():
        raise ValueError("The release repository does not own this catalog entry")
    release, commit = published_release(args.repository, args.tag)
    if package["kind"] == "native":
        verify_native_assets(args.repository, args.tag, release["assets"])
    entry = {"version": version, "tag": args.tag, "commit": commit, "url": release["html_url"]}
    changed = propose(package, entry, args.promote, release["prerelease"])
    if args.dry_run:
        print(json.dumps(entry, indent=2))
        print("Catalog change required." if changed else "Version already listed.")
        return
    if not changed:
        print(f"{args.package} {version} is already listed.")
        return

    if args.fork:
        if not REPO.fullmatch(args.fork):
            raise ValueError("Catalog fork must use GitHub owner/repo")
        destination = args.fork
    elif api(f"repos/{CATALOG}")["permissions"].get("push"):
        destination = CATALOG
    else:
        destination = f"{api('user')['login']}/vectrune"
    if destination.lower() != CATALOG.lower():
        fork = api(f"repos/{destination}")
        if fork.get("parent", {}).get("full_name", "").lower() != CATALOG.lower():
            raise ValueError("Set the catalog fork to a fork of the official repository")
    branch = f"catalog/{args.package}-{version}" + ("-default" if args.promote else "")
    head = f"{destination.split('/')[0]}:{branch}"
    existing = api(f"repos/{CATALOG}/pulls", "--method", "GET", "-f",
                   f"head={destination.split('/')[0]}:{branch}", "-f", "state=open")
    if existing:
        print(existing[0]["html_url"])
        return

    render_catalog(index)
    package_file = PACKAGES / f"{args.package}.json"
    package_file.write_text(encode_json(package), encoding="utf-8")
    package_path = package_file.relative_to(root)
    command("git", "add", package_path, cwd=root)
    title = f"Catalog: {args.package} {version}" + (" as default" if args.promote else "")
    command("git", "-c", "user.name=vectrune-catalog", "-c",
            "user.email=vectrune-catalog@users.noreply.github.com", "commit", "-m", title, cwd=root)
    command("gh", "auth", "setup-git", "--hostname", "github.com")
    fork_url = f"https://github.com/{destination}.git"
    # A retry can reuse an already-pushed proposal with the same package entry.
    if command("git", "ls-remote", "--heads", fork_url, f"refs/heads/{branch}", cwd=root):
        command("git", "fetch", "--depth", "1", fork_url, f"refs/heads/{branch}", cwd=root)
        command("git", "diff", "--exit-code", "FETCH_HEAD", "HEAD", "--", package_path, cwd=root)
    else:
        command("git", "push", fork_url, f"HEAD:refs/heads/{branch}", cwd=root)
    body = f"Published release: {entry['url']}\n\nGit commit: `{commit}`\n\nCatalog default: `{package['default_version']}`."
    payload = {"head": head, "base": "main", "title": title, "body": body}
    if destination.lower() != CATALOG.lower():
        payload["head_repo"] = destination.split("/")[1]
    pr = json.loads(command("gh", "api", f"repos/{CATALOG}/pulls", "--method", "POST",
                            "--input", "-", input=json.dumps(payload)))
    print(pr["html_url"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--package", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--fork")
    parser.add_argument("--promote", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    try:
        submit(parser.parse_args())
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Catalog submission failed: {error}\n")


if __name__ == "__main__":
    main()
