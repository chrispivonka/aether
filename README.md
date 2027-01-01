# Aether

[![Pipeline](https://github.com/chrispivonka/aether/actions/workflows/pipeline.yml/badge.svg)](https://github.com/chrispivonka/aether/actions/workflows/pipeline.yml) · [Development issues](https://github.com/chrispivonka/aether/issues) · [MPL-2.0](LICENSE)

A privacy-first browser experiment for **macOS and Linux**, with Windows as a secondary target, written in Rust and powered by [Servo](https://servo.org/).

The first build opens a native window and asks Servo to paint a bundled page. Resize the window to exercise the rendering path. An opt-in desktop preview has local navigation controls. General web browsing is disabled. Treat this as a development prototype and keep sensitive data out of it.

## First usable browser

Aether is a free, open-source project for people who like trying new browser technology. The first desktop proof of concept should let someone open a normal HTTPS site, follow links, use several tabs and return to the previous page. Keep the main controls simple enough for a first-time user.

- **Browsing** — A collapsible sidebar holds vertical tabs and pinned sites. A compact toolbar shows the actual address. The new tab page uses an aurora landscape and a centered search field. Keep native window controls on each OS.
- **Security and speed** — Verify [content isolation](docs/security.md) before opening untrusted sites. Compare startup, page load, interaction latency, memory and idle CPU with protections enabled. Servo is the first engine to evaluate. Keep browser policy independent of the engine.
- **Privacy** — Ship strong configurable protection with per-site controls and no telemetry by default. Keep profiles local. No account is required.
- **Later** — Explore verified decentralized content, offline archives, and eventually device-to-device synchronization. Consider blockchain-backed naming only where it improves a specific task. Exclude cryptocurrency, wallets and payments. No built-in AI. A user-installed extension could provide an integration later.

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
cargo test --locked -p aether-core
cargo run --locked -p aether
```

Success means a centered Aether title and violet sphere appear, the page repaints after resizing, and closing the window exits the process. The CI matrix checks compilation and core tests. See the [desktop smoke tests](docs/desktop.md) for platform checks and known verification gaps.

### Local navigation preview

After the [confined preview setup](docs/security.md), run
`/usr/bin/python3 scripts/browser.py` on Linux x86-64 or use the Tk-enabled
Python from the macOS arm64 instructions. The default winit app uses its own Servo views.

Use the centered field or the toolbar to open `aether://welcome` for a
confined Servo snapshot. Home returns to `aether://newtab`. Back, Forward,
Reload and Stop operate on these two local destinations. Use Ctrl+L and
Ctrl+R (Command on Mac), Alt+Left/Right (Command+[ or ] on Mac), and Escape.
Back and Forward keep their navigation stacks in memory.

Tk owns the fields, buttons, status and history outside the fixed image.
Only the host picks a destination. Both fields pass explicit submissions
to the Rust address classifier over stdin. It uses the core parser without
search, DNS or network access. A failed or stopped snapshot cannot commit
history. The worker checks the bundled URL before returning pixels. No
addresses come from pixel content. The preview does not support redirects,
remote sites, interactive page input or Windows yet.

### Bookmarks, history and crash recovery

Open **Library** in the Tk sidebar or press Ctrl+Shift+O. Use Command
on macOS. Ctrl+D opens the bookmark editor for the committed page.
Choose New tab or Welcome by address and press Save. Type to search,
press Down to enter the list, then Enter to open, F2 to edit a bookmark
or Delete to remove a row. Escape closes the library.

By default bookmarks last until exit and visit logging is off. For a
local library run `python3 scripts/browser.py --profile work` with the
same Python used for the preview. Choose 1, 7, 30 or 90 days in Library
to log successful visits. Choosing 0 erases the visit log. **Clear all**
also removes bookmarks, back/forward stacks and saved recovery data,
and switches both retention settings off. Open tabs remain open.

In a named preview profile, enable **Offer crash recovery** to remember
up to 50 tabs and the selected position. Larger sessions are not saved.
After an interruption choose whether to reopen them. The offer is consumed
once and recording recovery data pauses until a clean restart. Normal exit
discards the session. Only the two bundled routes can be saved or reopened.
The native winit desktop and its private windows do not access this library.

### Tabs

Use Ctrl+T and Ctrl+W (Command on macOS) to create and close tabs.
Ctrl+Tab and Ctrl+Shift+Tab cycle in either direction. Ctrl+1 through
Ctrl+8 select by position and Ctrl+9 selects the last tab (Command on macOS).
Closing the final tab closes the window.

- The ordinary desktop app keeps a Servo WebView per tab. Its title bar
  shows the selected view's title, local address, loading state and position.
  Back and forward shortcuts consult Servo history for the selected view.
  Every view remains limited to the bundled page.
- The Tk preview has a vertical sidebar. Ctrl+Shift+S (Command+Shift+S
  on macOS) toggles it. Restoring it focuses the selected row. Use Up and
  Down to select, and Enter to focus the page. The two pinned shortcuts
  open local destinations. Each preview tab stores independent host history,
  snapshot and load state. These snapshots do not retain a live WebView.

In the Tk preview, F6 cycles through the address bar, visible tab list and
page. Shift+F6 reverses direction. Tab and Shift+Tab move between enabled
controls. Ctrl+L (Command+L on macOS) goes directly to the address bar.
See the [screen reader checks](docs/accessibility.md) for platform gaps.

The sidebar and live WebViews are still separate while #8 is in progress.

### Local profiles

The desktop uses temporary storage by default. To opt in, run
`cargo run --locked -p aether -- --profile work`. Names accept 1–32
lowercase ASCII letters, digits and hyphens. Close the profile before
using either deletion command. These commands delete data and exit.

```sh
cargo run --locked -p aether -- --profile work --clear-site-data https://example.test:8443
cargo run --locked -p aether -- --profile work --clear-site-data all
```

Supply a canonical HTTP(S) origin with no path, search parameters or
fragment. The port matters. The second command removes all site data in
that profile, including the bundled partition. Neither command enables
remote browsing. Only the offline test fixture populates web origins today.
See [profile recovery and storage boundaries](docs/security.md#local-profiles).

### Cross-origin exceptions

The desktop blocks remote requests, including third-party frames. While
remote browsing stays disabled, you can inspect and manage the profile's
exception policy offline. Close the profile first. Use two distinct HTTPS
origins without paths, query strings or credentials.

```sh
cargo run --locked -p aether -- --profile work --check-embed https://alpha.test https://tracker.test
cargo run --locked -p aether -- --profile work --allow-embed https://alpha.test https://tracker.test
cargo run --locked -p aether -- --profile work --revoke-embed https://alpha.test https://tracker.test
```

The first origin is the top-level site. The second is the embedded origin.
Rules apply to one exact pair, including ports. They never override offline
mode. Only the local Servo fixture currently serves an excepted frame.
Revocation blocks future access. Clear the top-level site's data to remove
its stored identifiers and exceptions. See [measurement and limitations](docs/security.md#third-party-requests-and-storage).

### Private windows on Linux

Run `cargo run --locked -p aether -- --private`. Check for **Private** at
the start of the window title. Tabs share that window's temporary session.
Another private launch starts a separate session. Closing the window
discards its data. Named profiles and preview flags cannot be combined
with private mode. The bundled page remains the only allowed destination.

Aether refuses private launches on macOS and Windows and on Linux without
a private tmpfs workspace. See [privacy limits and crash recovery](docs/security.md#private-windows).

### Reproducing and updating builds

The stable channel follows Rust releases. The initial lockfile and core tests used Rust 1.101.0 on Linux x86-64. CI prints the actual compiler commit and host for each run. For comparison with that baseline, install `rustup toolchain install 1.101.0` and run `cargo +1.101.0 test --locked -p aether-core`.

1. Update the local compiler with `rustup update stable` and record `rustc -Vv`.
2. Update Servo and servo-embedder-traits to the same exact release in the desktop manifest. Read that release's embedding example for API changes.
3. Run `cargo update -p servo -p servo-embedder-traits`. For an unrelated library, use `cargo update -p PACKAGE` separately.
4. Review the lockfile diff, run the checks below, and verify the bundled page on each desktop. Commit the manifests and Cargo.lock together.

## Design

- [aether-core](crates/core/src/lib.rs) owns portable policy. The local start page is separate from the parser for future user-submitted web addresses. That parser is not a sandbox.
- [aether](crates/desktop/src/main.rs) owns the winit event loop, Servo instance, rendering context and WebView lifetime. Servo wakes the loop and requests redraws. Keep platform handles out of core.
- Keep privileged controls outside page content. Review process isolation, permissions, certificate failures and storage before enabling untrusted browsing.

## Roadmap

Start with [reproducible builds](https://github.com/chrispivonka/aether/issues/1). Desktop checks and the security review can run in parallel. Mobile work is exploratory. Each issue lists prerequisites and acceptance tests.

<details>
<summary>01 · Foundation</summary>

- [#1 Lock the Servo build and verify clean desktop builds](https://github.com/chrispivonka/aether/issues/1)
- [#2 Verify the macOS window lifecycle on Apple silicon](https://github.com/chrispivonka/aether/issues/2)
- [#3 Validate Windows startup, DPI changes and shutdown](https://github.com/chrispivonka/aether/issues/3)
- [#4 Exercise Linux rendering under Wayland and X11](https://github.com/chrispivonka/aether/issues/4)
- [#5 Harden WebView ownership and frame scheduling](https://github.com/chrispivonka/aether/issues/5)
- [#6 Document Servo security boundaries and gate untrusted navigation](https://github.com/chrispivonka/aether/issues/6)

</details>

<details>
<summary>02 · Browsing</summary>

- [#7 Route keyboard, pointer, touchpad and IME input to Servo](https://github.com/chrispivonka/aether/issues/7)
- [#8 Build a native address bar and trusted navigation controls](https://github.com/chrispivonka/aether/issues/8)
- [#9 Enforce navigation and TLS policies across every entry point](https://github.com/chrispivonka/aether/issues/9)
- [#10 Implement tabs and per-tab navigation history](https://github.com/chrispivonka/aether/issues/10)
- [#11 Implement origin-scoped permission prompts and popup controls](https://github.com/chrispivonka/aether/issues/11)
- [#12 Add keyboard accessibility and native screen reader checks](https://github.com/chrispivonka/aether/issues/12)

</details>

<details>
<summary>03 · Privacy and data</summary>

- [#13 Create OS-native profile storage and site data controls](https://github.com/chrispivonka/aether/issues/13)
- [#14 Isolate private windows from persistent sessions](https://github.com/chrispivonka/aether/issues/14)
- [#15 Add bookmarks, history and opt-in session recovery](https://github.com/chrispivonka/aether/issues/15)
- [#16 Evaluate and implement tracker and third-party storage controls](https://github.com/chrispivonka/aether/issues/16)
- [#17 Handle downloads through native save dialogs](https://github.com/chrispivonka/aether/issues/17)

</details>

<details>
<summary>04 · Release readiness</summary>

- [#18 Automate browser smoke tests and performance baselines](https://github.com/chrispivonka/aether/issues/18)
- [#19 Produce native desktop preview packages](https://github.com/chrispivonka/aether/issues/19)
- [#20 Establish signed releases and security update procedures](https://github.com/chrispivonka/aether/issues/20)
- [#21 Review cross-platform security and compatibility before public alpha](https://github.com/chrispivonka/aether/issues/21)

</details>

<details>
<summary>05 · Mobile research</summary>

- [#22 Prototype an Android host using the shared Rust core](https://github.com/chrispivonka/aether/issues/22)
- [#23 Assess iOS and iPadOS engine and distribution options](https://github.com/chrispivonka/aether/issues/23)

</details>

## Contribute

Start with the [open issues](https://github.com/chrispivonka/aether/issues?q=is%3Aissue+is%3Aopen+sort%3Acreated-asc). Include the OS, architecture and reproduction steps with bug reports. Redact URLs, credentials and profile data.

Run `scripts/verify.sh core` for portable changes. Run `scripts/verify.sh` on a graphical desktop for a full local pass. On Debian and Ubuntu install Bubblewrap and python3-seccomp for the [worker isolation check](docs/security.md). The desktop build requires Rust tools on PATH.

Pull requests use [the shared pipeline](https://github.com/chrispivonka/github-actions) and the [Aether checklist](.github/pull_request_template.md). Use a Conventional Commit title. A failed desktop job also fails the shared CI gate. See [repository administration](docs/automation.md) for branch rules and merge prerequisites.

## License and credits

[MPL-2.0](LICENSE). The desktop host adapts Servo's [winit_minimal example](https://github.com/servo/servo/blob/v0.9.0/components/servo/examples/winit_minimal.rs) under the same license. Aether is an independent project.
