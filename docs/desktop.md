# Desktop verification

Record the commit, OS build, architecture, GPU, display scale and observed result in the linked issue. Leave unsupported or untested combinations explicit. Run `cargo build --locked -p aether` and then `python3 scripts/smoke.py` from the repository root on a graphical desktop. The script requires Python 3 and stops the child after 60 seconds. It checks the Servo page title, completed load, frame notification, presentation call and clean process exit. It does not inspect pixels.

## macOS · [#2](https://github.com/chrispivonka/aether/issues/2)

Install Xcode Command Line Tools, Rust via rustup, then `brew install cmake nasm`. Capture `sw_vers`, `uname -m` and GPU model from System Information. Avoid posting serial numbers.

1. Verify the runner reports arm64. Run the smoke check, then launch `cargo run --locked -p aether` normally.
2. Move the window between Retina and standard-density displays. Verify the sphere stays round and the title remains centered after resize, minimize and restore.
3. Quit with Cmd+Q and confirm the process exits. Repeat three times.
4. On Intel hardware repeat the same build and tests. Cross-compilation alone cannot verify graphics support. Keep Intel support provisional until verified.
