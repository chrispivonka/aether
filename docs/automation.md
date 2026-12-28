# Repository administration

Aether uses [chrispivonka/github-actions](https://github.com/chrispivonka/github-actions) at v1. The [Pipeline caller](../.github/workflows/pipeline.yml) runs the native jobs first. It passes their result to the shared custom check so a failed matrix cannot produce a green CI gate. The required status name is `pipeline / ci / CI passed`.

The shared workflow checks the PR title and checklist, dependencies, secrets and workflow files, and handles semantic releases starting at 0.1.0. Aether keeps native compilation, Clippy, tests, sandbox checks and window smoke tests in [Desktop](../.github/workflows/ci.yml). The portable core must reach 100% line, function and region coverage. Run `scripts/verify.sh coverage` with cargo-llvm-cov and the llvm-tools-preview rustup component. This threshold covers the core crate only. Native behavior is tested in the desktop matrix. A release tag and notes do not certify a signed installer. The standalone Desktop dispatch additionally requests Servo's Linux sandbox probe.

Dependabot checks Cargo and Actions weekly. The [merge workflow](../.github/workflows/merge-when-green.yml) follows the owner's shared eligibility rules for owner, automation and Dependabot PRs. It requires the automation app, a protected automation environment and a configured key. Use the `no-auto-merge` label to hold a PR.

## Admin setup

Workflow files cannot create branch rulesets. Run the owner's [bootstrap script](https://github.com/chrispivonka/github-actions/blob/main/bootstrap/bootstrap-repo.sh) from a trusted checkout of that repository with an authenticated admin GitHub CLI and jq. The automation app ID below matches Latitude. Confirm the app is installed on Aether before configuring its key.

```sh
bootstrap/bootstrap-repo.sh chrispivonka/aether --app-id 2861521 --dry-run
bootstrap/bootstrap-repo.sh chrispivonka/aether --app-id 2861521
```

This preserves unrelated rulesets. To provision the app key, use the script's `--app-key-file` option locally with a protected path outside the checkout. Never paste credentials into a PR, issue or chat.

Verify the active main CI and review rules, immutable version tags, squash-only merges, security scanning and the protected automation environment. Review the first workflow run before relying on automated merges.
