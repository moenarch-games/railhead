#!/usr/bin/env bash
# Fetches the models, asset-tooling's kits, into target/. The releases are rolling, so assets/<release>.pin.json names
# each archive by its hash: one published since fails here until its pin is raised.
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p target
for pin in assets/*.pin.json; do
  field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$pin" "$1"; }
  url="$(field tar)"
  kit="target/${url##*/}"
  digest="$(field sha256)"
  matches() { echo "$digest  $1" | sha256sum --check --status >/dev/null 2>&1; }

  matches "$kit" && continue
  work="$(mktemp target/kit.XXXXXX)"
  trap 'rm -f "$work"' EXIT
  curl -fsSL --retry 3 --max-time 120 --max-filesize 16777216 -o "$work" "$url"
  if ! matches "$work"; then
    echo "$(field release) has changed: raise $pin to $(sha256sum "$work" | cut -d' ' -f1)" >&2
    exit 1
  fi
  mv "$work" "$kit"
  echo "$(field release) is in $kit"
done
