# SPDX-License-Identifier: MPL-2.0
"""Exercise native transitions without input automation or accessibility grants."""
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "target" / "debug" / ("aether.exe" if os.name == "nt" else "aether")


def run():
    if sys.platform == "linux":
        print("CPU ticks per second", os.sysconf("SC_CLK_TCK"))
    for cycle in range(1, 4):
        print(f"Window cycle {cycle}", flush=True)
        try:
            result = subprocess.run(
                [APP, "--lifecycle-test"], cwd=ROOT, timeout=60,
                stdout=subprocess.PIPE, text=True,
            )
        except subprocess.TimeoutExpired as error:
            print(error.stdout or b"", file=sys.stderr)
            sys.exit("Window lifecycle timed out")
        print(result.stdout, flush=True)
        if result.returncode or "AETHER_LIFECYCLE_OK" not in result.stdout.splitlines():
            sys.exit(f"Window lifecycle failed ({result.returncode})")


if __name__ == "__main__":
    run()

