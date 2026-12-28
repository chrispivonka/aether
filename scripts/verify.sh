#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-all} in
  coverage)
    exec cargo llvm-cov -p aether-core --locked --fail-under-lines 100 \
      --fail-under-functions 100 --fail-under-regions 100 --show-missing-lines
    ;;
  core|desktop|all) ;;
  *) echo "Usage: scripts/verify.sh [core|coverage|desktop|all]" >&2; exit 2 ;;
esac
if [[ ${1:-all} != desktop ]]; then
  cargo fmt --all -- --check
  cargo clippy --locked -p aether-core --all-targets -- -D warnings
  cargo test --locked -p aether-core
fi
if [[ ${1:-all} == core ]]; then exit 0; fi
cargo clippy --locked --no-deps -p aether --all-targets -- -D warnings
cargo build --locked -p aether
case $(uname -s) in
  Linux)
    cargo test --locked -p aether --test startup
    cargo test --locked -p aether --test isolation
    /usr/bin/python3 scripts/check_boundary.py
    ;;
  Darwin)
    cargo test --locked -p aether --test isolation
    python3 scripts/check_boundary.py
    ;;
esac
# CI provisions each native display separately after this step.
if [[ ${1:-all} == all ]]; then
  if command -v python3 >/dev/null; then python3 scripts/smoke.py
  else python scripts/smoke.py
  fi
fi
