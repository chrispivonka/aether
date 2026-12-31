# SPDX-License-Identifier: MPL-2.0
"""Display the bundled page from the confined desktop test worker."""

import argparse
import os
import platform
import selectors
import subprocess
import sys
import time

from check_boundary import ROOT, build_worker, verify

HEADER = b"AETHER1\n"
SIZE = 480 * 320 * 4


def capture(command, *, pass_fds=(), timeout=110, cancel=None):
    """Accept only one fixed-size RGBA frame, EOF and a successful exit."""
    deadline = time.monotonic() + timeout
    data = bytearray()
    limit = len(HEADER) + SIZE
    with subprocess.Popen(command, pass_fds=pass_fds, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        try:
            with selectors.DefaultSelector() as poll:
                poll.register(child.stdout, selectors.EVENT_READ)
                while True:
                    remaining = deadline - time.monotonic()
                    if cancel is not None and cancel.is_set():
                        raise InterruptedError("Stopped")
                    if remaining <= 0:
                        raise TimeoutError("Preview worker stalled")
                    if not poll.select(min(remaining, 0.1) if cancel is not None else remaining):
                        continue
                    chunk = os.read(child.stdout.fileno(), min(65536, limit + 1 - len(data)))
                    if not chunk:
                        break
                    data.extend(chunk)
                    if len(data) > limit or not HEADER.startswith(data[:len(HEADER)]):
                        raise ValueError("Invalid preview stream")
            while cancel is not None and child.poll() is None:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError("Preview worker failed to exit")
                if cancel.wait(min(0.1, remaining)):
                    raise InterruptedError("Stopped")
            if child.wait(timeout=max(0, deadline - time.monotonic())):
                raise RuntimeError("Confined worker failed. Check scripts/check_boundary.py")
            if len(data) != limit:
                raise ValueError("Incomplete preview frame")
        finally:
            if child.poll() is None:
                child.kill()
    pixels = data[len(HEADER):]
    # Build the PPM header locally. No worker-defined dimensions or image codec.
    rgb = bytearray(480 * 320 * 3)
    for channel in range(3):
        rgb[channel::3] = pixels[channel::4]
    if rgb == rgb[:3] * (480 * 320):
        raise ValueError("Uniform preview frame")
    return b"P6\n480 320\n255\n" + rgb


def show_native(frame, smoke):
    command = ["cargo", "run", "--locked", "-p", "aether", "--", "--offline-frame"]
    if smoke:
        command.append("--smoke-test")
    result = subprocess.run(command, cwd=ROOT, input=frame, check=True,
                            stdout=subprocess.PIPE, timeout=120 if smoke else None)
    if smoke:
        lines = [line for line in result.stdout.splitlines() if line]
        if lines != [b"AETHER_PREVIEW_PRESENTED"]:
            raise RuntimeError(
                f"Expected exactly one native presentation marker, got "
                f"{lines.count(b'AETHER_PREVIEW_PRESENTED')} in {len(lines)} nonempty lines"
            )


def show(frame, smoke):
    import tkinter as tk

    window = tk.Tk()
    window.title("Aether · Offline preview")
    window.resizable(False, False)
    photo = tk.PhotoImage(data=frame, format="PPM")
    tk.Label(window, image=photo, borderwidth=0).pack()
    window.update()
    if smoke:
        if not window.winfo_viewable() or (photo.width(), photo.height()) != (480, 320):
            raise RuntimeError("Preview window failed to map")
        window.destroy()
    else:
        window.mainloop()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--smoke", action="store_true", help="exit after presentation checks")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--live", action="store_true", help="use a persistent confined renderer")
    mode.add_argument("--native", action="store_true", help="present in the Aether desktop binary")
    args = parser.parse_args()
    if (sys.platform, platform.machine()) not in {("linux", "x86_64"), ("darwin", "arm64")}:
        parser.error("Preview requires Linux x86-64 or macOS arm64")
    if args.live:
        from live import run_live
        run_live(args.smoke)
        sys.exit(0)
    frame = verify(build_worker(), capture=capture)
    display = show_native if args.native else show
    display(frame, args.smoke)
