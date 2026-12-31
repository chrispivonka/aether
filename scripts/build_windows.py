# SPDX-License-Identifier: MPL-2.0
"""Build Aether and stage the ANGLE DLLs produced by the same Cargo invocation."""
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def stage(records):
    outputs = set()
    executables = set()
    for record in records:
        if record["reason"] == "build-script-executed":
            if record["package_id"].split("#")[-1].startswith("mozangle@"):
                outputs.add(Path(record["out_dir"]))
        elif record["reason"] == "compiler-artifact" and record.get("executable"):
            if record["target"]["name"] == "aether":
                executables.add(Path(record["executable"]))
    if len(outputs) != 1 or len(executables) != 1:
        raise RuntimeError("Expected one mozangle output and one Aether executable")
    source = outputs.pop()
    destination = executables.pop().parent
    for name in ("libEGL.dll", "libGLESv2.dll"):
        shutil.copy2(source / name, destination / name)
        print(f"Staged {name} beside Aether")


if __name__ == "__main__":
    result = subprocess.run(
        ["cargo", "build", "--locked", "-p", "aether", "--bin", "aether",
         "--message-format=json-render-diagnostics"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True,
    )
    stage(map(json.loads, result.stdout.splitlines()))
