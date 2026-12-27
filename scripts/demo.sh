#!/usr/bin/env bash
# Make docs/demo.webp: Keyhop's own engine and drawing code on a made-up desktop (examples/film.rs).
# Nothing of yours is in the picture, and your screen, pointer and keyboard are left alone.
#   scripts/demo.sh [OUT.webp]
# Needs webp (brew install webp). Takes a minute or two.
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-docs/demo.webp}
cargo build -q --release --examples
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
target/release/examples/film "$work"

args=() last=
for f in "$work"/*.png; do
  now=$((10#$(basename "$f" .png)))
  [ -z "$last" ] || args+=(-d $((now - last)) "$file")
  last=$now file=$f
done
mkdir -p "$(dirname "$out")"
img2webp -loop 0 -min_size -lossy -q "${QUALITY:-60}" -m 2 "${args[@]}" -d 1500 "$file" -o "$out"
ls -lh "$out" | awk '{print $5}'
