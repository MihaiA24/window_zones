#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"

cd "$PROJECT_ROOT"
# Windows runners may lack `python3` or provide a Microsoft Store stub under that name.
PYTHON=python3
"$PYTHON" -c '' 2>/dev/null || PYTHON=python
find "$SCRIPT_DIR" -type f -name '*.sh' -print0 |
  while IFS= read -r -d '' script; do
    bash -n "$script"
  done
if [[ "$(uname -s)" == Linux ]]; then
  bash "$PROJECT_ROOT/scripts/test-install.sh"
else
  echo "Skipping Linux-host installer fixtures on $(uname -s)."
fi
node --check "$PROJECT_ROOT/gnome-extension/extension.js"
if command -v gjs >/dev/null 2>&1; then
  gjs -m "$PROJECT_ROOT/gnome-extension/tests/run.js"
fi
node "$PROJECT_ROOT/kwin-script/tests/run.js"
find "$SCRIPT_DIR" "$PROJECT_ROOT/src" -type f -name '*.js' -print0 |
  while IFS= read -r -d '' fixture; do
    node --input-type=module --check < "$fixture"
  done
"$PYTHON" - <<'PY'
import ast
from pathlib import Path

for path in Path("scripts").rglob("*.py"):
    ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
PY
# Recorded processes are signalled by PID/start identity, not bare PID (scripts/check-signals.py).
"$PYTHON" "$SCRIPT_DIR/check-signals.py"
# node accepts syntax QJSEngine rejects (object spread); qmllint is Qt's own parser.
if command -v qmllint >/dev/null 2>&1; then
  qmllint "$PROJECT_ROOT/kwin-script/contents/code/main.js"
fi
if [[ "$(uname -s)" == Linux ]]; then
  python3 "$PROJECT_ROOT/scripts/smoke/test_helpers.py"
  python3 "$PROJECT_ROOT/.agents/skills/verify-window-zones/test_verify.py"
else
  echo "Skipping Linux-only smoke/verifier safety checks on $(uname -s)."
fi

# CARGO_BUILD_WARNINGS=deny needs Cargo 1.97+; older Cargo ignores it and lets warnings pass.
cargo_minor="$(cargo --version | sed -E 's/^cargo 1\.([0-9]+)\..*/\1/')"
if ((cargo_minor < 97)); then
  echo "scripts/test.sh needs Cargo 1.97 or newer; found $(cargo --version)." >&2
  exit 1
fi
cargo fmt --all -- --check
# Compiler strict mode: rustc lints from Cargo.toml [workspace.lints.rust]; any warning fails.
CARGO_BUILD_WARNINGS=deny cargo check --locked --workspace --all-targets --all-features
# Clippy default + pedantic lints fail on warnings clippy-baseline.json does not record.
if [[ "$(uname -s)" == Linux ]]; then
  # Windows and macOS code is cfg-gated out of the Linux build, so compile and lint it
  # here before CI does. rust-toolchain.toml installs both targets. GPUI builds its
  # Windows resources with MinGW windres, which preprocesses them with MinGW gcc, and
  # compiles its Metal shaders only on a macOS host, so the macOS CI job checks the
  # settings window's macOS build.
  CARGO_BUILD_WARNINGS=deny cargo check --locked --workspace --all-targets --all-features \
    --target x86_64-pc-windows-gnu
  CARGO_BUILD_WARNINGS=deny cargo check --locked --workspace --exclude window_zones_settings \
    --all-targets --all-features --target x86_64-apple-darwin
  "$PYTHON" "$SCRIPT_DIR/clippy-baseline.py" check linux windows macos
else
  "$PYTHON" "$SCRIPT_DIR/clippy-baseline.py" check
fi
cargo test --locked --workspace
