# SPDX-License-Identifier: MPL-2.0
import subprocess
import sys
import unittest

from preview import capture, show

FRAME = r"import sys; sys.stdout.buffer.write(b'AETHER1\n'+bytes(range(256))*2400)"


def feed(code, timeout=3):
    return capture([sys.executable, "-c", code], timeout=timeout)


class PreviewTests(unittest.TestCase):
    def test_fixed_rgb(self):
        expected = bytes(i for i in range(256) if i % 4 != 3)
        self.assertEqual(feed(FRAME), b"P6\n480 320\n255\n" + expected * 2400)

    def test_invalid_stream(self):
        for code in ["pass", "print('AETHER1')", FRAME.replace("AETHER1", "AETHER2"),
                     FRAME + "; print('extra')", FRAME.replace("bytes(range(256))", "bytes(256)")]:
            with self.subTest(code=code), self.assertRaises(ValueError):
                feed(code)

    def test_bad_exit_after_frame(self):
        with self.assertRaises(RuntimeError):
            feed(FRAME + "; sys.exit(2)")

    def test_stalled_worker(self):
        for prefix in ["", FRAME + "; sys.stdout.close(); "]:
            with self.assertRaises((TimeoutError, subprocess.TimeoutExpired)):
                feed(prefix + "import time; time.sleep(10)", timeout=0.3)

    def test_missing_launcher(self):
        with self.assertRaises(FileNotFoundError):
            capture(["/nonexistent/aether-preview"])


if __name__ == "__main__":
    if sys.argv[1:] == ["--window"]:
        show(feed(FRAME), smoke=True)
    else:
        unittest.main()
