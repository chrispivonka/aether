# Desktop isolation review

[Issue #6](https://github.com/chrispivonka/aether/issues/6) remains open. Only the bundled document is authorized. General browsing requires separate evidence for each OS and architecture.

## What is isolated today

Aether uses a single process and temporary Servo storage. The host owns the window and delegates. A renderer compromise could reach the host's files, network, clipboard and native UI privileges on every desktop. The current policy controls requests exposed by Servo. It cannot contain arbitrary code running in the host process.

Servo 0.9.0 [initializes runtime options](https://github.com/servo/servo/blob/v0.9.0/components/servo/servo.rs#L1001) with [multiprocess and sandbox off by default](https://github.com/servo/servo/blob/v0.9.0/components/config/opts.rs#L249-L254). The [child launcher](https://github.com/servo/servo/blob/v0.9.0/components/constellation/sandboxing.rs#L145-L245) and [sandbox activation](https://github.com/servo/servo/blob/v0.9.0/components/servo/servo.rs#L1505-L1535) depend on architecture. A compiled feature or a separate PID alone cannot establish isolation.

| Priority | Target | Locked engine capability and evidence |
| --- | --- | --- |
| Primary | macOS arm64 | Servo excludes aarch64 from sandbox activation. Native tests pending. Evaluate an OS-managed WebKit host or a separately restricted helper before allowing real sites. |
| Primary | macOS x86-64 | Servo has a macOS sandbox profile. Native launch and enforcement unverified. |
| Primary | Linux x86-64 | Servo has a Linux sandbox profile. The policy test passed. The isolated launch failed before child creation because the test environment denied the IPC socket. |
| Primary | Linux arm64 | Same architecture exclusion as macOS arm64. Runtime unverified. |
| Secondary | Windows x86-64 | This Servo sandbox is unavailable. Keep the same bundled-only restriction. Native verification pending. |

## Browser policy

[Offline](../crates/desktop/src/offline.rs) is installed on Servo and each WebView. [Core policy](../crates/core/src/lib.rs) compares the complete target with the bundled document. The start page also restricts resources via CSP.

| Request | Current behavior |
| --- | --- |
| Navigation, frames and redirects | Explicitly deny destinations outside the allowlist. Servo allows unanswered navigation requests. |
| Resource loads | Cancel other requests in both the global and per-view hooks, including direct loads reaching those hooks. |
| Popups and privileged UI | Drop new-view requests without a builder. Deny permission prompts, protocol registration and DevTools connections. Never delegate native controls to the page. |
| Files, downloads and external schemes | No file picker, save handler, shell launch or automatic download. Do not open external handlers. |
| Certificates | Keep certificate validation enabled. No override, retry over HTTP, or warning bypass. TLS behavior still needs a live fixture before enabling the network. |

## Reproduce

Run `cargo test --locked -p aether --test isolation` on macOS and Linux. The standalone test creates a temporary profile and local file, initializes Servo software rendering, waits for the bundled page, and exercises popup and script navigation denials. It checks interception of separate data, file, HTTP and HTTPS requests. These are callback checks. They do not prove OS restrictions or absence of all network traffic.

On Linux x86-64 or Intel macOS, run `cargo test --locked -p aether --test isolation -- --sandbox-probe` separately. The test executable handles Servo's child process entry point and requests both sandboxing and multiprocess mode. It never retries in single-process mode. The desktop binary has no corresponding switch. The manual Desktop workflow also runs this probe on Linux x86-64. A timeout or unsupported host leaves the gate closed.

## Evidence still required before remote content

1. Record the OS, architecture, engine version and actual parent and child process privileges. Verify that the renderer cannot access another disposable profile's file or initiate a direct loopback connection outside the broker. Confirm native permissions and clipboard access remain under host control.
2. Test redirects, subframes, protocol handoff, downloads and certificate failures with a controlled local server. Observe server requests independently of the delegate counters.
3. Verify that missing isolation or a failed child launch prevents browsing. Document the alternative isolation design where the locked engine cannot provide one. Never silently switch to an unsandboxed renderer.
