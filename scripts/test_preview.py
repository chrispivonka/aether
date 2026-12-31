# SPDX-License-Identifier: MPL-2.0
import subprocess
import sys
import unittest

from pathlib import Path
from unittest.mock import Mock, patch

from check_boundary import verify
from preview import capture, show, show_native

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

    def simulate(self, *, connected=False, changed=False, signing_error=False):
        def receive(command):
            binary, mode, canary, port = command
            self.assertEqual(mode, "--preview")
            self.assertEqual(port, "4567")
            self.assertEqual(binary.name, "AetherBoundary")
            if changed:
                Path(canary).write_bytes(b"changed")
            return b"frame"

        with patch("check_boundary.sys.platform", "darwin"), \
                patch("check_boundary.socket.socket") as sock, \
                patch("check_boundary.subprocess.run") as run:
            listener = sock.return_value.__enter__.return_value
            listener.getsockname.return_value = ("127.0.0.1", 4567)
            if connected:
                listener.accept.return_value = (Mock(), None)
            else:
                listener.accept.side_effect = BlockingIOError
            if signing_error:
                run.side_effect = subprocess.CalledProcessError(1, "codesign")
            result = verify(Path(__file__), capture=receive)
            self.assertEqual([call.args[0][:2] for call in run.call_args_list],
                             [["codesign", "--force"], ["codesign", "--verify"]])
            return result

    def test_signed_preview(self):
        self.assertEqual(self.simulate(), b"frame")

    def test_reject_host_side_violations(self):
        for option in ("changed", "connected"):
            with self.subTest(option=option), self.assertRaises(RuntimeError):
                self.simulate(**{option: True})

    def test_no_retry_after_signing_failure(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.simulate(signing_error=True)

    @patch("preview.subprocess.run")
    def test_native_requires_presentation(self, run):
        for output in (b"", b"AETHER_FRAME_OK", b"AETHER_PREVIEW_PRESENTED\nextra",
                       b"AETHER_PREVIEW_PRESENTED\n" * 2):
            run.return_value.stdout = output
            with self.assertRaises(RuntimeError):
                show_native(b"pixels", True)
        run.return_value.stdout = b"\nAETHER_PREVIEW_PRESENTED\r\n\n"
        show_native(b"pixels", True)
        self.assertEqual(run.call_args.kwargs["input"], b"pixels")
        self.assertEqual(run.call_args.args[0][-2:], ["--offline-frame", "--smoke-test"])

    def test_missing_launcher(self):
        with self.assertRaises(FileNotFoundError):
            capture(["/nonexistent/aether-preview"])


if __name__ == "__main__":
    if sys.argv[1:] == ["--native"]:
        show_native(feed(FRAME), smoke=True)
    elif sys.argv[1:] == ["--window"]:
        show(feed(FRAME), smoke=True)
    else:
        unittest.main()
