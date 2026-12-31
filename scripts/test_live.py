# SPDX-License-Identifier: MPL-2.0
"""Exercise the real confined worker without a display or a clipboard."""
import os
import selectors
import struct
import subprocess
import time

from check_boundary import build_worker, verify


def read_exact(stream, size):
    deadline = time.monotonic() + 25
    data = bytearray()
    with selectors.DefaultSelector() as poll:
        poll.register(stream, selectors.EVENT_READ)
        while len(data) < size:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not poll.select(remaining):
                raise TimeoutError("Live worker stopped responding")
            part = os.read(stream.fileno(), size - len(data))
            if not part:
                raise RuntimeError("Unexpected EOF from live worker")
            data.extend(part)
    return data


def exercise(command, *, pass_fds=()):
    with subprocess.Popen(command, pass_fds=pass_fds, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as worker:
        def request(action=0, width=480, height=200, x=0, y=0):
            worker.stdin.write(struct.pack(">BHHHH", action, width, height, x, y))
            worker.stdin.flush()
            tag = read_exact(worker.stdout, 1)
            if tag == b"I":
                return None
            if tag != b"F":
                raise RuntimeError("Bad response tag")
            return read_exact(worker.stdout, width * height * 4)

        def changed(before, action, **kwargs):
            frame = request(action, **kwargs)
            for _ in range(50):
                if frame is not None and frame != before:
                    return frame
                time.sleep(0.04)
                frame = request()
            raise RuntimeError("Input did not change the rendered page")

        try:
            initial = request(height=320)
            top = request()
            if initial is None or top is None or top == top[:4] * (480 * 200):
                raise RuntimeError("Missing page after resize")
            if not any(request() is None for _ in range(10)):
                raise RuntimeError("Idle page kept sending pixels")
            request(1, x=100, y=90)
            request(2, x=100, y=90)
            down = changed(top, 6)
            changed(down, 3, x=100, y=90)
            worker.stdin.close()
            if worker.wait(timeout=10) or worker.stdout.read(1):
                raise RuntimeError("Worker did not shut down cleanly")
        finally:
            if worker.poll() is None:
                worker.kill()


if __name__ == "__main__":
    verify(build_worker(), capture=exercise, live=True)
