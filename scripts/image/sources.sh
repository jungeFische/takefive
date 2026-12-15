#!/bin/bash
# The sources of the programs the image ships, built by scripts/build.sh:
# takefive at the commit checked out here, pibuz, shairport-sync and nqptp at
# the commits pinned in build/versions.env. One archive next to the image,
# as the GPL asks for (nqptp is GPL-2.0). Soloist is not in the image.
#
#   scripts/image/sources.sh OUT.tar.gz
#
# Reads the source trees from where build.sh cloned them (TAKEFIVE_SRC,
# default ~/.cache/takefive/src).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="${TAKEFIVE_SRC:-$HOME/.cache/takefive/src}"
OUT="${1:?usage: sources.sh OUT.tar.gz}"
# shellcheck source=../../build/versions.env
source "$ROOT/build/versions.env"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
top=$(basename "$OUT" .tar.gz)
mkdir "$work/$top"
# One tree per program, named after its version.
add() { # name git-dir commit label
  git -C "$2" archive --prefix="$1-$4/" "$3" | tar -C "$work/$top" -xf -
}
add takefive "$ROOT" HEAD "$(git -C "$ROOT" describe --tags --always)"
add pibuz "$SRC/pibuz" "$PIBUZ_COMMIT" "${PIBUZ_COMMIT:0:12}"
add shairport-sync "$SRC/shairport-sync" "$SHAIRPORT_SYNC_COMMIT" "$SHAIRPORT_SYNC_REF"
add nqptp "$SRC/nqptp" "$NQPTP_COMMIT" "$NQPTP_REF"
tar -C "$work" -czf "$OUT" "$top"
echo "sources: $OUT"
