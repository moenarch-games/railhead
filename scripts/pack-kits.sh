#!/usr/bin/env bash
# Packs the models, assets/kits/<name>, into target/<name>.kit.tar, the archives the game reads.
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p target
for kit in assets/kits/*/; do
  name="$(basename "$kit")"
  tar --format=ustar -C "$kit" -cf "target/$name.kit.tar" .
done
