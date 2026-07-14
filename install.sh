#!/usr/bin/env bash
# LumenShell easy installer — Linux / macOS (bash)
#
# Usage:
#   chmod +x install.sh && ./install.sh
#   ./install.sh --skip-build
#   ./install.sh --no-desktop
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

SKIP_BUILD=0
NO_DESKTOP=0
QUIET=0

for arg in "$@"; do
  case "$arg" in
    --skip-build|-s) SKIP_BUILD=1 ;;
    --no-desktop)    NO_DESKTOP=1 ;;
    --quiet|-q)      QUIET=1 ;;
    -h|--help)
      cat <<'EOF'
LumenShell installer (bash)

  ./install.sh              Build + install lumen + desktop entry
  ./install.sh --skip-build Use existing target/release/lumen
  ./install.sh --no-desktop Skip .desktop / shortcut
EOF
      exit 0
      ;;
  esac
done

step() { [[ "$QUIET" -eq 1 ]] || printf '\n  ✦  %s\n' "$*"; }
ok()   { [[ "$QUIET" -eq 1 ]] || printf '  ✓  %s\n' "$*"; }
hint() { [[ "$QUIET" -eq 1 ]] || printf '     %s\n' "$*"; }
die()  { printf '  ✗  %s\n' "$*" >&2; exit 1; }

printf '\n  LumenShell installer  ·  Unix\n'
printf '  Light through the geometry\n\n'

# ── cargo / rust ──────────────────────────────────────────────────────
step "Checking Rust toolchain"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

if ! command -v cargo >/dev/null 2>&1; then
  printf '  Rust is not installed (cargo not found).\n'
  printf '  Install from https://rustup.rs then re-run ./install.sh\n\n'
  printf '  Quick install:\n'
  printf '    curl --proto \"=https\" --tlsv1.2 -sSf https://sh.rustup.rs | sh\n'
  printf '    source \"$HOME/.cargo/env\"\n'
  printf '    cd \"%s\" && ./install.sh\n\n' "$ROOT"
  if [[ -t 0 ]]; then
    read -r -p "  Run rustup installer now? [y/N] " ans || true
    if [[ "${ans:-}" =~ ^[Yy]$ ]]; then
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
      # shellcheck disable=SC1091
      source "$HOME/.cargo/env" 2>/dev/null || true
      export PATH="$HOME/.cargo/bin:$PATH"
    else
      exit 2
    fi
  else
    exit 2
  fi
fi
command -v cargo >/dev/null 2>&1 || die "cargo still not on PATH — open a new shell and re-run"
ok "cargo: $(command -v cargo)"

# ── build ─────────────────────────────────────────────────────────────
BIN_REL="$ROOT/target/release/lumen"
if [[ "$SKIP_BUILD" -eq 0 || ! -x "$BIN_REL" ]]; then
  step "Building release binary (first time may take a few minutes)"
  cargo build --release
else
  step "Skip build — using existing release binary"
fi
[[ -x "$BIN_REL" ]] || die "missing $BIN_REL"
ok "binary: $BIN_REL"

# ── install to PATH ───────────────────────────────────────────────────
step "Installing 'lumen' onto user PATH (~/.cargo/bin)"
if cargo install --path "$ROOT" --force --locked 2>/dev/null; then
  :
else
  cargo install --path "$ROOT" --force
fi
ok "PATH command: lumen ($(command -v lumen 2>/dev/null || echo "$HOME/.cargo/bin/lumen"))"

# Ensure cargo bin on shell profile (idempotent)
CARGO_ENV='export PATH="$HOME/.cargo/bin:$PATH"'
for profile in "$HOME/.bashrc" "$HOME/.zshrc" "$HOME/.profile"; do
  if [[ -f "$profile" ]] || [[ "$profile" == "$HOME/.profile" ]]; then
    if [[ -f "$profile" ]] && grep -q '\.cargo/bin' "$profile" 2>/dev/null; then
      continue
    fi
    if [[ -w "$(dirname "$profile")" ]]; then
      touch "$profile" 2>/dev/null || true
      if [[ -w "$profile" ]] && ! grep -q '\.cargo/bin' "$profile" 2>/dev/null; then
        printf '\n# LumenShell / Rust\n%s\n' "$CARGO_ENV" >>"$profile"
        ok "PATH hint added to $profile"
      fi
    fi
  fi
done

# ── desktop entry ─────────────────────────────────────────────────────
if [[ "$NO_DESKTOP" -eq 0 ]]; then
  step "Desktop launcher"
  if command -v lumen >/dev/null 2>&1; then
    lumen install || "$BIN_REL" install || true
  else
    "$BIN_REL" install || true
  fi
  ok "Desktop entry attempted (see lumen install notes)"
fi

# ── local run helper ──────────────────────────────────────────────────
cat >"$ROOT/run.sh" <<'EOF'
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
echo "lumen not found — run ./install.sh first" >&2
exit 1
EOF
chmod +x "$ROOT/run.sh" "$ROOT/install.sh" 2>/dev/null || true
ok "local launcher: ./run.sh"

printf '\n  ────────────────────────────────────────\n'
printf '  Installed.\n\n'
printf '  Start Lumen:\n'
printf '    lumen\n'
printf '    ./run.sh\n'
printf '    # or your desktop Lumen entry\n\n'
printf '  First run: accept permissions, then try: help · pulse · phi\n'
printf '  PHI (optional): install Ollama +  ollama pull phi4-mini\n\n'
