"""Check release path handling without a router or a cross compiler."""
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import build_paths


class BuildPathsTest(unittest.TestCase):
    def test_nested_directories_and_encoded_flags_with_spaces(self):
        home = Path.cwd() / "test home"
        cargo = home / "custom registry"
        with patch.dict(os.environ, {
            "HOME": str(home),
            "CARGO_HOME": str(cargo),
            "CARGO_ENCODED_RUSTFLAGS": "-C\x1flink-arg=with space",
        }, clear=True):
            args = build_paths.rustflags().split("\x1f")
            self.assertEqual(args[:2], ["-C", "link-arg=with space"])
            self.assertLess(args.index(f"--remap-path-prefix={home}=home"),
                            args.index(f"--remap-path-prefix={cargo}=cargo"))

    def test_target_flags_are_preserved_unless_overridden(self):
        with patch.dict(os.environ, {
            "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS":
                "-C linker-flavor=ld.lld -C link-self-contained=yes",
        }, clear=True):
            self.assertEqual(build_paths.rustflags().split("\x1f")[:4],
                             ["-C", "linker-flavor=ld.lld", "-C", "link-self-contained=yes"])
            os.environ["RUSTFLAGS"] = "--cfg custom"
            self.assertEqual(build_paths.rustflags().split("\x1f")[:2], ["--cfg", "custom"])
            self.assertNotIn("linker-flavor", build_paths.rustflags())

    def test_rejects_local_paths_without_echoing_them(self):
        path = os.fsencode(Path.cwd() / "sensitive" / "src" / "main.rs")
        for name in ("usr/bin/mudi-slint", "control", "prerm"):
            with self.subTest(name=name), self.assertRaises(SystemExit) as error:
                build_paths.check_paths({name: (b"\x00" + path + b"\x00", 0o755)})
            self.assertNotIn("sensitive", str(error.exception))

    def test_accepts_remapped_and_router_paths(self):
        build_paths.check_paths({
            "usr/bin/mudi-slint": (b"cargo/registry/src/lib.rs\x00/etc/gl_screen", 0o755),
            "control": (b"Package: mudi-slint\n", 0o644),
        })


if __name__ == "__main__":
    unittest.main()
