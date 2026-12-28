"""Run one bounded, offline Servo startup check on a desktop display."""
from pathlib import Path
import os
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
exe = root / "target" / "debug" / ("aether.exe" if os.name == "nt" else "aether")
try:
    result = subprocess.run(
        [exe, "--smoke-test"], cwd=root, timeout=60, capture_output=True, text=True
    )
except subprocess.TimeoutExpired:
    sys.exit("Aether timed out waiting for a loaded page, frame or shutdown")
print(result.stdout)
print(result.stderr, file=sys.stderr)
if result.returncode or "AETHER_FRAME_OK" not in result.stdout.splitlines():
    sys.exit(f"Missing frame confirmation or unsuccessful exit ({result.returncode})")
