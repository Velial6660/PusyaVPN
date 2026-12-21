from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import pusya_helper as helper

ARGS = [value for pair in helper.FIXED.items() for value in pair]


class HelperTests(unittest.TestCase):
    def test_command(self):
        self.assertIn("--access-token-stdin", helper.command(ARGS))
        for args in [ARGS[:-1], ARGS + ["--access-token", "x"],
                     ARGS + ["--sni", "--help"], ARGS * 2, []]:
            with self.assertRaises(ValueError):
                helper.command(args)

    def test_rules(self):
        rules = helper.rules(["192.0.2.1"] * 2)
        self.assertEqual(rules.count("192.0.2.1"), 1)
        self.assertIn("policy drop", rules)
        for ips in [[], ["192.0.2.1; drop"], ["example.com"]]:
            with self.assertRaises(ValueError):
                helper.rules(ips)

    def test_shutdown(self):
        with tempfile.TemporaryDirectory() as tmp:
            core = Path(tmp) / "fake"
            core.write_text("""#!/usr/bin/python3
import signal, sys
assert sys.stdin.readline() == "test-key\\n"
assert "test-key" not in sys.argv
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
print("ready", flush=True)
signal.pause()
""")
            core.chmod(0o700)
            code = """import pusya_helper as h, sys
h.STATE = h.Path(sys.argv[1])
h.CORE = str(h.STATE / 'fake')
sys.exit(h.run(sys.argv[2:]))"""
            for stop in (b"stop\n", b""):
                with subprocess.Popen([sys.executable, "-c", code, tmp, *ARGS],
                                      cwd=Path(__file__).parent, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
                    proc.stdin.write(b"test-key\n")
                    proc.stdin.flush()
                    self.assertEqual(proc.stdout.readline(), b"ready\n")
                    proc.communicate(stop, timeout=4)
                    self.assertEqual(proc.returncode, 0)
