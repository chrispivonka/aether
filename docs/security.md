# Desktop isolation review

[Issue #6](https://github.com/chrispivonka/aether/issues/6) remains open. Only the bundled document is authorized. General browsing requires separate evidence for each OS and architecture.

## What is isolated today

Ordinary Aether startup uses a single process and temporary Servo storage. The host owns the window and delegates. A renderer compromise could reach the host's files, network, clipboard and native UI privileges on every desktop. The current policy controls requests exposed by Servo. It cannot contain arbitrary code running in the host process.

Servo 0.9.0 [initializes runtime options](https://github.com/servo/servo/blob/v0.9.0/components/servo/servo.rs#L1001) with [multiprocess and sandbox off by default](https://github.com/servo/servo/blob/v0.9.0/components/config/opts.rs#L249-L254). The [child launcher](https://github.com/servo/servo/blob/v0.9.0/components/constellation/sandboxing.rs#L145-L245) and [sandbox activation](https://github.com/servo/servo/blob/v0.9.0/components/servo/servo.rs#L1505-L1535) depend on architecture. A compiled feature or a separate PID alone cannot establish isolation.

| Priority | Target | Locked engine capability and evidence |
| --- | --- | --- |
| Primary | macOS arm64 | Servo excludes aarch64 from sandbox activation. The separate App Sandbox test helper passed file and loopback checks. The normal desktop renderer remains in process. |
| Primary | macOS x86-64 | Servo has a macOS sandbox profile. Native launch and enforcement unverified. |
| Primary | Linux x86-64 | Servo has a Linux sandbox profile. The externally confined worker passed the OS access and policy checks. Servo’s own multiprocess launcher was blocked at IPC creation. |
| Primary | Linux arm64 | Same architecture exclusion as macOS arm64. Runtime unverified. |
| Secondary | Windows x86-64 | This Servo sandbox is unavailable. Keep the same bundled-only restriction. Native verification pending. |

## Local profiles

Named profiles are opt-in for the desktop only. The Tk preview and worker
do not inherit them. The base is `~/Library/Application Support/Aether`
on macOS, `%LOCALAPPDATA%\Aether` on Windows and `$XDG_DATA_HOME/Aether`
on Linux (default `~/.local/share/Aether`). Each `profile-NAME` uses the
user's local filesystem. Unix directories require private permissions.
Windows inherits the local user's ACL. File contents may be plaintext.
A digest in a filename does not hide a site's identity from local readers.

The host holds a nonblocking exclusive file lock from initialization through
Servo shutdown or deletion. If busy, close the other process and retry.
The OS releases locks after a crash. Never unlink a lock to force access.

- Version 1 initializes only an empty directory under lock. A synced
  temporary marker is renamed into place before creating site data. No
  existing unversioned data is imported. Future migrations must validate
  the source version, stage and verify a copy, and keep the original
  recoverable until the new version is committed.
- On a missing, damaged or unsupported marker, preserve the entire
  directory. Use a new profile name to resume. With all instances closed,
  move the damaged directory aside before restoring a known-good backup
  of the same version. Do not edit the marker or merge individual databases.
  Follow the same procedure for engine database damage. The host validates
  the layout version and cannot repair Servo databases.
- Each Servo instance uses one directory in `sites`. The desktop uses
  `bundled`. The Linux fixture uses the SHA-256 hex digest of the canonical
  origin, including nondefault port. Servo's domain-wide clear API would
  group multiple origins together. Instead the offline command removes a
  complete partition or the entire sites directory. On interrupted deletion
  retry before opening. This is logical removal, not secure disk erasure.

Run `cargo test --locked -p aether --bin aether profile:: -- --nocapture`.
On Linux the parent test invokes the child-only helper eight times in
fresh processes. Responses are synthetic. Verify persistent cookies and
localStorage across two names and two ports before and after both clears.
The fixture does not authorize loading websites. Before #6 permits remote
content, ensure each renderer stays in its assigned partition across
redirects, nested frames and tab changes. Multiple origins must never share
the bundled instance.

## Preview library

The Tk host uses an in-memory SQLite connection unless given an explicit
profile name. Named libraries live in `preview-NAME/library.sqlite` under
the Aether base described above. This is separate from the native profile
and from worker storage. The Tk launcher rejects private-mode flags.
Native private windows never run the Tk host or contribute records.

The database uses exclusive locking, private parent directories and
transactional migration from a bookmarks-only schema (v1) to v2. Unknown
versions fail closed. Close other instances before reopening. Preserve a
damaged library and choose a fresh name instead of editing its version.
Bookmark labels and visit times can be sensitive. Files are local plaintext.
Deletion does not erase external backups or guarantee physical erasure.

Only committed new-tab and welcome routes can be logged. The history
cutoff is enforced at startup, on reads and writes and every minute while
running. Recovery stores ordered route identifiers and selection only.
No form fields, drafts, images, permissions or navigation stacks are
serialized. Recovery requires both prior opt-in and confirmation after
an interruption. Before prompting, the host consumes the record in a
transaction. A second crash during recovery cannot reopen the same set.

Run `python3 scripts/test_places.py` for migration, locking, expiration,
clearing and abrupt process exit. The graphical preview checks exercise
keyboard editing and both consent choices using disposable libraries.

## Third-party requests and storage

Aether denies network requests in the bundled desktop and previews.
The selected desktop window reports a network denial without displaying
or saving the requested address. There is no telemetry client, tracker
list, list download or automatic rule updater. The default is an exact
origin boundary, stricter than grouping related subdomains. Policy comes
from reviewed source and explicit local user exceptions. A future external
list needs a documented license and publisher, authenticated versioned
updates, rollback protection and a last-known-good fallback before use.

The [profile commands](../README.md#cross-origin-exceptions) store a version
marker under digests of the two canonical HTTPS origins. They do not create
a request log. Digests cannot conceal predictable site names from local
readers. The exception is directional. Removing it does not erase existing
cookies. Clearing the top-level partition removes its exceptions as well.
Strict blocking can break login, media, payments and embedded widgets.
An exception can expose identifiers to that embedded party within the
site's partition. No exception enables redirects or external navigation.

### What Servo 0.9.0 exposed

Run `cargo test --locked -p aether --bin aether privacy -- --nocapture`
on Linux. Fresh processes serve synthetic documents for alpha.test and
beta.test and a shared tracker.test iframe through the WebView resource
callback. The fixture cancels the automatic first-party favicon request.
The iframe reads and sets a Secure SameSite=None cookie and localStorage.
The test compares two configurations.

- When both top-level sites use the same configuration directory, the
  second site’s iframe reads both identifiers written under the first.
- With a different directory per top-level origin, the second site's
  iframe starts empty. Each authorized frame retains its own records on
  restart. A missing or revoked exception cancels the frame before
  serving its document and leaves the other site's rule unchanged.

These are embedder responses from a fixed test delegate. The production
offline gate takes precedence over every exception. No shipping web
navigation path currently consumes an exception to authorize a load.
The fixture supplies a known top-level origin. Before enabling remote
loads, bind the partition and decision to a trusted navigation lifecycle.
Redirect targets, nested initiators, workers, WebSockets, speculative
connections, IndexedDB, cache APIs, fingerprinting, same-origin analytics
and DNS aliases are outside this measurement. Never infer complete
network coverage from the resource callback.

### Fresh start network check

On a disposable Linux X11 display after building, run
`xvfb-run -a python3 scripts/test_privacy.py` with strace installed.
It traces connection and message destinations from a fresh temporary
desktop startup through the first frame and exit. A Unix display socket
is the positive control. Any IPv4 or IPv6 destination fails the test.
The trace stays in a temporary directory and is not uploaded. This check
covers startup only. It cannot establish behavior on future websites,
other platforms or after prolonged idle time.

## Private windows

The Linux launcher creates a unique workspace in the user's private
directory under `/dev/shm`. It checks ownership, permissions and tmpfs.
One child process owns one native window, including all its tabs. Its
Servo instance starts with temporary storage and no configuration directory.
History, permission denials, cookies and in-process caches stay local to
that process. HOME, temporary storage and XDG data, cache, configuration
and state paths point into the workspace. The parent retains no WebViews.
The normal desktop's offline policy and capability denials still apply.

Both processes hold shared locks on the window directory. After child
exit, including a crash, the launcher removes the workspace. If both
processes die, the next private launch removes orphaned window directories
only after obtaining an exclusive lock. A surviving window keeps its lock.
Cleanup errors fail the launch. macOS and Windows reject private mode
until equivalent storage and recovery checks are available.

This separates browser sessions. It does not protect against other processes
running as the same user, system swap, crash dumps, display capture or OS
logging. It does not establish renderer isolation or allow remote browsing.

On Linux run `cargo test --locked -p aether --bin aether private_windows`.
The synthetic same-origin test holds a persistent session open during
two private launches. It checks cookies and localStorage, scans the
disposable disk profile and memory workspace for the unique marker,
kills a child, verifies orphan recovery and reopens the persistent profile.
The scan covers those roots only. Run `python3 scripts/test_lifecycle.py`
after building on a graphical desktop to check launch rejection and
the private title across native tab changes.

## Browser policy

[Offline](../crates/desktop/src/offline.rs) is installed on Servo and each WebView. [Core policy](../crates/core/src/lib.rs) compares the complete target with the bundled document. The start page also restricts resources via CSP.

| Request | Current behavior |
| --- | --- |
| Navigation, frames and redirects | Explicitly deny destinations outside the allowlist. Servo allows unanswered navigation requests. |
| Resource loads | Cancel other requests in both the global and per-view hooks, including direct loads reaching those hooks. |
| Popups and privileged UI | Drop new-view requests without a builder. Deny permission prompts, protocol registration and DevTools connections. Never delegate native controls to the page. |
| Files, downloads and external schemes | No file picker, save handler, shell launch or automatic download. Do not open external handlers. |
| Clipboard | All offline WebViews override the system clipboard handler. Reads fail and writes and clears are ignored. This does not prove OS-level pasteboard isolation. |
| Certificates | Keep certificate validation enabled. No override, retry over HTTP, or warning bypass. The local TLS test below exercises rejection. Trusted retry UI is still pending. |

## Reproduce

Run `cargo test --locked -p aether --test isolation` on macOS and Linux. The standalone test creates a temporary profile and local file, initializes Servo software rendering, waits for the bundled page, and exercises popup and script navigation denials. It checks interception of separate data, file, HTTP and HTTPS requests. These are callback checks. They do not prove OS restrictions or absence of all network traffic.

On Linux x86-64 or Intel macOS, run `cargo test --locked -p aether --test isolation -- --sandbox-probe` separately. The test executable handles Servo's child process entry point and requests both sandboxing and multiprocess mode. It never retries in single-process mode. The desktop binary has no corresponding switch. The manual Desktop workflow also runs this probe on Linux x86-64. A timeout or unsupported host leaves the gate closed.

## External worker experiment

Run `/usr/bin/python3 scripts/check_boundary.py` on Debian or Ubuntu with Rust on PATH, Bubblewrap and python3-seccomp installed. On macOS use `python3 scripts/check_boundary.py` with Xcode Command Line Tools. The helper finds the locked Cargo test executable, starts a disposable loopback listener and creates a sibling profile file. The same executable must first prove that the file and listener are accessible without restrictions.

- Linux runs the software WebView in Bubblewrap with private mounts, PID, user, IPC and UTS namespaces, a temporary home, no inherited display connections and a seccomp filter denying socket creation and connections. The host checks independently for a second connection and changes to the file. This test requires unprivileged user namespaces. Leave host protections enabled if the runner cannot provide them.
- macOS signs only a temporary copy with the App Sandbox entitlement and no file or network exceptions. On [macOS 15.8.3 arm64, build 24H241](https://github.com/chrispivonka/aether/actions/runs/52553434577/job/162601483590), the unrestricted control succeeded. The signed helper denied sibling file reads, write opens and loopback TCP, then passed the WebView checks. The parent confirmed the file was unchanged and no second connection arrived. This verifies the test helper only.

The Linux x86-64 worker could neither read nor open the sibling file for writing. Its TCP attempt returned permission denied. The bundled WebView still loaded, blocked a popup, and intercepted the test resources. This experiment restricts the entire test process. The desktop shell still runs its renderer in process. Production needs a separate worker, a narrow validated communication channel and a reviewed filesystem and syscall policy. The test permits system libraries under /usr and does not certify full renderer containment.

On the [Ubuntu 24.04 hosted runner](https://github.com/chrispivonka/aether/actions/runs/52553434577/job/162601483760),
the unrestricted control passed but Bubblewrap could not set up the UID map.
This launch failure provides no evidence about restricted rendering on that runner.
Keep the check enabled and use a host that already supports unprivileged user namespaces.

## Live native preview

Run the boundary check above first. On Linux x86-64 run the following from
the repository root. On macOS arm64 use `python3` with Xcode Command Line
Tools. The live path does not need Tk.

```sh
/usr/bin/python3 scripts/test_live.py
/usr/bin/python3 scripts/preview.py --live --smoke
/usr/bin/python3 scripts/preview.py --live
```

Resize the window vertically until the footer is below the fold. Press Down
to scroll and use the mouse wheel to return. Escape closes the window.
The smoke test requires successful presentation at two different viewport
sizes. The separate worker test checks resize, idle replies, input and EOF.

After `cargo build --locked -p aether`, run `python3 scripts/test_live_host.py`
on a graphical macOS or Linux desktop. For a headless Linux host install
Xvfb, xauth and libxkbcommon-x11-0, then use
`xvfb-run -a /usr/bin/python3 scripts/test_live_host.py`. The test launches
the native window against a synthetic worker and requires a resize plus
clean rejection of a truncated frame, an unknown reply and an idle first
reply. It provides no OS containment evidence.

The launcher starts a confined Servo test worker and a separate winit host.
The worker checks file and loopback denials before opening its WebView.
The launcher verifies the sibling file and listener again after shutdown.
Only the bundled document is available. The host controls the title, window
lifecycle, scale and viewport. It retains at most 16 pending input actions,
coalesces pointer movement and drops queued input on focus loss or resize.
Only unmodified Up, Down, Tab, Enter, pointer movement, primary clicks and
vertical wheel actions are forwarded. There is no text, modifier, clipboard,
URL, path or shell command in this protocol.

Each nine-byte request contains an action byte followed by big-endian unsigned
16-bit width, height, x and y. The worker rejects unknown actions, out-of-range
points and viewports outside 1–1920 by 1–1200. The host permits one outstanding
request and waits at most 25 seconds for its response. The reply is either
`I` for idle or `F` followed by exactly width × height × 4 RGBA bytes. Frame
dimensions come from the host. A background thread handles pipe I/O so the
window can close during a stalled capture. Idle polling waits 32 ms after a
reply. This is a software preview, not a frame rate guarantee.

On Debian 13 x86-64, an Xvfb run resized the live window to 480 × 200.
Down changed 78,040 pixels. Scrolling back restored the original image
exactly. Escape closed the host and the worker exited cleanly. This test
does not establish containment of arbitrary native UI calls on macOS or
Windows. Remote browsing remains disabled.

## Single-frame native Aether preview

Run `cargo build --locked -p aether` and the boundary check first. On Linux
x86-64 use `/usr/bin/python3 scripts/preview.py --native`. On Apple silicon use
`python3 scripts/preview.py --native`. This mode does not require Tk. Append
`--smoke` to exit on the first successful presentation. The commands below
without `--native` still exercise the original Tk preview.

After the confined worker exits and the fixture checks pass, the launcher
pipes one 480 × 320 RGB frame into the Aether executable. The `--offline-frame`
entry point checks the exact fixed header, length, EOF and nonuniform pixels
before opening a winit window. It starts no Servo instance. It uses softbuffer
to redraw the same pixels, preserving aspect ratio on resize. Window title,
close and resize remain under host control. There is no return channel, input
forwarding, clipboard protocol, URL handling or retry with the ordinary renderer.

The pixel input alone cannot prove who produced the frame. Only a run through
the launcher exercises confinement. The smoke marker confirms presentation,
not visual correctness. The normal startup path still runs Servo in process.

### Linux worker capture

![Bundled Aether page rendered by the Linux worker](linux-worker.png)

On Debian 13 x86-64 with Servo 0.9.0, the first compositor notification
produced a uniform frame in five consecutive runs. The worker now requests
a viewport screenshot and continues painting until Servo reports completion.
Five consecutive restricted captures then passed the file, loopback and
frame checks. The image above is the decoded worker output, before native
presentation. It contains only the bundled document.

## Tk preview and worker checks

On macOS arm64 use a Tk-enabled Python with Xcode Command Line Tools.
The launcher signs a fresh copy of the helper with only the App Sandbox
entitlement and verifies its signature before capturing the frame.

```sh
brew install python-tk@3.14
python="$(brew --prefix python@3.14)/bin/python3.14"
"$python" scripts/test_preview.py
"$python" scripts/check_boundary.py
"$python" scripts/preview.py --smoke
```

Omit `--smoke` for the interactive window.

On a Linux x86-64 desktop with the boundary test prerequisites and Debian/Ubuntu
package `python3-tk`, run these commands from the repository root.

```sh
/usr/bin/python3 scripts/test_preview.py
xvfb-run -a /usr/bin/python3 scripts/test_preview.py --window
/usr/bin/python3 scripts/check_boundary.py
/usr/bin/python3 scripts/preview.py
```

The window test uses synthetic pixels and requires Xvfb and xauth. It does not test confinement.
The Linux preview uses the same Bubblewrap and seccomp launcher as the restricted
test. It never runs the unrestricted control or retries without confinement.
On both platforms, the preview worker must first fail to read or open a sibling fixture for writing and fail to connect to a loopback listener. The parent rejects the frame if the fixture changes or a connection arrives. Run the separate boundary test for the unrestricted positive control. The worker loads only the bundled page in a disposable profile. Once the viewport screenshot is ready it writes `AETHER1\n` followed by exactly 480 × 320
RGBA pixels. The host rejects malformed, oversized, truncated, uniform or late
frames and unsuccessful exits. It discards alpha and supplies its own fixed
image header. The worker cannot request UI actions through this pipe.

The Python host creates a separate, static Tk window only after the worker exits.
It owns the title and close button. There is no input forwarding or clipboard
protocol. This experiment does not integrate the worker into the normal winit
window or establish that the pixels are trustworthy. Keep remote browsing off.
Use `xvfb-run -a /usr/bin/python3 scripts/preview.py --smoke` to check the frame
and window mapping on a headless Linux desktop. Inspect the page visually on
a real display to verify orientation and content.

## Navigation and TLS on loopback

Run `cargo test --locked -p aether --test navigation -- --nocapture` on
Linux with Python 3 and OpenSSL available. The integration test starts
two ephemeral IPv4 loopback listeners, creates a temporary certificate
and uses a disposable Servo profile. It never installs the certificate.
Only this test executable can authorize the fixed fixture requests.
The desktop and preview allow only a non-redirected GET of the exact
bundled document. Address submissions never authorize a web load.

- The local server sends two redirects and checks the exact request order.
  **Servo 0.9.0 reports the original URL at both redirect callbacks.**
  The final WebView URL is correct after commit. The original URL cannot
  authorize the next hop. Keep redirects blocked in the browser until the
  destination can be checked before each request. The test alone permits
  two redirects from the fixed start route. A second chain must stop
  before the server sees its destination.
- A separate endpoint closes without headers. Servo must show a network
  error. The HTTPS endpoint must receive two certificate alerts and no
  application requests when the test opens the same HTTPS URL twice.
  The retry uses a new view with the same certificate policy.
- Servo's default certificate document includes a temporary exception
  control. The test sends an empty POST to its protocol and requires
  interception on each attempt. No exception is granted. Before enabling
  remote pages, replace that document with a host-controlled error and
  explicit retry that preserves the HTTPS URL and validation settings.

These are transport and policy tests. They leave desktop network access
disabled. The isolation test separately covers link activation, scripted
navigation, auxiliary windows and blocked resource schemes.

## Permission and pop-up denials

Servo 0.9.0 gives the host a WebView and a permission feature. The
requesting frame's origin is unavailable. Aether denies requests immediately
and discards new-window requests. The selected tab's window title reports
the block without attributing it to the top-level URL. Selection changes
and new loads clear that notice. No prompts or grants are retained.

The Linux navigation test enables the Notification API only in its disposable
Servo instance. An iframe in a hidden tab opens a pop-up and requests
notification permission. The test checks both host callbacks, the denied
JavaScript result and an unchanged foreground UI. It also checks that
selecting the requesting view exposes a subsequent pop-up denial and
switching away clears it. This fixture uses a same-origin child.

## Evidence still required before remote content

1. Record the OS, architecture, engine version and actual parent and child process privileges. Verify that the renderer cannot access another disposable profile's file or initiate a direct loopback connection outside the broker. Confirm native permissions and clipboard access remain under host control.
2. Test redirects, subframes, protocol handoff, downloads and certificate failures with a controlled local server. Observe server requests independently of the delegate counters.
3. Verify that missing isolation or a failed child launch prevents browsing. Document the alternative isolation design where the locked engine cannot provide one. Never silently switch to an unsandboxed renderer.

### Disposable display transport check

On the Linux sandbox runner, `xvfb-run -a /usr/bin/python3 scripts/check_boundary.py --x11`
passes the temporary X server's Unix socket path to both processes. The control
must connect and the restricted worker must receive a permission denial.
Neither process authenticates or sends X11 commands. This checks the local
display transport used for X selections without reading a clipboard. It does
not verify every native UI channel or cover macOS pasteboard or Windows UI.
The Windows job also runs the bundled WebView policy tests with the staged
ANGLE libraries. Those tests exercise application policy only. They confer no
OS containment and do not permit remote browsing.
