#!/usr/bin/env bash
# LumenShell launcher — ./run.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
if command -v lumen >/dev/null 2>&1; then
  exec lumen "$@"
fi
if [[ -x "$ROOT/target/release/lumen" ]]; then
  exec "$ROOT/target/release/lumen" "$@"
fi
echo "lumen not found — run ./install.sh first (or: cargo build --release)" >&2
exit 1
