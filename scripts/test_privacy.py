# SPDX-License-Identifier: MPL-2.0
"""Run only on a disposable Linux display. Do not retain syscall traces."""
import os
from pathlib import Path
import subprocess
import tempfile

APP = Path(__file__).resolve().parents[1] / "target/debug/aether"


def run():
    with tempfile.TemporaryDirectory() as temp:
        trace = Path(temp) / "network"
        env = dict(os.environ, XDG_DATA_HOME=temp, XDG_CACHE_HOME=temp,
                   XDG_CONFIG_HOME=temp, TMPDIR=temp)
        result = subprocess.run(
            ["strace", "-qq", "-f", "-s", "0", "-e", "trace=connect,sendto,sendmsg,sendmmsg",
             "-o", str(trace), APP, "--smoke-test"],
            env=env, stdout=subprocess.PIPE, timeout=90, check=True,
        )
        assert b"AETHER_FRAME_OK" in result.stdout
        log = trace.read_bytes()
        assert b"AF_UNIX" in log, "Missing display socket control"
        assert b"AF_INET" not in log, "Unexpected IPv4 or IPv6 destination"
        print("Fresh desktop reached first frame and exited without Internet destinations")

        def policy(action, site):
            return subprocess.run(
                [APP, "--profile", "test", action, site, "https://tracker.test"],
                env=env, capture_output=True, text=True, timeout=10, check=True,
            ).stdout

        site = "https://alpha.test"
        assert "Blocked" in policy("--check-embed", site)
        assert "excepted" in policy("--allow-embed", site)
        assert "excepted" in policy("--check-embed", site)
        assert "Blocked" in policy("--check-embed", "https://beta.test")
        assert "Blocked" in policy("--revoke-embed", site)
        assert "Blocked" in policy("--check-embed", site)
        print("Exact-origin exception and revocation verified")


if __name__ == "__main__":
    run()
