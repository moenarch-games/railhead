#!/usr/bin/env bash
# Checks that native and `wasm32` builds play the same session bit for bit: runs railhead-sim's
# `state_hashes` example natively and as wasm32-wasip1 under Node's WASI (scripts/wasi-run.mjs)
# and fails at the first tick whose state differs.
#
#   scripts/cross-build-hashes.sh [TICKS]   (default 12000)
#
# Needs Node 20+ and the wasm32-wasip1 target (added here when rustup is there).
set -euo pipefail
cd "$(dirname "$0")/.."

ticks="${1:-12000}"
out="target/cross-build-hashes"
mkdir -p "$out"

if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx wasm32-wasip1; then
  rustup target add wasm32-wasip1
fi

cargo build -p railhead-sim --example state_hashes --locked
cargo build -p railhead-sim --example state_hashes --locked --target wasm32-wasip1

target/debug/examples/state_hashes "$ticks" >"$out/native.txt"
node --no-warnings scripts/wasi-run.mjs \
  target/wasm32-wasip1/debug/examples/state_hashes.wasm "$ticks" >"$out/wasm32.txt"

if cmp -s "$out/native.txt" "$out/wasm32.txt"; then
  echo "native and wasm32 agree: $(wc -l <"$out/native.txt") states hashed"
  exit 0
fi
echo "native and wasm32 differ, first at:"
diff "$out/native.txt" "$out/wasm32.txt" | head -4
exit 1
