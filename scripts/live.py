# SPDX-License-Identifier: MPL-2.0
"""Connect the trusted native host to a confined, persistent Servo worker."""

import json
import subprocess
from pathlib import Path

from check_boundary import ROOT, build_worker, verify


def build_host():
    result = subprocess.run(
        ["cargo", "build", "--locked", "-p", "aether", "--bin", "aether",
         "--message-format=json-render-diagnostics"],
        cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE,
    )
    paths = [record["executable"] for record in map(json.loads, result.stdout.splitlines())
             if record.get("reason") == "compiler-artifact"
             and record["target"]["name"] == "aether" and record.get("executable")]
    if len(paths) != 1:
        raise RuntimeError("Expected one Aether desktop executable")
    return Path(paths[0])


def connect(command, host, smoke, *, pass_fds=()):
    # Only these two pipes connect the processes. The worker cannot supply
    # host flags, diagnostics or the smoke marker.
    with subprocess.Popen(command, pass_fds=pass_fds, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as worker:
        try:
            args = [host, "--live-frame"]
            if smoke:
                args.append("--smoke-test")
            with subprocess.Popen(args, stdin=worker.stdout, stdout=worker.stdin,
                                  stderr=subprocess.PIPE if smoke else None) as window:
                worker.stdout.close()
                worker.stdin.close()
                try:
                    _, diagnostics = window.communicate(timeout=75 if smoke else None)
                finally:
                    if window.poll() is None:
                        window.kill()
                if window.returncode:
                    raise RuntimeError("Live desktop host failed")
                if smoke and b"AETHER_LIVE_PRESENTED" not in diagnostics.splitlines():
                    raise RuntimeError("No presentation after resize")
            if worker.wait(timeout=10):
                raise RuntimeError("Live worker failed")
        finally:
            if worker.poll() is None:
                worker.kill()


def run_live(smoke):
    host = build_host()

    def start(command, **kwargs):
        connect(command, host, smoke, **kwargs)

    verify(build_worker(), capture=start, live=True)
