"""Exercise the service selector in a private fake root without device writes."""
import fcntl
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
        self.executable("bin/jsonfilter", 'exit 1')
        self.executable("usr/bin/mudi-slint", """
case "$1" in
    --check|--check-display) exit 0 ;;
    --wait-stock)
        if [ ! -f gl_screen.running ] || [ -f mudi-slint.running ]; then touch collision; fi
        echo dots >> previews
        test ! -f fail-preview ;;
    --transition)
        if [ -f gl_screen.running ] || [ -f mudi-slint.running ]; then touch collision; fi
        echo "$2" >> previews
        test ! -f fail-preview ;;
    *) exit 1 ;;
esac""")
        self.executable("bin/flock", """exec python3 -c 'import fcntl,sys
fcntl.flock(int(sys.argv[1]),fcntl.LOCK_EX|fcntl.LOCK_NB)' "$2" """)
        self.executable("bin/ubus", 'test "$3" = wait_for && test "$4" = gl_screen && test -f gl_screen.running && test ! -f fail-stock')
        for service in ["mudi-slint", "mudi-slint-keys", "citydash", "gl_screen", "homebutton"]:
            self.executable("etc/init.d/" + service, """
name=${0##*/}
case "$1" in
  start)
    if [ "$name" = mudi-slint ]; then
        if [ -f citydash.stopping ] || [ -f gl_screen.running ] || [ -f gl_screen.stopping ]; then
            touch collision
            exit 1
        fi
        rm -f var/run/mudi-slint/ready
    elif [ "$name" = gl_screen ] && [ -f mudi-slint.running ]; then
        touch collision
        exit 1
    fi
    touch "$name.running"
    if [ "$name" = mudi-slint ] && [ -z "${FAIL:-}" ]; then
        echo ready > var/run/mudi-slint/ready
    fi ;;
  stop)
    rm -f "$name.running"
    if [ "$name" = citydash ] || [ "$name" = gl_screen ]; then touch "$name.stopping"; fi
    if [ "$name" = mudi-slint ]; then rm -f var/run/mudi-slint/ready; fi ;;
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

    def active(self, name):
        self.assertFalse((self.base / "collision").exists())
        return {name+".enabled", name+".running",
                "mudi-slint-keys.running", "mudi-slint-keys.enabled"}

    def test_switch_round_trip_preserves_original_and_boot_policy(self):
        initial = {"gl_screen.running", "gl_screen.enabled"}
        self.seed(initial)
        self.assertEqual(self.invoke("enable"), 0)
        state = self.base / "etc/mudi-slint.previous"
        snapshot = state.read_bytes()
        self.level.write_text("0")
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("gl_screen"))
        self.assertEqual(self.level.read_text().strip(), "77")
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))
        self.assertEqual(state.read_bytes(), snapshot)
        self.assertEqual((self.base / "previews").read_text().splitlines(), ["gl_screen", "dots", "mudi-slint"])
        self.assertEqual(self.invoke("restore"), 0)
        self.assertEqual(self.current(), initial)

    def test_stock_request_is_one_way_and_allows_button_return(self):
        self.seed({"gl_screen.running", "gl_screen.enabled"})
        self.assertNotEqual(self.invoke("stock"), 0)
        self.assertEqual(self.invoke("enable"), 0)
        state = self.base / "etc/mudi-slint.previous"
        snapshot = state.read_bytes()
        for _ in range(2):
            self.assertEqual(self.invoke("stock"), 0)
            self.assertEqual(self.current(), self.active("gl_screen"))
        self.assertEqual((self.base / "previews").read_text().splitlines(), ["gl_screen", "dots"])
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))
        self.assertEqual(state.read_bytes(), snapshot)

    def test_missing_transition_frame_is_nonfatal(self):
        self.seed({"gl_screen.running", "gl_screen.enabled", "fail-preview"})
        self.assertEqual(self.invoke("enable"), 0)
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("gl_screen"))
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))

    def test_restore_from_stock_preserves_legacy_configuration(self):
        initial = {"citydash.running", "citydash.enabled", "homebutton.running"}
        self.seed(initial)
        for step in ["enable", "toggle", "restore"]:
            self.assertEqual(self.invoke(step), 0)
        self.assertEqual(self.current(), initial)

    def test_failed_handoffs_retain_last_working_display(self):
        self.seed({"gl_screen.enabled", "gl_screen.running"})
        self.assertEqual(self.invoke("enable"), 0)
        bad = self.base / "fail-stock"
        bad.touch()
        self.assertNotEqual(self.invoke("stock"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))
        bad.unlink()
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertNotEqual(self.invoke("toggle", fail=True), 0)
        self.assertEqual(self.current(), self.active("gl_screen"))
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))

    def test_switch_requires_permanent_activation_and_exclusive_lock(self):
        initial = {"gl_screen.enabled", "gl_screen.running"}
        self.seed(initial)
        self.assertNotEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), initial)
        self.assertEqual(self.invoke("enable"), 0)
        with (self.base / "var/run/mudi-slint-mode.lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.assertNotEqual(self.invoke("toggle"), 0)
            self.assertNotEqual(self.invoke("stock"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))
        self.assertEqual(self.invoke("toggle"), 0)
        self.assertEqual(self.current(), self.active("gl_screen"))

    def test_crash_restores_original_services_and_disables_key_listener(self):
        initial = {"gl_screen.enabled", "gl_screen.running"}
        self.seed(initial)
        self.assertEqual(self.invoke("enable"), 0)
        (self.base / "mudi-slint.running").unlink()
        self.assertEqual(self.invoke("recover"), 0)
        self.assertEqual(self.current(), initial)

    def test_start_restore(self):
        initial = {"homebutton.enabled", "homebutton.running", "citydash.enabled", "citydash.running"}
        self.seed(initial)
        self.assertEqual(self.invoke("enable"), 0)
        self.assertEqual(self.current(), self.active("mudi-slint"))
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
