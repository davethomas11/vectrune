#!/usr/bin/env python3
"""Compile the tiny REST subset to a scratch build context, native executable, or QEMU kernel."""
import argparse
import gzip
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile

from tiny_profile import (
    BODY_METHODS, METHODS, STORE_OPERATIONS, StoredResponse, VerifiedResponse,
    check_target, compile_routes, diagnostics, supported_message,
)

HERE = Path(__file__).resolve().parent
LICENSE = HERE.parents[1] / "LICENSE"
JSON_CRATE = HERE / "json" / "Cargo.toml"
JSON_TARGET_DIR = HERE.parents[1] / "target" / "tiny-rune-json"


def parse_source(source, binary=None):
    if binary is None:
        target = HERE.parents[1] / "target"
        name = "vectrune.exe" if sys.platform == "win32" else "vectrune"
        candidates = (target / profile / name for profile in ("debug", "release"))
        binary = next((path for path in candidates if path.is_file()), None) or shutil.which("vectrune")
    if isinstance(binary, Path):
        binary = binary.resolve()
    if not binary:
        raise ValueError("build the host CLI with cargo build --no-default-features --bin vectrune or set --vectrune")
    process = subprocess.run([binary, "tiny-rune-plan"], input=source, text=True, encoding="utf-8",
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if process.returncode:
        raise ValueError(process.stderr.strip() or "Vectrune could not parse the Tiny Rune source")
    plan = json.loads(process.stdout)
    if plan.get("version") != 1:
        raise ValueError("unsupported Vectrune Tiny Rune plan version")
    return plan["sections"]


def c_string(value):
    return '"' + "".join(f"\\{byte:03o}" for byte in value.encode("utf-8")) + '"'


def emit_shape(lines, name, shape):
    lines.append(f"    static const struct response_part {name}_parts[] = {{")
    for text, field in shape.parts:
        lines.append(f"        {{SPAN({c_string(text)}), SPAN({c_string(field)})}},")
    lines.extend([
        "    };",
        f"    static const struct response_shape {name} = {{",
        f"        SPAN({c_string(shape.header)}), {name}_parts, {len(shape.parts)},",
        "    };",
    ])


def emit_verification(handler, config):
    lines = [
        f"static void {handler}(void *context, const char *body, size_t length) {{",
        "    static const struct schema_field fields[] = {",
    ]
    for field, kind in config.fields:
        lines.append(f"        {{SPAN({c_string(field)}), SPAN({c_string(kind)})}},")
    lines.append("    };")
    emit_shape(lines, "response", config.response)
    if config.branch:
        predicate, when_true = config.branch
        emit_shape(lines, "when_true", when_true)
        operator = ("==", "!=", "<", "<=", ">", ">=").index(predicate["op"])
        lines.extend([
            "    static const struct conditional_response conditional = {",
            f'        SPAN({c_string(predicate["field"])}), {float(predicate["threshold"]).hex()},',
            f"        {operator}, &when_true,",
            "    };",
        ])
    lines.extend([
        "    static const struct json_validation validation = {",
        f"        SPAN({c_string(config.schema)}), fields, {len(config.fields)}, &response,",
        "#ifdef TINY_JSON_CONDITION",
        "        " + ("&conditional," if config.branch else "0,"),
        "#endif",
        "    };",
        "    tiny_json_verify(context, body, length, &validation);",
        "}",
    ])
    return lines


def emit_static(lines, result):
    header, before, after = result
    if before is None:
        lines.append(f"            write_span(req, SPAN({c_string(header)}));")
    elif after is None:
        lines.append(f"            reply_static(req, SPAN({c_string(header)}), SPAN({c_string(before)}));")
    else:
        lines.append(
            f"            reply_parameter(req, SPAN({c_string(header)}), "
            f"SPAN({c_string(before)}), SPAN({c_string(after)}));"
        )
    lines.append("            return;")


def emit_storage(handler, result):
    directory, _, name = result.path.rpartition("/")
    operation = list(STORE_OPERATIONS.values()).index(result.operation)
    return [
        f"static void {handler}(void *context, const char *body, size_t length) {{",
        "    static const struct store_route route = {",
        f"        {c_string(directory or '.')}, {c_string(name)},",
        f"        {c_string(name + '.lock')}, {c_string(name + '.tmp')},",
        f"        {c_string(result.header)}, {len(result.header)}, {operation},",
        "    };",
        "    tiny_json_store(context, body, length, &route);",
        "}",
    ]


def emit_route_action(lines, handlers, index, method, result):
    if isinstance(result, StoredResponse):
        handler = f"store_route_{index}_{method.lower()}"
        handlers.extend(emit_storage(handler, result))
        if method in BODY_METHODS:
            lines.append(f"            return reply_json(req, {handler});")
        else:
            lines.append(f'            return {handler}(req, "", 0);')
    elif method in BODY_METHODS:
        handler = "tiny_json_echo"
        if result is not None:
            handler = f"verify_route_{index}_{method.lower()}"
            handlers.extend(emit_verification(handler, result))
        lines.append(f"            return reply_json(req, {handler});")
    else:
        emit_static(lines, result)


def emit(routes):
    lines = ["static void route_request(struct request *req) {"]
    handlers = []
    for index, ((parameter, path), methods) in enumerate(sorted(routes.items())):
        matcher = "match_parameter" if parameter else "match_path"
        lines.append(f"    if ({matcher}(req, SPAN({c_string(path)}))) {{")
        if set(methods) == {"GET"}:
            lines.append("        if (!req->get && !req->head) return reply_error(req, 405);")
            emit_route_action(lines, handlers, index, "GET", methods["GET"])
        else:
            allowed = []
            for method in METHODS:
                if method not in methods:
                    continue
                result = methods[method]
                allowed.extend(("GET", "HEAD") if method == "GET" else (method,))
                test = "req->get || req->head" if method == "GET" else f'equals(req->method, SPAN("{method}"))'
                lines.append(f"        if ({test}) {{")
                emit_route_action(lines, handlers, index, method, result)
                lines.append("        }")
            lines.append(f'        return reply_method(req, SPAN("{", ".join(allowed)}"));')
        lines.append("    }")
    lines.extend(["    reply_error(req, 404);", "}"])
    return "\n".join(handlers + lines) + "\n"


def find_lld():
    lld = shutil.which("ld.lld")
    if lld:
        return lld
    if shutil.which("rustc"):
        sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
        candidates = list(Path(sysroot).glob("lib/rustlib/*/bin/gcc-ld/ld.lld"))
        if candidates:
            return str(candidates[0])
    raise ValueError("install ld.lld or set --lld")


def write_layer(rootfs, destination):
    # Normalize metadata to measure the same payload across build hosts.
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name in ("LICENSE", "vectrune-rest"):
            path = rootfs / name
            entry = tarfile.TarInfo(path.name)
            entry.size = path.stat().st_size
            entry.mode = 0o755 if path.name == "vectrune-rest" else 0o644
            with path.open("rb") as content:
                tar.addfile(entry, content)
    compressed = gzip.compress(buffer.getvalue(), compresslevel=9, mtime=0)
    destination.write_bytes(compressed)
    return len(compressed)


def build_json(arch, features, platform, macos_version):
    environment = None
    if macos_version:
        target = f"{arch}-apple-darwin"
        environment = {**os.environ, "MACOSX_DEPLOYMENT_TARGET": macos_version}
    elif platform == "windows":
        target = "x86_64-pc-windows-gnu"
    else:
        target = "x86_64-unknown-linux-musl" if arch == "x86_64" else "aarch64-unknown-none"
    target_dir = JSON_TARGET_DIR / "-".join(features)
    subprocess.run([
        "cargo", "build", "--release", "--locked", "--manifest-path", JSON_CRATE,
        "--target", target, "--target-dir", target_dir, "--features", ",".join(features),
    ], check=True, env=environment)
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target, "--manifest-path", JSON_CRATE,
    ]))
    licenses = [(HERE / "json" / "RUST-LICENSE-MIT").read_bytes()]
    runtime_crates = {"itoa", "memchr", "serde", "serde_core", "serde_json", "zmij"}
    for package in sorted(metadata["packages"], key=lambda package: package["name"]):
        if package["name"] in runtime_crates:
            license_file = Path(package["manifest_path"]).with_name("LICENSE-MIT")
            heading = f'{package["name"]} {package["version"]}\n\n'.encode("ascii")
            licenses.append(heading + license_file.read_bytes())
    return target_dir / target / "release" / "libtiny_rune_json.a", b"\n\n".join(licenses)


def check_source(args):
    check_target(args.target, args.arch)
    sections = parse_source(args.source.read_text(encoding="utf-8"), args.vectrune)
    return compile_routes(sections, args.target)


def build(args):
    routes = check_source(args)
    arch = {"arm64": "aarch64", "amd64": "x86_64"}[args.arch]
    macos_version = None
    compiler = [args.clang]
    platform_flags = [f"--target={arch}-unknown-none-elf", "-fno-pic", "-mgeneral-regs-only"]
    if args.lld and args.target in ("macos", "windows"):
        raise ValueError("--lld applies to Linux and kernel builds")
    if args.target == "macos":
        if sys.platform != "darwin":
            raise ValueError("building for macOS requires a Mac with the Xcode command-line tools")
        macos_version = os.environ.get("MACOSX_DEPLOYMENT_TARGET") or "12.0"
        sdk = subprocess.check_output(["xcrun", "--sdk", "macosx", "--show-sdk-path"], text=True).strip()
        platform_flags = [f"--target={arch}-apple-macosx{macos_version}", "-isysroot", sdk]
    elif args.target == "windows":
        zig = args.zig or shutil.which("zig")
        if not zig:
            raise ValueError("install Zig or set --zig for Windows builds")
        compiler = [zig, "cc"]
        platform_flags = ["-target", "x86_64-windows-gnu"]
    generated = emit(routes)
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    (out / "routes.inc").write_text(generated, encoding="ascii")
    defines = []
    if any(parameter for parameter, _ in routes):
        defines.append("-DTINY_PATH_PARAMETERS")
    if any(isinstance(result, tuple) and result[2] is not None
           for methods in routes.values() for result in methods.values()):
        defines.append("-DTINY_INTERPOLATION")
    if any(set(methods) != {"GET"} for methods in routes.values()):
        defines.append("-DTINY_EXTRA_METHODS")
    results = [result for methods in routes.values() for result in methods.values()]
    features = []
    if any(result is None for result in results):
        features.append("echo")
        defines.append("-DTINY_JSON_ECHO")
    if any(isinstance(result, VerifiedResponse) for result in results):
        features.append("verify")
        defines.append("-DTINY_JSON_VERIFY")
    if any(isinstance(result, VerifiedResponse) and result.branch for result in results):
        features.append("condition")
        defines.append("-DTINY_JSON_CONDITION")
    if any(isinstance(result, StoredResponse) for result in results):
        features.append("storage")
        defines.append("-DTINY_STORE")
    if features:
        defines.append("-DTINY_JSON")
    cc = [
        *compiler, *platform_flags, "-Oz", "-Wall", "-Wextra",
        "-Werror", "-ffreestanding", "-fno-stack-protector", "-fno-unwind-tables",
        "-fno-asynchronous-unwind-tables", "-ffunction-sections",
        "-fdata-sections", *defines, "-I", str(out),
    ]
    backend = "kernel" if args.target == "kernel" else "linux"
    if args.target == "windows":
        sources = ["http.c", "windows.c", "windows-stack.S"]
    elif args.target == "macos":
        sources = ["http.c", "macos.c"]
    else:
        sources = ["http.c", f"{backend}.c", f"{backend}.S"]
    if "storage" in features:
        sources.append("storage_windows.c" if args.target == "windows" else "storage.c")
    if features:
        sources.append("body.c")
        if args.arch == "amd64" and args.target in ("linux", "windows"):
            sources.append("memory.c")
    objects = []
    for source in sources:
        obj = out / (source + ".o")
        subprocess.run([*cc, "-c", HERE / source, "-o", obj], check=True)
        objects.append(obj)
    notice = LICENSE.read_bytes()
    if features:
        library, licenses = build_json(arch, features, args.target, macos_version)
        objects.append(library)
        notice += b"\n\nThird-party licenses for JSON support\n\n" + licenses

    if macos_version:
        binary = out / "vectrune-rest"
        link = [*compiler, *platform_flags, "-Wl,-dead_strip,-x,-S"]
        if args.link_map:
            link.extend(["-Xlinker", "-map", "-Xlinker", out / "link.map"])
    elif args.target == "windows":
        binary = out / "vectrune-rest.exe"
        link = [zig, "lld-link", "/entry:tiny_start", "/subsystem:console",
                "/nodefaultlib", "/opt:ref", "/opt:icf", "/out:" + str(binary)]
        if args.link_map:
            link.append("/lldmap:" + str(out / "link.map"))
        for dll in ("kernel32", "ws2_32"):
            imports = out / f"{dll}.lib"
            subprocess.run([zig, "dlltool", "-m", "i386:x86-64", "-d",
                            HERE / f"windows-{dll}.def", "-l", imports], check=True)
            objects.append(imports)
    else:
        link = [args.lld or find_lld(), "--gc-sections", "--build-id=none", "-s", "-e", "_start"]
        if args.link_map:
            link.extend(["-Map", out / "link.map"])
    if args.target == "kernel":
        binary = out / "vectrune-kernel.elf"
        link.extend(["--nmagic", "-T", HERE / "kernel.ld"])
    elif args.target == "linux":
        rootfs = out / "rootfs"
        rootfs.mkdir(exist_ok=True)
        binary = rootfs / "vectrune-rest"
        # Keep the load segment RX and avoid padding it out to a full page.
        link.extend(["--nmagic", "-T", HERE / ("linux-json.ld" if features else "linux.ld")])
    if args.target != "windows":
        link.extend(["-o", binary])
    subprocess.run([*link, *objects], check=True)
    print(f"{binary.name}: {binary.stat().st_size:,} bytes")
    if args.target == "linux":
        (rootfs / "LICENSE").write_bytes(notice)
        shutil.copyfile(HERE / "Dockerfile", out / "Dockerfile")
        size = write_layer(rootfs, out / "layer.tar.gz")
        print(f"layer.tar.gz: {size:,} bytes (excludes OCI manifest and config)")
    else:
        (out / "LICENSE").write_bytes(notice)


def main():
    checking = sys.argv[1:2] == ["check"]
    if checking:
        parser = argparse.ArgumentParser(
            prog=f"{Path(sys.argv[0]).name} check",
            description="Check a Rune file against the Tiny Rune target profile.",
        )
    else:
        parser = argparse.ArgumentParser(
            description=__doc__,
            epilog="Use check SOURCE to report unsupported features without building.",
        )
        parser.add_argument("--output", "-o", required=True, type=Path)
        parser.add_argument("--clang", default="clang")
        parser.add_argument("--lld")
        parser.add_argument("--zig")
        parser.add_argument("--link-map", action="store_true", help="write a map of linked code")
    parser.add_argument("source", type=Path)
    parser.add_argument("--target", choices=("linux", "macos", "windows", "kernel"), default="linux")
    parser.add_argument("--arch", choices=("arm64", "amd64"))
    parser.add_argument("--vectrune", type=Path, help="host Vectrune binary built from this checkout")
    args = parser.parse_args(sys.argv[2:] if checking else sys.argv[1:])
    if args.arch is None:
        args.arch = "amd64" if args.target == "windows" else "arm64"
    try:
        if checking:
            check_source(args)
            print(supported_message(args.source, args.target, args.arch))
        else:
            build(args)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, diagnostics(args.source, error))


if __name__ == "__main__":
    main()
