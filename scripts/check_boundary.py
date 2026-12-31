"""Verify OS containment of the offline Servo test process. No production switches."""

import argparse
import errno
import os
import json
import platform
import plistlib
import shutil
import socket
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def build_worker():
    result = subprocess.run(
        ["cargo", "test", "--locked", "-p", "aether", "--test", "isolation",
         "--no-run", "--message-format=json-render-diagnostics"],
        cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True,
    )
    records = map(json.loads, result.stdout.splitlines())
    paths = [r["executable"] for r in records if r.get("reason") == "compiler-artifact"
             and r["target"]["name"] == "isolation" and r.get("executable")]
    if len(paths) != 1:
        raise RuntimeError("Expected exactly one Cargo isolation test executable")
    return Path(paths[0])


def run(command, markers, **kwargs):
    result = subprocess.run(command, timeout=110, check=True, text=True,
                            stdout=subprocess.PIPE, stdin=subprocess.DEVNULL, **kwargs)
    print(result.stdout, end="", flush=True)
    missing = set(markers) - set(result.stdout.splitlines())
    if missing:
        raise RuntimeError(f"Missing verification results: {sorted(missing)}")


def linux(worker, args, *, capture=None, x11=False):
    import seccomp

    # No network or display connections. Leave anonymous socket pairs available
    # for private IPC. Drop inherited descriptors except stdio and the filter.
    policy = seccomp.SyscallFilter(defaction=seccomp.ALLOW)
    for call in ("socket", "connect", "io_uring_setup", "ptrace", "process_vm_readv",
                 "process_vm_writev", "bpf", "mount", "setns", "unshare"):
        policy.add_rule(seccomp.ERRNO(errno.EPERM), call)
    with tempfile.TemporaryFile() as rules:
        policy.export_bpf(rules)
        rules.seek(0)
        fd = rules.fileno()
        cmd = [
            "bwrap", "--die-with-parent", "--new-session", "--unshare-user",
            "--unshare-ipc", "--unshare-pid", "--unshare-uts", "--cap-drop", "ALL",
            "--clearenv", "--setenv", "HOME", "/tmp", "--setenv", "PATH", "/usr/bin",
            "--setenv", "LIBGL_ALWAYS_SOFTWARE", "1", "--setenv", "XDG_RUNTIME_DIR", "/tmp",
            "--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib",
            "--ro-bind", "/etc/fonts", "/etc/fonts",
            "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--chdir", "/tmp",
            "--ro-bind", str(worker), "/worker", "--seccomp", str(fd),
        ]
        if Path("/lib64").exists():
            cmd.extend(["--symlink", "usr/lib64", "/lib64"])
        certs = "/etc/ssl/certs/ca-certificates.crt"
        cmd.extend(["--ro-bind", certs, certs, "--", "/worker", *args])
        if capture is not None:
            return capture(cmd, pass_fds=(fd,))
        markers = ["BOUNDARY_OK", "WEBVIEW_OK"]
        if x11:
            markers.append("X11_SOCKET_DENIED")
        run(cmd, markers, pass_fds=(fd,))


def macos(worker, args, root, *, capture=None):
    # Sign only a disposable app. No client networking or file exceptions.
    app = root / "AetherBoundary.app"
    binary = app / "Contents/MacOS/AetherBoundary"
    binary.parent.mkdir(parents=True)
    shutil.copy2(worker, binary)
    info = {"CFBundleExecutable": binary.name, "CFBundlePackageType": "APPL",
            "CFBundleIdentifier": "org.aether.test.boundary", "CFBundleVersion": "1"}
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
    entitlements = root / "test.entitlements"
    entitlements.write_bytes(plistlib.dumps({"com.apple.security.app-sandbox": True}))
    subprocess.run(["codesign", "--force", "--sign", "-", "--entitlements",
                    entitlements, app], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    if capture is not None:
        return capture([binary, *args])
    run([binary, *args], ["BOUNDARY_OK", "WEBVIEW_OK"])


def verify(worker, *, capture=None, live=False, x11=False):
    if live and capture is None:
        raise ValueError("Live mode requires a host")
    print(f"Isolation check on {platform.system()} {platform.machine()}", flush=True)
    with tempfile.TemporaryDirectory() as folder, socket.socket() as listener:
        root = Path(folder).resolve()
        canary = root / "other-profile" / "private.txt"
        canary.parent.mkdir()
        canary.write_bytes(b"aether-test-only")
        listener.bind(("127.0.0.1", 0))
        listener.listen(2)
        listener.settimeout(2)
        fixture = [str(canary), str(listener.getsockname()[1])]
        if x11:
            display = os.environ.get("DISPLAY", "")
            number = display.removeprefix(":")
            if (sys.platform != "linux" or capture is not None or not display.startswith(":")
                    or not number.isascii() or not number.isdecimal()):
                raise ValueError("Expected a disposable local Xvfb display such as :99")
            fixture.append(f"/tmp/.X11-unix/X{number}")
        if capture is None:
            markers = ["CONTROL_OK", "X11_SOCKET_REACHABLE"] if x11 else ["CONTROL_OK"]
            run([worker, "--control", *fixture], markers)
            connection, _ = listener.accept()
            connection.close()

        mode = "--restricted" if capture is None else "--preview"
        args = ["--live" if live else mode, *fixture]
        if sys.platform == "linux":
            result = linux(worker, args, capture=capture, x11=x11)
        elif sys.platform == "darwin":
            result = macos(worker, args, root, capture=capture)
        else:
            raise RuntimeError("No containment implementation for this OS")
        listener.setblocking(False)
        try:
            unexpected, _ = listener.accept()
        except BlockingIOError:
            pass
        else:
            unexpected.close()
            raise RuntimeError("The restricted process reached the listener")
        if canary.read_bytes() != b"aether-test-only":
            raise RuntimeError("Fixture changed")
        print("Host verified unchanged file and no restricted connection")
        return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--x11", action="store_true", help="Check a disposable Xvfb socket")
    options = parser.parse_args()
    verify(build_worker(), x11=options.x11)
