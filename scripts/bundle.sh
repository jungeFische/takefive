#!/bin/bash
# Puts together the bundle that setup/install.sh installs from: setup/, bin/
# (the programs scripts/build.sh built into build/out), packages (their
# runtime packages) and versions. deploy.sh adds the secrets and copies it to
# a device; scripts/image/make-image.sh installs it into the image.
#
#   scripts/bundle.sh DIR [extra package...]
#
# DIR must not exist yet or be empty.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIR="${1:?usage: scripts/bundle.sh DIR [extra package...]}"
shift
mkdir -p "$DIR"
[ -z "$(ls -A "$DIR")" ] || { echo "$DIR is not empty" >&2; exit 1; }

cp -R "$ROOT/setup" "$DIR/"
mkdir "$DIR/bin"
: >"$DIR/packages"
: >"$DIR/versions"
# sha256sum on Linux, shasum on the Mac.
sha() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -c1-12; }
# By name: build/out may still hold programs takefive no longer uses.
for name in pibuz shairport-sync takefive; do
  dir="$ROOT/build/out/$name"
  [ -f "$dir/bin/$name" ] || continue
  cp "$dir/bin/$name" "$DIR/bin/"
  cat "$dir/runtime-packages.txt" >>"$DIR/packages"
  printf '%s: %s (sha256 %s)\n' "$name" "$(head -1 "$dir/VERSION")" "$(sha "$dir/bin/$name")" >>"$DIR/versions"
done
[ "$#" -gt 0 ] && printf '%s\n' "$@" >>"$DIR/packages"
sort -u -o "$DIR/packages" "$DIR/packages"
printf 'repository: %s\n' "$(git -C "$ROOT" describe --always --dirty)" >>"$DIR/versions"
