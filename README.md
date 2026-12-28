# Aether

[![Desktop builds](https://github.com/chrispivonka/aether/actions/workflows/ci.yml/badge.svg)](https://github.com/chrispivonka/aether/actions/workflows/ci.yml) · [Development issues](https://github.com/chrispivonka/aether/issues) · [MPL-2.0](LICENSE)

A privacy-first browser experiment for **macOS, Windows and Linux**, written in Rust and powered by [Servo](https://servo.org/).

The first build opens a native window and asks Servo to paint a bundled page. Resize the window to exercise the rendering path. There is no address bar or general browsing yet. Treat this as a development prototype and keep sensitive data out of it.

## Build locally

Install [rustup](https://rustup.rs/) and Git. The toolchain file selects stable Rust. Servo compiles a large native dependency graph, so allow time and disk space for the first build.

| Target | Starting prerequisites |
| --- | --- |
| macOS | Xcode Command Line Tools, CMake and NASM |
| Windows | MSVC C++ build tools, Windows SDK, LLVM, CMake and NASM on PATH |
| Linux | C++ compiler, CMake, pkg-config and the [Ubuntu packages in CI](.github/workflows/ci.yml) |

```sh
git clone https://github.com/chrispivonka/aether.git
cd aether
cargo test -p aether-core
cargo run -p aether
```

Success means a centered Aether title and violet sphere appear, the page repaints after resizing, and closing the window exits the process. The CI matrix checks compilation and core tests. Window behavior still needs native smoke tests.

## Design

- [aether-core](crates/core/src/lib.rs) owns portable policy. The local start page is separate from the parser for future user-submitted web addresses. That parser is not a sandbox.
- [aether](crates/desktop/src/main.rs) owns the winit event loop, Servo instance, rendering context and WebView lifetime. Servo wakes the loop and requests redraws. Keep platform handles out of core.
- Keep privileged controls outside page content. Review process isolation, permissions, certificate failures and storage before enabling untrusted browsing.

## Contribute

Start with the [open issues](https://github.com/chrispivonka/aether/issues?q=is%3Aissue+is%3Aopen+sort%3Acreated-asc). Include the OS, architecture and reproduction steps with bug reports. Redact URLs, credentials and profile data.

```sh
cargo fmt --all -- --check
cargo clippy -p aether-core --all-targets -- -D warnings
cargo test -p aether-core
cargo build -p aether
```

## License and credits

[MPL-2.0](LICENSE). The desktop host adapts Servo's [winit_minimal example](https://github.com/servo/servo/blob/v0.9.0/components/servo/examples/winit_minimal.rs) under the same license. Aether is an independent project.
