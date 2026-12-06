"""Build Tiny Rune artifacts through the Vectrune CLI through the supported toolchains."""
from pathlib import Path
import os
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest

HERE = Path(__file__).resolve().parent
VECTRUNE = HERE.parents[1] / "target" / "debug" / ("vectrune.exe" if os.name == "nt" else "vectrune")


class TinyRuneBuildTest(unittest.TestCase):
    def run_tiny(self, directory, *args):
        return subprocess.run(
            [VECTRUNE, "tiny", *args], cwd=directory,
            capture_output=True, text=True, timeout=60,
        )

    def check_elf(self, filename, machine):
        header = filename.read_bytes()[:20]
        self.assertEqual(header[:6], b"\x7fELF\x02\x01")
        self.assertEqual(int.from_bytes(header[18:20], "little"), machine)

    def test_native_cpu_build_from_another_directory(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "sample app.rune"
            source.write_bytes((HERE / "examples" / "health.rune").read_bytes())
            checked = self.run_tiny(root, "check", source.name, "--arch", "native")
            self.assertEqual(checked.returncode, 0, checked.stderr)
            arch = checked.stdout.strip().rsplit("/", 1)[-1]
            machine = {"arm64": 183, "amd64": 62}[arch]
            result = self.run_tiny(root, "build", source.name, "--arch", "native")
            self.assertEqual(result.returncode, 0, result.stderr)
            output = root / "target" / "tiny-rune" / f"sample app-linux-{arch}"
            binary = output / "rootfs" / "vectrune-rest"
            self.check_elf(binary, machine)
            self.assertTrue((output / "Dockerfile").is_file())
            self.assertTrue((output / "layer.tar.gz").is_file())
            self.assertIn(str(binary), result.stdout)

    def test_kernel_with_custom_output_and_link_map(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = HERE / "examples" / "health.rune"
            output = root / "kernel output"
            result = self.run_tiny(root, "build", source, "--target", "kernel",
                                   "--arch", "arm64", "-o", output, "--link-map")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.check_elf(output / "vectrune-kernel.elf", 183)
            self.assertTrue((output / "link.map").is_file())
            self.assertFalse((output / "Dockerfile").exists())

    @unittest.skipUnless(shutil.which("zig"), "Windows builds require Zig on PATH")
    def test_windows_build_defaults_to_amd64_and_writes_pe(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source = HERE / "examples" / "health.rune"
            checked = self.run_tiny(root, "check", source, "--target", "windows")
            self.assertEqual(checked.returncode, 0, checked.stderr)
            self.assertIn("windows/amd64", checked.stdout)
            result = self.run_tiny(root, "build", source, "--target", "windows", "--link-map")
            self.assertEqual(result.returncode, 0, result.stderr)
            output = root / "target" / "tiny-rune" / "health-windows-amd64"
            binary = output / "vectrune-rest.exe"
            header = binary.read_bytes()
            self.assertEqual(header[:2], b"MZ")
            pe = int.from_bytes(header[60:64], "little")
            self.assertEqual(header[pe:pe + 6], b"PE\0\0\x64\x86")
            self.assertTrue((output / "link.map").is_file())
            self.assertTrue((output / "LICENSE").is_file())
            self.assertIn(str(binary), result.stdout)

    def test_invalid_target_and_unsupported_source_match_check(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            cases = [
                ("health.rune", "--target", "kernel", "--arch", "amd64"),
                ("persistent.rune", "--target", "kernel"),
                ("health.rune", "--target", "windows", "--arch", "arm64"),
            ]
            for name, *flags in cases:
                with self.subTest(name=name):
                    source = HERE / "examples" / name
                    checked = self.run_tiny(root, "check", source, *flags)
                    built = self.run_tiny(root, "build", source, *flags, "-o", "output")
                    self.assertEqual((checked.returncode, checked.stderr), (1, built.stderr))
                    self.assertEqual(built.returncode, 1)
                    self.assertFalse((root / "output").exists())


if __name__ == "__main__":
    unittest.main()
