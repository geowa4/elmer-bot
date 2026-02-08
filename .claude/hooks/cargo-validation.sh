#!/usr/bin/env bash
set -euo pipefail

# Read and discard stdin (Claude Code passes JSON context)
cat > /dev/null

cd "$CLAUDE_PROJECT_DIR"

failures=()

if ! cargo fmt --all -- --check 2>&1; then
  failures+=("cargo fmt: code has formatting issues")
fi

if ! cargo clippy --all-targets --all-features -- -D warnings 2>&1; then
  failures+=("cargo clippy: lint warnings found")
fi

if command -v cargo-deny &> /dev/null; then
  if ! cargo deny check 2>&1; then
    failures+=("cargo deny: dependency check failed")
  fi
fi

if ! cargo build 2>&1; then
  failures+=("cargo build: compilation failed")
fi

if [ ${#failures[@]} -gt 0 ]; then
  reason=$(printf '%s\n' "${failures[@]}")
  # Output blocking JSON so Claude continues working
  cat <<EOF
{"decision": "block", "reason": "Cargo validation failed:\n${reason}"}
EOF
fi

exit 0
