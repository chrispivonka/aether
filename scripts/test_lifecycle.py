# SPDX-License-Identifier: MPL-2.0
"""Exercise native transitions without input automation or accessibility grants."""
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "target" / "debug" / ("aether.exe" if os.name == "nt" else "aether")


def run():
    rejected = [["--profile", "test", "--private"], ["--private=1"]]
    if sys.platform != "linux":
        rejected.append(["--private"])
    for args in rejected:
        result = subprocess.run([APP, *args], cwd=ROOT, timeout=10,
                                capture_output=True, text=True)
        if not result.returncode or "private" not in result.stderr.lower():
            sys.exit("Invalid or unsupported private launch was not rejected")
    if sys.platform == "linux":
        print("CPU ticks per second", os.sysconf("SC_CLK_TCK"))
    for cycle in range(1, 5 if sys.platform == "linux" else 4):
        print(f"Window cycle {cycle}", flush=True)
        private = sys.platform == "linux" and cycle == 4
        args = [APP, "--private"] if private else [APP]
        try:
            result = subprocess.run(
                [*args, "--lifecycle-test"], cwd=ROOT, timeout=60,
                stdout=subprocess.PIPE, text=True,
            )
        except subprocess.TimeoutExpired as error:
            print(error.stdout or b"", file=sys.stderr)
            sys.exit("Window lifecycle timed out")
        print(result.stdout, flush=True)
        if private and "Private window title verified" not in result.stdout:
            sys.exit("Private window did not verify its title")
        if result.returncode or "AETHER_LIFECYCLE_OK" not in result.stdout.splitlines():
            sys.exit(f"Window lifecycle failed ({result.returncode})")


if __name__ == "__main__":
    run()

