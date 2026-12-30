# SPDX-License-Identifier: MPL-2.0
"""Check the native host against a synthetic pixel stream on a test display."""
import struct
import subprocess
import unittest

from check_boundary import ROOT
from test_live import read_exact

HOST = ROOT / "target/debug/aether"
MARKER = b"AETHER_LIVE_PRESENTED"


class LiveHostTests(unittest.TestCase):
    def setUp(self):
        self.host = subprocess.Popen(
            [HOST, "--live-frame", "--smoke-test"], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=ROOT,
        )
        self.addCleanup(self.close_host)
        self.initial = self.request()

    def close_host(self):
        if self.host.poll() is None:
            self.host.kill()
        self.host.wait(timeout=10)
        for stream in (self.host.stdin, self.host.stdout, self.host.stderr):
            stream.close()

    def request(self):
        packet = read_exact(self.host.stdout, 9)
        action, width, height, x, y = struct.unpack(">BHHHH", packet)
        self.assertEqual((action, x, y), (0, 0, 0))
        self.assertTrue(1 <= width <= 1920 and 1 <= height <= 1200)
        return width, height

    def test_rejects_invalid_tag(self):
        self.reject(b"X")

    def test_rejects_idle_before_first_frame(self):
        self.reject(b"I")

    def test_rejects_incomplete_pixels(self):
        self.reject(b"F" + b"\x00" * 3)

    def reject(self, data):
        _, diagnostics = self.host.communicate(input=data, timeout=10)
        self.assertEqual(self.host.returncode, 1)
        self.assertIn(b"Live worker failed", diagnostics)
        self.assertNotIn(MARKER, diagnostics)

    def test_present_after_resize(self):
        def send_frame(size):
            w, h = size
            # Alternate dark and light rows with no external image decoder.
            rows = b"\x10\x18\x30\xff" * w + b"\xaa\xbb\xcc\xff" * w
            self.host.stdin.write(b"F" + (rows * ((h + 1) // 2))[:w * h * 4])
            self.host.stdin.flush()

        send_frame(self.initial)
        for _ in range(100):
            size = self.request()
            if size != self.initial:
                break
            self.host.stdin.write(b"I")
            self.host.stdin.flush()
        self.assertNotEqual(size, self.initial)
        send_frame(size)
        self.assertEqual(self.host.wait(timeout=10), 0)
        self.assertIn(MARKER, self.host.stderr.read().splitlines())


if __name__ == "__main__":
    unittest.main()
