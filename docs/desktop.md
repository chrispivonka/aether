# Desktop verification

Record the commit, OS build, architecture, GPU, display scale and observed result in the linked issue. Leave unsupported or untested combinations explicit. Run `cargo build --locked -p aether` and then `python3 scripts/smoke.py` from the repository root on a graphical desktop. The script requires Python 3 and stops the child after 60 seconds. It checks the Servo page title, completed load, frame notification, presentation call and clean process exit. It does not inspect pixels.

## macOS · [#2](https://github.com/chrispivonka/aether/issues/2)

Install Xcode Command Line Tools, Rust via rustup, then `brew install cmake nasm`. Capture `sw_vers`, `uname -m` and GPU model from System Information. Avoid posting serial numbers.

1. Verify the runner reports arm64. Run the smoke check, then launch `cargo run --locked -p aether` normally.
2. Move the window between Retina and standard-density displays. Verify the sphere stays round and the title remains centered after resize, minimize and restore.
3. Quit with Cmd+Q and confirm the process exits. Repeat three times.
4. On Intel hardware repeat the same build and tests. Cross-compilation alone cannot verify graphics support. Keep Intel support provisional until verified.

## Windows · [#3](https://github.com/chrispivonka/aether/issues/3)

On a clean Windows 11 x64 machine, install Visual Studio 2022 Build Tools with Desktop development with C++ and the Windows SDK. Install LLVM 20, CMake, Git, NASM, Python 3 and rustup using the x64 MSVC toolchain. Use Developer PowerShell and confirm `Get-Command cl, clang, cmake, nasm, cargo, python` succeeds. Set LIBCLANG_PATH to the LLVM bin directory if bindgen cannot locate libclang.dll.

1. Build with `python scripts/build_windows.py`. This uses the locked Windows build and stages `libEGL.dll` and `libGLESv2.dll` beside the executable. Record `rustc -Vv` and `dumpbin /dependents target\debug\aether.exe`. Distinguish development tools from runtime DLLs when testing on another machine.
2. Run `python scripts/smoke.py`. Then start the browser normally and move between displays configured at 100% and 150%. Check the title and sphere after maximize and restore.
3. With no other Aether instances running, use Alt+F4. Check Task Manager for leftover processes and repeat three times. Report any missing DLLs or graphics errors with the Windows build and GPU.

## Linux · [#4](https://github.com/chrispivonka/aether/issues/4)

Start with Ubuntu 24.04 and rustup. Install the packages listed in the Linux installation step of [desktop CI](../.github/workflows/ci.yml). Build once, then exercise both display paths.

| Session | Force backend |
| --- | --- |
| Wayland | `env -u DISPLAY python3 scripts/smoke.py` |
| X11 or XWayland | `env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET python3 scripts/smoke.py` |

The session must have a working display for the chosen protocol. To check manually, replace `python3 scripts/smoke.py` with `target/debug/aether`. Test at 100% and 150% scale, drag to resize, minimize and restore, and close with the window manager. Record the desktop environment and whether X11 used XWayland. A virtual display cannot establish physical monitor behavior.

## Hosted verification

Both Ubuntu jobs are required. Ubuntu 24.04 exercises the ordinary desktop,
offline WebView, synthetic host protocol, X11 and Wayland. The Ubuntu 22.04
job additionally runs the full boundary and confined preview suite because
the hosted 24.04 runner denies Bubblewrap UID mapping. A failure on the
sandbox runner fails CI. Local `scripts/verify.sh desktop` continues to
require containment on Linux. No job changes the host namespace policy.

The Windows job uses Visual Studio 2022 with LLVM 20. The hosted Visual
Studio 2026 headers require Clang 22 or later for mozangle bindings.
Windows builds select Servo's no-wgl feature for Direct3D through ANGLE.
The staging script uses only mozangle outputs from the locked Cargo build.
Keep both DLLs alongside the binary when testing on another machine.
Repeat the Windows 11 checks above on native graphics hardware.

The Apple silicon job logs only the default Metal GPU name or its absence. The
Intel job builds the locked binary on x86-64. Passing that job establishes
compile support only. Mixed display behavior still requires hardware checks.

## Automated window lifecycle

After building, run `python3 scripts/test_lifecycle.py` in a graphical session.
The test requires three separate launches of the bundled page. Each must present
a frame, resize to a different width, receive a new Servo frame and repaint.
On macOS it also observes native minimize and restore before the last repaint.
On Windows use `python scripts/test_lifecycle.py` after staging the ANGLE DLLs.
The Windows check observes maximize and restore instead of minimize and restore.
Each launch has a 60-second limit. These checks leave mixed-density displays,
visual correctness and user-driven shortcuts for the manual steps above.

Linux CI runs the resize test on Xvfb with `WINIT_X11_SCALE_FACTOR=1.5`
and under Weston with a resizable desktop shell. The initial smoke checks
use the default scale. Record the reported scale for each session. An X11
override cannot demonstrate fractional scaling on Wayland.

Each cycle holds the repainted page idle for two seconds and checks weak
references after dropping the desktop state. A retained delegate or display
fails the test. Linux logs process CPU ticks (user plus system) and elapsed
milliseconds. Divide the tick delta by ticks per second and elapsed seconds
to estimate utilization of one core. This short sample includes settling work,
has no performance threshold and is separate from ordinary startup.

Before the native resize, the test sends zero-width and zero-height sizes to
the host and confirms the last valid Servo surface stays intact. It applies
a synthetic scale change, reads Servo's scale and restores the native value.
This exercises handler behavior independently of OS display negotiation.
The last view transitions to a closed state before its resources are dropped.
Repeated shutdown and late callbacks must leave that state closed.

## Ordinary desktop input

Run `cargo test --locked -p aether --bin aether` to exercise an offline
software WebView. On Windows stage ANGLE first and include target/debug on
PATH. The test replaces the bundled page body in memory, selects a range in
a field, sends Japanese preedit and commit events, and verifies both a wheel
event at the pointer and movement of the scrolling viewport.

The ordinary window sends physical pointer coordinates to Servo. A wheel line
is 76 logical pixels converted once at the current scale. Trackpad pixels
keep their original precision. The native input method is enabled only for
Servo's input method control. The confined preview keeps its existing limited
input protocol. No text is added to the worker messages.

For a native check, use a disposable local form fixture and compare 100% and
150% display scale. Try a drag selection, Shift+Arrow, Japanese composition,
focus loss during preedit, and horizontal trackpad scrolling. Record behavior
without collecting keystrokes or personal text. Synthetic events cannot
verify OS candidate windows or physical device behavior.
