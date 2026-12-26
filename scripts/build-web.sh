#!/usr/bin/env bash
# Builds the browser client into web/dist: the client crate for wasm32, bound with the wasm-bindgen
# CLI that matches Cargo.lock, the models and the WebGL 2 fallback.
set -euo pipefail
cd "$(dirname "$0")/.."

wanted="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print }' Cargo.lock)"
bindgen=wasm-bindgen
have="$("$bindgen" --version 2>/dev/null | awk '{ print $2 }' || true)"
if [[ "$have" != "$wanted" ]]; then
  # The global CLI is another version: use (once: install) the matching one in a cache.
  root="${XDG_CACHE_HOME:-$HOME/.cache}/wasm-bindgen-cli/$wanted"
  bindgen="$root/bin/wasm-bindgen"
  if [[ ! -x "$bindgen" ]]; then
    echo "installing wasm-bindgen CLI $wanted into $root (found '${have:-none}')" >&2
    cargo install wasm-bindgen-cli --version "$wanted" --locked --root "$root"
  fi
fi

scripts/fetch-kit.sh
cargo build -p railhead-client --lib --target wasm32-unknown-unknown --release --locked
rm -rf web/dist
"$bindgen" --target web --no-typescript --remove-name-section --out-dir web/dist \
  target/wasm32-unknown-unknown/release/railhead_client.wasm
cp web/index.html web/icon.svg web/dist/
mkdir -p web/dist/fonts
cp crates/railhead-client/assets/fonts/* web/dist/fonts/
cp target/railway.kit.tar web/dist/
scripts/fetch-webgl.sh
echo "web/dist is ready: python3 -m http.server -d web/dist"
