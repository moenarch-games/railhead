#!/usr/bin/env bash
# Fetches the models, asset-tooling's railway kit, into target/railway.kit.tar. The release is
# rolling, so assets/railway-kit.pin.json names the archive by its hash: a release published since
# fails here until the pin is raised.
set -euo pipefail
cd "$(dirname "$0")/.."

pin=assets/railway-kit.pin.json
kit=target/railway.kit.tar
field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$pin" "$1"; }
digest="$(field sha256)"
matches() { echo "$digest  $1" | sha256sum --check --status >/dev/null 2>&1; }

matches "$kit" && exit 0
mkdir -p target
work="$(mktemp target/railway.XXXXXX)"
trap 'rm -f "$work"' EXIT
curl -fsSL --retry 3 --max-time 120 --max-filesize 16777216 -o "$work" "$(field tar)"
if ! matches "$work"; then
  echo "$(field release) has changed: raise $pin to $(sha256sum "$work" | cut -d' ' -f1)" >&2
  exit 1
fi
mv "$work" "$kit"
echo "$(field release) is in $kit"
