"""Exercise the service selector in a private fake root without device writes."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class SelectorTest(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.base = Path(root.name)
        self.bin = self.base / "bin"
        self.bin.mkdir()
        for path in ["etc/init.d", "var/run/mudi-slint", "usr/bin",
                     "sys/class/backlight/soc:backlight", "sys/class/graphics/fb0"]:
            (self.base / path).mkdir(parents=True, exist_ok=True)
        self.level = self.base / "sys/class/backlight/soc:backlight/brightness"
        self.level.write_text("77\n")
        self.script = self.base / "selector"
        script = Path("package/mudi-slint-mode").read_text()
        for prefix in ["/var/", "/etc/", "/sys/", "/usr/"]:
            script = script.replace(prefix, str(self.base) + prefix)
        self.script.write_text(script)
        self.executable("bin/sleep", "exit 0")
        self.executable("usr/bin/mudi-slint", 'test "$1" = --check')
        for service in ["mudi-slint", "citydash", "gl_screen", "homebutton"]:
            self.executable("etc/init.d/" + service, """
name=${0##*/}
case "$1" in
  start)
    if [ "$name" = mudi-slint ] && [ -f citydash.stopping ]; then exit 1; fi
    touch "$name.running"
    if [ "$name" = mudi-slint ] && [ -z "${FAIL:-}" ]; then
        echo ready > var/run/mudi-slint/ready
    fi ;;
  stop)
    rm -f "$name.running"
    if [ "$name" = citydash ]; then touch "$name.stopping"; fi ;;
  running)
    if [ -f "$name.stopping" ]; then rm -f "$name.stopping"; exit 0; fi
    test -f "$name.running" ;;
  enable) touch "$name.enabled" ;;
  disable) rm -f "$name.enabled" ;;
  enabled) test -f "$name.$1" ;;
  *) exit 1 ;;
esac""")

    def executable(self, path, body):
        exe = self.base / path
        exe.write_text("#!/bin/sh\n" + body + "\n")
        exe.chmod(0o700)

    def invoke(self, arg, fail=False):
        env = dict(os.environ, PATH=str(self.bin) + os.pathsep + os.environ["PATH"],
                   FAIL="yes" if fail else "")
        return subprocess.run(["sh", self.script, arg], cwd=self.base, env=env,
                              capture_output=True, timeout=5).returncode

    def current(self):
        return {f.name for f in self.base.iterdir() if f.suffix in [".enabled", ".running"]}

    def seed(self, services):
        for name in services:
            (self.base / name).touch()

    def test_start_restore(self):
        initial = {"homebutton.enabled", "homebutton.running", "citydash.enabled", "citydash.running"}
        self.seed(initial)
        self.assertEqual(self.invoke("enable"), 0)
        self.assertEqual(self.current(), {"mudi-slint.enabled", "mudi-slint.running"})
        self.assertNotEqual(self.invoke("enable"), 0)
        self.assertEqual(self.invoke("restore"), 0)
        self.assertEqual(self.current(), initial)
        self.assertEqual(self.level.read_text().strip(), "77")

    def test_trial_keeps_startup_policy(self):
        initial = {"gl_screen.running", "gl_screen.enabled", "homebutton.running"}
        self.seed(initial)
        self.assertEqual(self.invoke("try"), 0)
        self.assertEqual(self.current(), initial)
        self.assertFalse((self.base / "var/run/mudi-slint.trial").exists())

    def test_missing_first_frame(self):
        initial = {"gl_screen.running", "gl_screen.enabled"}
        self.seed(initial)
        self.assertNotEqual(self.invoke("enable", fail=True), 0)
        self.assertEqual(self.current(), initial)


if __name__ == "__main__":
    unittest.main()
