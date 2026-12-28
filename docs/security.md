# Desktop isolation review

[Issue #6](https://github.com/chrispivonka/aether/issues/6) remains open. The current build is for trusted local development. General web browsing is a proof-of-concept requirement.

## Evidence from the locked dependencies

Aether uses ServoBuilder defaults. In Servo 0.9.0 the [builder](https://github.com/servo/servo/blob/v0.9.0/components/servo/servo.rs#L1001) falls back to [Opts defaults](https://github.com/servo/servo/blob/v0.9.0/components/config/opts.rs#L249-L254). Both multiprocess and sandbox default to false. Compiling the multiprocess feature does not activate it.

| Target | Configured content isolation | Runtime evidence |
| --- | --- | --- |
| Linux x86-64 | Single process, Servo sandbox off | Build and missing-display test passed. Graphical verification pending. |
| macOS | Same configuration | Native process and permissions inspection pending. |
| Windows | Same configuration | Native process and token inspection pending. |

Treat content as sharing the host's filesystem and network privileges. The native shell owns the window. No privileged actions should be exposed to page scripts. Servo [allows unanswered navigation requests](https://github.com/servo/servo/blob/v0.9.0/components/servo/webview_delegate.rs#L30-L71). The desktop delegate now explicitly checks requested destinations and denies permissions. Only the exact bundled document passes the navigation policy. The document's CSP denies external resources. These checks do not isolate a compromised renderer or mediate every network request.

## Before enabling external content

- Verify the process boundary and OS restrictions on each supported build using a local fixture and disposable profile. Record which processes can access files, network, clipboard and privileged UI. Prove that unrelated profile files are inaccessible to content.
- Keep navigation authorization separate from URL parsing. Cover direct loads, redirects, subframes, popups, downloads, external handlers and subresource fetches. Deny unsupported actions and certificate exceptions. Never forward an unknown scheme to the OS automatically.
- Keep address and permission UI outside web content. Check committed origins after redirects. Test invalid certificates, blocked requests and startup when isolation is unavailable.
- If adequate isolation cannot be demonstrated on a target, evaluate an alternative engine for that target. Keep remote content disabled there until the checks pass.

Run `cargo test --locked -p aether-core` for policy tests. Runtime isolation and delegate integration still require native tests.
