"""Verify Guppie web preview reports setup stages before serving."""
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

from web_output import BINARY, ROOT


def main():
    source = ROOT / "examples/games/guppie/model_gallery/gallery.rune"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    with tempfile.TemporaryDirectory(prefix="guppie-progress-") as directory, \
            (Path(directory) / "stderr").open("w") as stderr:
        with subprocess.Popen(
            [str(BINARY), str(source), "-o", "web", "--port", str(port)],
            stdout=subprocess.DEVNULL, stderr=stderr,
        ) as process:
            try:
                deadline = time.monotonic() + 120
                while time.monotonic() < deadline:
                    text = Path(stderr.name).read_text()
                    assert process.poll() is None, text
                    if "Guppie: Starting browser preview server" in text:
                        try:
                            with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=1) as response:
                                assert response.status == 200
                                assert b"data-guppie-canvas" in response.read()
                            break
                        except (OSError, urllib.error.URLError):
                            pass
                    time.sleep(0.1)
                else:
                    raise AssertionError(f"Web preview did not finish setup: {text}")
                expected = [
                    "Guppie: Loaded",
                    "Guppie: Validating application and scene declarations",
                    "Guppie: Compiling game logic",
                    "Guppie: Compiling 3D assets, scene bindings, and GPU shaders",
                    "Guppie: Preparing browser 3D scene plan",
                    "Guppie: Preparing browser game logic and worker",
                    "Guppie: Packaging browser renderer and assets",
                    "Guppie: Starting browser preview server",
                ]
                positions = [text.index(stage) for stage in expected]
                assert positions == sorted(positions), text
            finally:
                process.terminate()
                process.wait(timeout=10)


if __name__ == "__main__":
    main()
