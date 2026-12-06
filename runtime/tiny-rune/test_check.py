"""Exercise Tiny Rune's compatibility command with the checkout's host parser."""
from pathlib import Path
import os
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

HERE = Path(__file__).resolve().parent
VECTRUNE = HERE.parents[1] / "target" / "debug" / ("vectrune.exe" if os.name == "nt" else "vectrune")


class TinyRuneCheckTest(unittest.TestCase):
    def run_cli(self, directory, *args):
        return subprocess.run(
            [sys.executable, HERE / "build.py", *args],
            cwd=directory,
            env={**os.environ, "PATH": ""},
            text=True,
            capture_output=True,
            timeout=10,
        )

    def test_check_needs_no_build_tools_and_creates_no_artifacts(self):
        with TemporaryDirectory() as directory:
            result = self.run_cli(directory, "check", HERE / "examples" / "persistent.rune")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("supported by Tiny Rune for linux/arm64", result.stdout)
            self.assertEqual(list(Path(directory).iterdir()), [])

    def test_reports_independent_diagnostics_and_build_agrees(self):
        with TemporaryDirectory() as directory:
            source = Path(directory) / "unsupported.rune"
            source.write_text(
                '@App\ntype = REST\nname = Example\n'
                '@Route/OPTIONS /status\nrun:\n    respond 200 "OK"\n'
                '@Route/GET /status\nrun:\n    log "request"\n    respond 200 "OK"\n'
                '@Route/GET /computed\nrun:\n    respond 200 {result: 1 + 2}\n',
                encoding="utf-8",
            )
            checked = self.run_cli(directory, "check", source)
            output = Path(directory) / "output"
            built = self.run_cli(directory, source, "--output", output)
            public = subprocess.run(
                [VECTRUNE, "tiny", "check", source], cwd=directory,
                text=True, capture_output=True, timeout=10,
            )
            self.assertEqual(checked.returncode, 1)
            self.assertEqual(built.returncode, 1)
            self.assertEqual(public.returncode, 1)
            self.assertEqual(checked.stderr, built.stderr)
            self.assertEqual(checked.stderr, public.stderr)
            self.assertIn("@App: unsupported app settings: name", checked.stderr)
            self.assertIn("OPTIONS /status: unsupported HTTP method OPTIONS", checked.stderr)
            self.assertIn("GET /status: expected one respond step (found log, respond)", checked.stderr)
            self.assertIn("GET /computed: Tiny Rune response field result", checked.stderr)
            self.assertFalse(output.exists())

    def test_kernel_diagnoses_persistence(self):
        with TemporaryDirectory() as directory:
            result = self.run_cli(
                directory, "check", HERE / "examples" / "persistent.rune", "--target", "kernel"
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("json-file persistence requires Linux, macOS, or Windows", result.stderr)

    def test_supports_stateless_kernel(self):
        with TemporaryDirectory() as directory:
            result = self.run_cli(
                directory, "check", HERE / "examples" / "limits.rune", "--target", "kernel"
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("supported by Tiny Rune for kernel/arm64", result.stdout)

    def test_vectrune_command_matches_compiler_from_another_directory(self):
        with TemporaryDirectory() as directory:
            for name, flags in (
                ("health.rune", []),
                ("limits.rune", ["--target", "kernel"]),
                ("persistent.rune", ["--target", "macos"]),
                ("persistent.rune", ["--arch", "amd64"]),
                ("persistent.rune", ["--target", "kernel"]),
                ("health.rune", ["--target", "kernel", "--arch", "amd64"]),
            ):
                with self.subTest(name=name, flags=flags):
                    source = HERE / "examples" / name
                    script = self.run_cli(directory, "check", source, *flags, "--vectrune", VECTRUNE)
                    cli = subprocess.run(
                        [VECTRUNE, "tiny", "check", source, *flags], cwd=directory,
                        text=True, capture_output=True, timeout=10,
                    )
                    self.assertEqual((cli.returncode, cli.stdout, cli.stderr),
                                     (script.returncode, script.stdout, script.stderr))
            self.assertEqual(list(Path(directory).iterdir()), [])


if __name__ == "__main__":
    unittest.main()
