#!/usr/bin/env python3
"""Verify that unused Tiny Rune capabilities are left out of the executable."""
import argparse
from pathlib import Path
import platform
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ELF_TARGETS = (("linux", "amd64"), ("linux", "arm64"), ("kernel", "arm64"))


def macos_size(link_map):
    # Measure file-backed sections. Mach-O pads segments to pages and signs the
    # executable, so changing a small function can leave the file size unchanged.
    sections = link_map.split("# Sections:\n", 1)[1].split("# Symbols:\n", 1)[0]
    return sum(int(size, 16) for address, size, _, name in
               (line.split() for line in sections.splitlines() if line.startswith("0x"))
               if not name.startswith("__bss") and name != "__common")


def windows_size(binary):
    # PE rounds sections on disk and includes zero-filled arena space in the
    # virtual size of .data. Count the file-backed contents before padding.
    image = binary.read_bytes()
    pe, = struct.unpack_from("<I", image, 0x3c)
    count, = struct.unpack_from("<H", image, pe + 6)
    optional_size, = struct.unpack_from("<H", image, pe + 20)
    sections = pe + 24 + optional_size
    total = 0
    for index in range(count):
        virtual_size, _, raw_size = struct.unpack_from("<III", image, sections + 40 * index + 8)
        total += min(virtual_size, raw_size)
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--windows-only", action="store_true", help="check only the Windows amd64 build")
    mode.add_argument("--macos-only", action="store_true", help="check only a macOS build on this host")
    parser.add_argument("--macos-arch", choices=("arm64", "amd64"), help="macOS architecture to check")
    parser.add_argument("--zig", help="Zig executable for Windows builds")
    args = parser.parse_args()
    if sys.platform != "darwin" and (args.macos_only or args.macos_arch):
        parser.error("macOS size checks require a Mac with the Xcode command-line tools")
    targets = [] if args.macos_only or args.windows_only or sys.platform == "win32" else list(ELF_TARGETS)
    if sys.platform == "darwin" and not args.windows_only:
        arch = args.macos_arch or ("arm64" if platform.machine() == "arm64" else "amd64")
        targets.append(("macos", arch))
    if args.windows_only or sys.platform == "win32":
        targets.append(("windows", "amd64"))
    interpolated = (HERE / "examples" / "greeting.rune").read_text(encoding="utf-8")
    parameter = interpolated.replace("{path.params.name}", "Ada")
    literal = parameter.replace("/hello/{name}", "/hello/Ada")
    echo = (HERE / "examples" / "echo.rune").read_text(encoding="utf-8")
    get_echo = echo.replace("@Route/POST", "@Route/GET").replace(
        "    data = parse-json\n    respond 200 data", '    respond 200 "null"'
    )
    orders = (HERE / "examples" / "orders.rune").read_text(encoding="utf-8")
    echo_orders = orders.replace(
        "    verify body as Order into order\n    respond 201 {id: order.id, item: order.item}",
        "    data = parse-json\n    respond 200 data",
    )
    limits = (HERE / "examples" / "limits.rune").read_text(encoding="utf-8")
    plain_limits = limits.split("    if ", 1)[0] + "    " + limits.split("    else:\n        ", 1)[1]
    crud = (HERE / "examples" / "crud.rune").read_text(encoding="utf-8")
    persistent = (HERE / "examples" / "persistent.rune").read_text(encoding="utf-8")
    declaration = persistent.split("@DataSource/", 1)[1].split("@Route/", 1)[0]
    unused_storage = crud + "\n@DataSource/" + declaration
    variants = {
        "literal": literal, "parameter": parameter, "interpolation": interpolated,
        "get-echo": get_echo, "post-echo": echo,
        "echo-orders": echo_orders, "verify-orders": orders,
        "plain-limits": plain_limits, "branch-limits": limits,
        "crud": crud, "unused-storage": unused_storage, "persistent": persistent,
    }

    with TemporaryDirectory(prefix="tiny-rune-sizes-") as directory:
        root = Path(directory)
        for name, source in variants.items():
            (root / f"{name}.rune").write_text(source, encoding="utf-8")
        for target, arch in targets:
            sizes = {}
            file_sizes = {}
            for name in variants:
                if target == "kernel" and name == "persistent":
                    continue
                zig_flags = ["--zig", args.zig] if target == "windows" and args.zig else []
                output = root / f"{target}-{arch}-{name}"
                subprocess.run(
                    [
                        sys.executable, HERE / "build.py", root / f"{name}.rune",
                        "--target", target, "--arch", arch, "--output", output, "--link-map", *zig_flags,
                    ],
                    check=True,
                    stdout=subprocess.DEVNULL,
                )
                binary = output / {"kernel": "vectrune-kernel.elf", "linux": "rootfs/vectrune-rest",
                                   "macos": "vectrune-rest", "windows": "vectrune-rest.exe"}[target]
                file_sizes[name] = binary.stat().st_size
                link_map = (output / "link.map").read_text(encoding="utf-8", errors="replace")
                if target == "macos":
                    sizes[name] = macos_size(link_map)
                elif target == "windows":
                    sizes[name] = windows_size(binary)
                else:
                    sizes[name] = file_sizes[name]
                link_map = link_map.split("# Dead Stripped Symbols:", 1)[0]
                has_verify = name in ("verify-orders", "plain-limits", "branch-limits", "crud", "unused-storage")
                has_echo = name in ("post-echo", "echo-orders", "crud", "unused-storage")
                has_storage = name == "persistent"
                expected = {
                    "tiny_read_body": has_echo or has_verify or has_storage,
                    ("tiny_rune_json-" if target == "windows" else "libtiny_rune_json.a("): has_echo or has_verify or has_storage,
                    "tiny_json_echo": has_echo,
                    "tiny_json_verify": has_verify,
                    "schema_validation": has_verify,
                    "tiny_condition_matches": name == "branch-limits",
                    "tiny_json_store": has_storage,
                    "tiny_store_replace": has_storage,
                    "tiny_linux_syscall": has_storage and target == "linux",
                    ("storage_windows.c.o" if target == "windows" else "storage.c.o"): has_storage,
                    "rune_parser::": False,
                    "object_syntax::": False,
                }
                for member, included in expected.items():
                    if (member in link_map) != included:
                        raise SystemExit(f"{target}/{arch} {name}: unexpected link result for {member}")
            if target in ("macos", "windows"):
                print(f"{target}/{arch}: comparisons use file-backed sections before executable padding")
            print(f"{target}/{arch}: {sizes['literal']} < {sizes['parameter']} < {sizes['interpolation']} bytes")
            if not sizes["literal"] < sizes["parameter"] < sizes["interpolation"]:
                raise SystemExit(f"{target}/{arch}: expected literal < parameter < interpolation")
            print(f"{target}/{arch}: GET {sizes['get-echo']} < POST echo {sizes['post-echo']} bytes")
            if not sizes["get-echo"] < sizes["post-echo"]:
                raise SystemExit(f"{target}/{arch}: expected the GET-only binary to be smaller")
            print(f"{target}/{arch}: echo {sizes['echo-orders']} < verify {sizes['verify-orders']} bytes")
            if not sizes["echo-orders"] < sizes["verify-orders"]:
                raise SystemExit(f"{target}/{arch}: expected the echo-only binary to be smaller")
            print(f"{target}/{arch}: unconditional {sizes['plain-limits']} < if/else {sizes['branch-limits']} bytes")
            if not sizes["plain-limits"] < sizes["branch-limits"]:
                raise SystemExit(f"{target}/{arch}: expected the unconditional binary to be smaller")
            if sizes["crud"] != sizes["unused-storage"]:
                raise SystemExit(f"{target}/{arch}: unused datasource changed the executable size")
            if "persistent" in sizes:
                print(f"{target}/{arch}: stateless CRUD {sizes['crud']} < persistent CRUD {sizes['persistent']} bytes")
                if not sizes["crud"] < sizes["persistent"]:
                    raise SystemExit(f"{target}/{arch}: expected the stateless CRUD binary to be smaller")
            if target in ("macos", "windows"):
                print(f"{target}/{arch}: executable files, GET {file_sizes['get-echo']}, "
                      f"POST {file_sizes['post-echo']}, stateless CRUD {file_sizes['crud']}, persistent CRUD {file_sizes['persistent']} bytes")


if __name__ == "__main__":
    main()
