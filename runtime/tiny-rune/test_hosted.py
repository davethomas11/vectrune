"""Run Tiny Rune's HTTP parity suite against native macOS and Windows executables."""
import argparse
from contextlib import contextmanager
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

HERE = Path(__file__).resolve().parent
VECTRUNE = HERE.parents[1] / "target" / "debug" / ("vectrune.exe" if os.name == "nt" else "vectrune")


@contextmanager
def running(binary, arguments, directory):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    environment = {**os.environ, "VECTRUNE_PORT": str(port)}
    process = subprocess.Popen([binary, *arguments], cwd=directory, env=environment,
                               stdout=subprocess.DEVNULL)
    try:
        for _ in range(200):
            if process.poll() is not None:
                raise RuntimeError(f"{binary} exited with {process.returncode}")
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                    break
            except OSError:
                time.sleep(0.05)
        else:
            raise RuntimeError(f"{binary} did not listen on port {port}")
        yield port
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def compare(binary, source, directory, *flags):
    with running(VECTRUNE, [source], source.parent) as reference:
        with running(binary, [], directory) as tiny:
            subprocess.run([
                sys.executable, HERE / "smoke.py", str(tiny),
                "--reference-port", str(reference), *flags,
            ], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=("arm64", "amd64", "native"), default="native")
    parser.add_argument("--target", choices=("macos", "windows"),
                        default="windows" if os.name == "nt" else "macos")
    parser.add_argument("--zig", help="Zig executable for Windows builds")
    args = parser.parse_args()
    if sys.platform != {"macos": "darwin", "windows": "win32"}[args.target]:
        parser.error(f"{args.target} parity requires running this script on {args.target}")
    tool_flags = ["--zig", args.zig] if args.zig else []
    name_on_disk = "vectrune-rest.exe" if args.target == "windows" else "vectrune-rest"

    profiles = {
        "health": ["--health-only"], "greeting": [], "echo": ["--echo"],
        "orders": ["--orders"], "limits": ["--limits"], "crud": ["--crud"],
        "persistent": None,
    }
    with TemporaryDirectory(prefix=f"tiny-rune-{args.target}-") as directory:
        root = Path(directory)
        for name, flags in profiles.items():
            native = root / name / "native"
            tiny = root / name / "tiny"
            (native / "data").mkdir(parents=True)
            (tiny / "data").mkdir(parents=True)
            source = Path(shutil.copyfile(HERE / "examples" / f"{name}.rune", native / "app.rune"))
            output = tiny / "build"
            subprocess.run([VECTRUNE, "tiny", "build", source, "--target", args.target,
                            "--arch", args.arch, "-o", output, *tool_flags], check=True, stdout=subprocess.DEVNULL)
            print(f"{args.target}/{args.arch} {name}", flush=True)
            binary = output / name_on_disk
            if flags is not None:
                compare(binary, source, tiny, *flags)
            else:
                for phase in ("write", "delete", "empty"):
                    compare(binary, source, tiny, "--storage", phase)
                    files = [host / "data" / "item.json" for host in (native, tiny)]
                    if phase == "write":
                        assert files[0].read_bytes() == files[1].read_bytes()
                    else:
                        assert all(not file.exists() for file in files)


if __name__ == "__main__":
    main()
